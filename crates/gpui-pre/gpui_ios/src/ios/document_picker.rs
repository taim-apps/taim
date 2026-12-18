// Adapted from itsbalamurali/gpui-mobile `src/ios/document_picker.rs`.
// Copyright the gpui-mobile authors. The source is triple-licensed under
// GPL-3.0-or-later, AGPL-3.0-or-later or Apache-2.0; this file is used under Apache-2.0,
// matching the license of the vendored GPUI crates it lives in.
//! GPUI's file prompts on iOS, backed by `UIDocumentPickerViewController`.
//!
//! The picker's `delegate` property is weak, so the delegate would be deallocated
//! before UIKit calls it if nothing else held it. `PENDING` keeps the delegate and
//! the picker alive for the duration of one prompt, and the delegate owns the
//! oneshot sender that resolves the caller's receiver exactly once.

use anyhow::{Result, anyhow};
use futures::channel::oneshot;
use gpui::PathPromptOptions;
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::ProtocolObject,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSString, NSURL};
use objc2_ui_kit::{
    UIDocumentPickerDelegate, UIDocumentPickerViewController, UIViewController,
};
use objc2_uniform_type_identifiers::{UTTypeFolder, UTTypeItem};
use std::{
    cell::RefCell,
    path::PathBuf,
};

/// 一次提示的结果通道；打开文件与保存文件共用一个 delegate，靠这个枚举区分结果类型。
enum PromptSender {
    Paths(oneshot::Sender<Result<Option<Vec<PathBuf>>>>),
    NewPath(oneshot::Sender<Result<Option<PathBuf>>>),
}

enum Kind {
    Paths(PathPromptOptions),
    NewPath {
        directory: PathBuf,
        suggested_name: Option<String>,
    },
}

/// 文件选择只允许文件或只允许目录；UIKit 不支持同一次选择里两者兼有。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OpenKind {
    Files,
    Directories,
}

fn open_kind(options: &PathPromptOptions) -> Result<OpenKind> {
    match (options.files, options.directories) {
        (true, false) => Ok(OpenKind::Files),
        (false, true) => Ok(OpenKind::Directories),
        (true, true) => Err(anyhow!(
            "iOS cannot select files and directories in the same document picker"
        )),
        (false, false) => Err(anyhow!(
            "the document picker must allow files or directories"
        )),
    }
}

/// 导出源的文件名：调用方给的建议名只取最后一段，避免在临时目录之外建文件。
fn sanitized_file_name(suggested_name: Option<&str>) -> String {
    let name = suggested_name.unwrap_or_default();
    let name = name.rsplit(['/', '\\']).next().unwrap_or_default();
    if name.is_empty() || name == "." || name == ".." {
        "Untitled".to_string()
    } else {
        name.to_string()
    }
}

struct PendingPicker {
    // picker 的 delegate 是 weak：delegate 必须由这里强持有，否则回调前就被释放。
    delegate: Retained<DocumentPickerDelegate>,
    // 只为了在回调完成前保活：picker 被释放时 UIKit 不会再回调 delegate。
    _picker: Retained<UIDocumentPickerViewController>,
    // 沙盒外的 security-scoped URL 在调用方异步读取/写入期间要保持可访问。
    // 平台层无法知道调用方何时用完，因此访问权保留到下一次打开选择器为止：
    // 调用方必须在此期间消费掉返回的路径。
    scoped: Vec<Retained<NSURL>>,
    // 导出用的临时源文件：成功时被系统移走，取消时仍是垃圾，需要删除。
    export_source: Option<PathBuf>,
}

impl PendingPicker {
    fn is_waiting(&self) -> bool {
        self.delegate.ivars().sender.borrow().is_some()
    }
}

impl Drop for PendingPicker {
    fn drop(&mut self) {
        for url in self.scoped.drain(..) {
            // SAFETY: 每对 start/stop 都在本模块内成对出现，且都在主线程。
            unsafe { url.stopAccessingSecurityScopedResource() };
        }
        if let Some(source) = self.export_source.take() {
            // 导出成功后该文件已被移动，删除失败属正常情况。
            _ = std::fs::remove_file(source);
        }
    }
}

thread_local! {
    // UIKit 只在主线程工作，选择器状态不需要跨线程共享。
    static PENDING: RefCell<Option<PendingPicker>> = const { RefCell::new(None) };
}

/// 打开文件提示，返回的路径位于 App 沙盒或由 `PENDING` 持有访问权的 security-scoped URL。
pub(super) fn prompt_for_paths(
    presenter: Option<Retained<UIViewController>>,
    options: PathPromptOptions,
    sender: oneshot::Sender<Result<Option<Vec<PathBuf>>>>,
) {
    present(presenter, Kind::Paths(options), PromptSender::Paths(sender));
}

/// 保存文件提示，返回的目标路径同样由 `PENDING` 持有访问权，调用方可直接写入。
pub(super) fn prompt_for_new_path(
    presenter: Option<Retained<UIViewController>>,
    directory: PathBuf,
    suggested_name: Option<String>,
    sender: oneshot::Sender<Result<Option<PathBuf>>>,
) {
    present(
        presenter,
        Kind::NewPath {
            directory,
            suggested_name,
        },
        PromptSender::NewPath(sender),
    );
}

fn present(presenter: Option<Retained<UIViewController>>, kind: Kind, sender: PromptSender) {
    // 释放上一个已完成的选择器；此时不在任何 UIKit 回调里，可以安全地 drop。
    if let Err(error) = release_previous() {
        send_error(sender, error);
        return;
    }
    let Some(presenter) = presenter else {
        send_error(
            sender,
            anyhow!("no iOS view controller to present the document picker"),
        );
        return;
    };
    let (picker, export_source) = match build_picker(&kind, presenter.mtm()) {
        Ok(picker) => picker,
        Err(error) => {
            send_error(sender, error);
            return;
        }
    };
    let delegate = DocumentPickerDelegate::new(presenter.mtm(), sender);
    picker.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    PENDING.with_borrow_mut(|pending| {
        *pending = Some(PendingPicker {
            delegate,
            _picker: picker.clone(),
            scoped: Vec::new(),
            export_source,
        });
    });
    presenter.presentViewController_animated_completion(&picker, true, None);
}

/// 上一个选择器仍在等待回调时不允许再弹一个；已完成的选择器由其 `Drop` 收尾。
fn release_previous() -> Result<()> {
    if PENDING.with_borrow(|pending| pending.as_ref().is_some_and(PendingPicker::is_waiting)) {
        return Err(anyhow!("a document picker is already open"));
    }
    drop(PENDING.with_borrow_mut(Option::take));
    Ok(())
}

/// 返回选择器，以及导出源临时文件的路径（只有保存提示才有）。
fn build_picker(
    kind: &Kind,
    main_thread: MainThreadMarker,
) -> Result<(
    Retained<UIDocumentPickerViewController>,
    Option<PathBuf>,
)> {
    match kind {
        Kind::Paths(options) => {
            // 文件用 asCopy 让系统复制进沙盒，调用方无需 security scope；目录整体复制代价太大，
            // 因此保留原始 URL，由回调后的访问权持有来保证可读。
            // SAFETY: UTType's core type constants are immutable statics owned by the framework.
            let (content_type, as_copy) = match open_kind(options)? {
                OpenKind::Files => (unsafe { UTTypeItem }, true),
                OpenKind::Directories => (unsafe { UTTypeFolder }, false),
            };
            let content_types = NSArray::from_slice(&[content_type]);
            let picker = UIDocumentPickerViewController::initForOpeningContentTypes_asCopy(
                UIDocumentPickerViewController::alloc(main_thread),
                &content_types,
                as_copy,
            );
            picker.setAllowsMultipleSelection(options.multiple);
            if let Some(prompt) = &options.prompt {
                picker.setTitle(Some(&NSString::from_str(prompt)));
            }
            Ok((picker, None))
        }
        Kind::NewPath {
            directory,
            suggested_name,
        } => {
            // initForExportingURLs 导出的是真实存在的本地文件：先在临时目录放一个空文件，
            // 调用方拿到目标路径后再写入内容，避免事先猜测用户目录可写或在其中留下空文件。
            let source = std::env::temp_dir().join(sanitized_file_name(suggested_name.as_deref()));
            std::fs::write(&source, b"").map_err(|error| {
                anyhow!(
                    "could not prepare the export file {}: {error}",
                    source.display()
                )
            })?;
            let url = NSURL::from_file_path(&source)
                .ok_or_else(|| anyhow!("could not build the export URL for {}", source.display()))?;
            let urls = NSArray::from_slice(&[&*url]);
            let picker = UIDocumentPickerViewController::initForExportingURLs_asCopy(
                UIDocumentPickerViewController::alloc(main_thread),
                &urls,
                // Apple 推荐移动而不是复制，目标位置拿到的就是我们导出的文件。
                false,
            );
            if directory.is_dir()
                && let Some(directory_url) = NSURL::from_directory_path(directory)
            {
                picker.setDirectoryURL(Some(&directory_url));
            }
            Ok((picker, Some(source)))
        }
    }
}

/// 选择器返回的是 file URL；`path` 会解码百分号转义，直接截 `absoluteString` 则不会。
fn path_from_url(url: &NSURL) -> Result<PathBuf> {
    if !url.isFileURL() {
        return Err(anyhow!("the document picker returned a non-file URL"));
    }
    let path = url
        .path()
        .ok_or_else(|| anyhow!("the document picker returned a URL without a path"))?;
    Ok(PathBuf::from(path.to_string()))
}

fn send_error(sender: PromptSender, error: anyhow::Error) {
    match sender {
        PromptSender::Paths(sender) => {
            let _ = sender.send(Err(error));
        }
        PromptSender::NewPath(sender) => {
            let _ = sender.send(Err(error));
        }
    }
}

/// 把选中的路径交给调用方：空结果表示取消（`Ok(None)`），保存提示只取第一个路径。
fn deliver(sender: PromptSender, paths: Vec<PathBuf>) {
    match sender {
        PromptSender::Paths(sender) => {
            let _ = sender.send(Ok((!paths.is_empty()).then_some(paths)));
        }
        PromptSender::NewPath(sender) => {
            let _ = sender.send(Ok(paths.into_iter().next()));
        }
    }
}

struct DelegateIvars {
    // 发送端只允许发送一次：回调时 take 走，取消后再到达的选择结果直接忽略。
    sender: RefCell<Option<PromptSender>>,
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "GPUIDocumentPickerDelegate"]
    #[ivars = DelegateIvars]
    struct DocumentPickerDelegate;

    unsafe impl NSObjectProtocol for DocumentPickerDelegate {}

    unsafe impl UIDocumentPickerDelegate for DocumentPickerDelegate {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn did_pick_documents(
            &self,
            _controller: &UIDocumentPickerViewController,
            urls: &NSArray<NSURL>,
        ) {
            self.finish(Some(urls));
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn was_cancelled(&self, _controller: &UIDocumentPickerViewController) {
            self.finish(None);
        }
    }
);

impl DocumentPickerDelegate {
    fn new(main_thread: MainThreadMarker, sender: PromptSender) -> Retained<Self> {
        let this = Self::alloc(main_thread).set_ivars(DelegateIvars {
            sender: RefCell::new(Some(sender)),
        });
        unsafe { msg_send![super(this), init] }
    }

    fn finish(&self, urls: Option<&NSArray<NSURL>>) {
        let Some(sender) = self.ivars().sender.borrow_mut().take() else {
            return;
        };
        let Some(urls) = urls else {
            deliver(sender, Vec::new());
            return;
        };
        let mut paths = Vec::with_capacity(urls.count());
        for index in 0..urls.count() {
            let url = urls.objectAtIndex(index);
            match path_from_url(&url) {
                Ok(path) => paths.push(path),
                Err(error) => {
                    send_error(sender, error);
                    return;
                }
            }
        }
        // 结果 URL 可能位于沙盒之外：调用方在 oneshot 之后才异步读取或写入，
        // 所以这里开启访问权并留在 PENDING 中，直到下一次打开选择器才停止。
        let mut scoped = Vec::new();
        for index in 0..urls.count() {
            let url = urls.objectAtIndex(index);
            // SAFETY: 与 release_previous 中的 stop 成对，且都在主线程。
            if unsafe { url.startAccessingSecurityScopedResource() } {
                scoped.push(url);
            }
        }
        PENDING.with_borrow_mut(|pending| match pending {
            Some(pending) => pending.scoped.extend(scoped),
            None => {
                for url in scoped {
                    // SAFETY: 刚开启的访问权，此处立即成对停止。
                    unsafe { url.stopAccessingSecurityScopedResource() };
                }
            }
        });
        deliver(sender, paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::executor::block_on;
    use std::path::Path;

    #[test]
    fn open_kind_rejects_unsupported_combinations() {
        let options = |files, directories| PathPromptOptions {
            files,
            directories,
            multiple: false,
            prompt: None,
        };
        assert_eq!(open_kind(&options(true, false)).unwrap(), OpenKind::Files);
        assert_eq!(
            open_kind(&options(false, true)).unwrap(),
            OpenKind::Directories
        );
        assert!(open_kind(&options(true, true)).is_err());
        assert!(open_kind(&options(false, false)).is_err());
    }

    #[test]
    fn sanitized_file_name_keeps_only_the_last_component() {
        assert_eq!(sanitized_file_name(Some("a/b/c.cast")), "c.cast");
        assert_eq!(sanitized_file_name(Some("a\\b.txt")), "b.txt");
        assert_eq!(sanitized_file_name(None), "Untitled");
        assert_eq!(sanitized_file_name(Some("")), "Untitled");
        assert_eq!(sanitized_file_name(Some("..")), "Untitled");
    }

    #[test]
    fn delivering_paths_resolves_each_prompt_kind() {
        let (sender, receiver) = oneshot::channel();
        deliver(
            PromptSender::Paths(sender),
            vec![PathBuf::from("/a"), PathBuf::from("/b")],
        );
        assert_eq!(
            block_on(receiver).unwrap().unwrap(),
            Some(vec![PathBuf::from("/a"), PathBuf::from("/b")])
        );

        let (sender, receiver) = oneshot::channel();
        deliver(
            PromptSender::NewPath(sender),
            vec![PathBuf::from("/a"), PathBuf::from("/b")],
        );
        assert_eq!(
            block_on(receiver).unwrap().unwrap(),
            Some(PathBuf::from("/a"))
        );
    }

    #[test]
    fn an_empty_selection_is_a_cancellation() {
        let (sender, receiver) = oneshot::channel();
        deliver(PromptSender::Paths(sender), Vec::new());
        assert_eq!(block_on(receiver).unwrap().unwrap(), None);

        let (sender, receiver) = oneshot::channel();
        deliver(PromptSender::NewPath(sender), Vec::new());
        assert_eq!(block_on(receiver).unwrap().unwrap(), None);
    }

    #[test]
    fn path_from_url_decodes_file_urls() {
        let url = NSURL::from_file_path("/tmp/a b/c.txt").unwrap();
        assert_eq!(path_from_url(&url).unwrap(), Path::new("/tmp/a b/c.txt"));

        let remote = NSURL::URLWithString(&NSString::from_str("https://example.com/a")).unwrap();
        assert!(path_from_url(&remote).is_err());
    }
}
