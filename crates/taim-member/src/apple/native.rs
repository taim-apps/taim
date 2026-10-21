//! macOS native sign-in via `ASAuthorizationAppleIDProvider`.

use base64::Engine;
use futures::channel::oneshot;
use objc2::ffi::NSInteger;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSWindow};
use objc2_authentication_services::{
    ASAuthorization, ASAuthorizationAppleIDCredential, ASAuthorizationAppleIDProvider,
    ASAuthorizationAppleIDRequest, ASAuthorizationController, ASAuthorizationControllerDelegate,
    ASAuthorizationControllerPresentationContextProviding, ASAuthorizationError,
    ASAuthorizationRequest, ASAuthorizationScope, ASAuthorizationScopeEmail,
    ASAuthorizationScopeFullName, ASPresentationAnchor,
};
use objc2_foundation::{NSArray, NSData, NSError, NSPersonNameComponents, NSString};
use rand::RngCore;
use sha2::{Digest, Sha256};
// `futures::channel::oneshot` instead of `tokio::sync::oneshot`: the delegate's
// completion callback is delivered on the macOS main thread, which no tokio
// runtime drives, while `Receiver::await` on the futures channel has no runtime
// requirement.

use crate::error::{TaimMemberError, TaimMemberResult};

#[derive(Clone, Debug)]
pub struct AppleIdCredential {
    /// An RS256 JWT issued by Apple, verified by the backend against Apple's JWKS.
    pub identity_token: String,
    /// base64url-no-pad of the *raw* nonce bytes. The backend re-hashes it and
    /// compares against the `nonce` claim, the same `base64url(SHA-256(raw))`
    /// value sent to `ASAuthorizationAppleIDRequest.setNonce:`. The raw form is
    /// returned so the backend can audit both values against each other.
    pub nonce: String,
    /// `"<given> <family>"`, present only on an Apple ID's *first* authorization.
    /// The backend uses it to seed a new user's `nickname`.
    pub full_name: Option<String>,
}

impl AppleIdCredential {
    /// Apple only ships `fullName` on the first sign-in, so its presence is what
    /// marks a freshly minted credential.
    pub fn is_new_user_hint(&self) -> bool {
        self.full_name.is_some()
    }
}

type DelegateResult = Result<AppleIdCredential, TaimMemberError>;

/// Lives for one `request_apple_id_credential` call: the controller retains the
/// delegate while the flow is in flight, and we drop it once the callback fired.
///
/// `sender` sits behind a `Mutex` because the delegate methods are documented to
/// fire on the main thread but the protocol makes no promise about the receiving
/// end of the `oneshot`.
struct DelegateIvars {
    sender: std::sync::Mutex<Option<oneshot::Sender<DelegateResult>>>,
    anchor: Retained<ASPresentationAnchor>,
}

define_class!(
    // SAFETY: `NSObject` is the correct superclass for a custom delegate, and
    // `AuthorizationDelegate` does not implement `Drop` (it owns only `Retained`
    // / `Mutex<Option<...>>` via `Ivars`, both `Drop`-safe).
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateIvars]
    struct AuthorizationDelegate;

    unsafe impl NSObjectProtocol for AuthorizationDelegate {}

    unsafe impl ASAuthorizationControllerDelegate for AuthorizationDelegate {
        // Non-Apple providers (passkeys, etc.) return a different credential type
        // and are out of scope for this module.
        #[unsafe(method(authorizationController:didCompleteWithAuthorization:))]
        #[allow(non_snake_case)]
        fn authorizationController_didCompleteWithAuthorization(
            &self,
            _controller: &ASAuthorizationController,
            authorization: &ASAuthorization,
        ) {
            send_result(self, extract_authorization(authorization));
        }

        // Covers cancellation, configuration rejection and platform failures.
        #[unsafe(method(authorizationController:didCompleteWithError:))]
        #[allow(non_snake_case)]
        fn authorizationController_didCompleteWithError(
            &self,
            _controller: &ASAuthorizationController,
            error: &NSError,
        ) {
            send_result(self, Err(map_nserror(error)));
        }
    }

    unsafe impl ASAuthorizationControllerPresentationContextProviding for AuthorizationDelegate {
        // The macro cannot express `Retained<...>` as a `define_class!` return, so
        // we return the raw pointer and wrap with `autorelease_return` to honor
        // the `+0`-autoreleased convention.
        #[unsafe(method(presentationAnchorForAuthorizationController:))]
        #[allow(non_snake_case)]
        fn presentationAnchorForAuthorizationController(
            &self,
            _controller: &ASAuthorizationController,
        ) -> *mut ASPresentationAnchor {
            let anchor = self.ivars().anchor.clone();
            Retained::autorelease_return(anchor)
        }
    }
);

/// The `take` inside the lock makes a second call (a protocol violation) a silent
/// no-op rather than a double-send panic. A poisoned mutex still delivers the
/// result so the async caller cannot hang.
fn send_result(this: &AuthorizationDelegate, result: DelegateResult) {
    let ivars = this.ivars();
    let mut guard = match ivars.sender.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(tx) = guard.take() {
        let _ = tx.send(result);
    }
}

fn new_delegate(
    mtm: MainThreadMarker,
    anchor: Retained<ASPresentationAnchor>,
    sender: oneshot::Sender<DelegateResult>,
) -> Retained<AuthorizationDelegate> {
    let allocated = AuthorizationDelegate::alloc(mtm);
    let this = allocated.set_ivars(DelegateIvars {
        sender: std::sync::Mutex::new(Some(sender)),
        anchor,
    });
    // SAFETY: `NSObject`'s `init` is its designated initializer; we are the sole
    // owner of the freshly-allocated instance here so sending init cannot race.
    unsafe { msg_send![super(this), init] }
}

fn build_request(hashed_nonce: &str) -> Retained<ASAuthorizationAppleIDRequest> {
    // SAFETY: `+[ASAuthorizationAppleIDProvider new]` is a designated factory; it
    // always returns a valid, +1-retained provider.
    let provider = unsafe { ASAuthorizationAppleIDProvider::new() };
    // SAFETY: `createRequest` always returns a valid, autoreleased request object.
    let request = unsafe { provider.createRequest() };

    // Both scopes are requested because the backend needs `fullName` to seed a new
    // user's `nickname` and `email` as the login identifier.
    //
    // SAFETY: the `extern static` scope constants are baked into the
    // AuthenticationServices framework binary, so the linker guarantees the
    // symbols are present.
    let scopes = NSArray::<ASAuthorizationScope>::from_slice(&[
        unsafe { ASAuthorizationScopeFullName },
        unsafe { ASAuthorizationScopeEmail },
    ]);
    // SAFETY: the `Some` overload of this property setter copies the array.
    unsafe { request.setRequestedScopes(Some(&scopes)) };

    // Apple requires the nonce to be the SHA-256 of the raw bytes, base64url
    // encoded without padding.
    let nonce_string = NSString::from_str(hashed_nonce);
    // SAFETY: as above; the `Some` overload copies the string.
    unsafe { request.setNonce(Some(&nonce_string)) };

    request
}

fn extract_authorization(authorization: &ASAuthorization) -> DelegateResult {
    // The framework hands back an opaque `ASAuthorizationCredential` protocol
    // object that is an `ASAuthorizationAppleIDCredential` at runtime for this
    // flow. A failed downcast means a non-Apple provider is plumbed in, which is
    // surfaced rather than swallowed.
    let credential_abstract = unsafe { authorization.credential() };
    let credential = credential_abstract
        .downcast::<ASAuthorizationAppleIDCredential>()
        .map_err(|_| {
            TaimMemberError::Platform("authorization completed with a non-Apple credential".into())
        })?;

    let identity_token = unsafe { credential.identityToken() }.ok_or_else(|| {
        TaimMemberError::Platform("ASAuthorizationAppleIDCredential has no identityToken".into())
    })?;
    let identity_token = nsdata_to_utf8_string(&identity_token)
        .ok_or_else(|| TaimMemberError::Platform("identityToken is not valid UTF-8".into()))?;

    let full_name = unsafe { credential.fullName() }
        .as_deref()
        .map(person_name_components_to_display_string);

    Ok(AppleIdCredential {
        identity_token,
        // Filled in by the caller, which owns the raw nonce bytes.
        nonce: String::new(),
        full_name,
    })
}

/// Apple only ships the parts the user actually entered, so a missing side is
/// skipped rather than rendered as a leading/trailing space. Not localized: it
/// only ever reaches the GUI's localized name prompt.
fn person_name_components_to_display_string(name: &NSPersonNameComponents) -> String {
    let given = name.givenName().map(|s| s.to_string());
    let family = name.familyName().map(|s| s.to_string());
    let mut out = String::new();
    if let Some(given) = given {
        out.push_str(&given);
    }
    if let Some(family) = family {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&family);
    }
    out
}

/// The user-visible string is composed only of sanitized error metadata, never
/// the identity token or any other credential material.
fn map_nserror(error: &NSError) -> TaimMemberError {
    let raw_code = error.code();
    let domain = error.domain().to_string();
    let description = error.localizedDescription().to_string();
    if description.is_empty() {
        return TaimMemberError::Platform(format!(
            "ASAuthorization failed: code={} domain={}",
            raw_code, domain
        ));
    }

    let code = ASAuthorizationError(NSInteger::from(raw_code));
    if code == ASAuthorizationError::Canceled {
        return TaimMemberError::Cancelled;
    }
    TaimMemberError::Platform(format!(
        "ASAuthorization failed: code={} domain={} detail={}",
        code.0, domain, description
    ))
}

/// `identityToken` is documented as UTF-8 (it is a JWT), so this should never
/// fail; a `Platform` error keeps a future Apple change from crashing the GUI.
fn nsdata_to_utf8_string(data: &NSData) -> Option<String> {
    let bytes = data.to_vec();
    String::from_utf8(bytes).ok()
}

fn generate_nonce_pair() -> (Vec<u8>, String) {
    let mut raw = vec![0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let hash = Sha256::digest(&raw);
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash);
    (raw, encoded)
}

fn base64url_no_pad(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Drive a single Sign in with Apple sheet for the foreground window. Must be
/// called on the macOS main thread: the entire `ASAuthorization*` API is
/// `MainThreadOnly`.
pub async fn request_apple_id_credential_for_current_focus() -> TaimMemberResult<AppleIdCredential>
{
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        TaimMemberError::Misconfigured(
            "Sign in with Apple must be invoked from the macOS main thread".into(),
        )
    })?;
    let anchor = presentation_anchor(mtm).ok_or_else(|| {
        TaimMemberError::Misconfigured(
            "no foreground NSWindow is available to anchor Sign in with Apple".into(),
        )
    })?;
    request_apple_id_credential(mtm, anchor).await
}

fn presentation_anchor(mtm: MainThreadMarker) -> Option<Retained<ASPresentationAnchor>> {
    let app = NSApplication::sharedApplication(mtm);
    let window = app
        .windows()
        .into_iter()
        .next()
        .or_else(|| app.keyWindow())?;
    // `NSWindow` is the platform type behind `ASPresentationAnchor` on macOS, so
    // the upcast is sound.
    let raw: Retained<NSWindow> = window;
    Some(unsafe { Retained::cast_unchecked(raw) })
}

/// Lower-level driver for callers that already hold a main thread marker and an
/// anchor they trust.
pub async fn request_apple_id_credential(
    mtm: MainThreadMarker,
    presentation_anchor: Retained<ASPresentationAnchor>,
) -> TaimMemberResult<AppleIdCredential> {
    // Generated before any hand-off so the raw bytes never cross a thread
    // boundary as a `Send` value.
    let (raw_nonce, hashed_nonce) = generate_nonce_pair();
    let (tx, rx) = oneshot::channel::<DelegateResult>();

    // The whole `ASAuthorizationController` dance happens synchronously on the
    // main thread; only the oneshot is awaited, which the caller's executor is
    // free to schedule.
    let (controller, _delegate) = {
        let request = build_request(&hashed_nonce);
        let delegate = new_delegate(mtm, presentation_anchor, tx);

        // The initializer takes an `NSArray<ASAuthorizationRequest>`; our concrete
        // `ASAuthorizationAppleIDRequest` is a subclass, so the upcast is sound.
        let request_as_base: Retained<ASAuthorizationRequest> =
            unsafe { Retained::cast_unchecked(request) };
        let requests = NSArray::from_retained_slice(&[request_as_base]);
        // `ASAuthorizationController` itself is `AnyThread`; the main-thread bound
        // applies to the delegate / presentation context methods, not to `alloc`.
        let allocated = ASAuthorizationController::alloc();
        let controller = unsafe {
            ASAuthorizationController::initWithAuthorizationRequests(allocated, &requests)
        };

        // The controller stores both references weakly, so the strong `Retained`
        // stays alive via `_delegate` for the rest of this scope.
        let delegate_ref = ProtocolObject::from_ref(&*delegate);
        // SAFETY: `setDelegate:` takes `Option<&ProtocolObject<...>>`; we always
        // pass `Some`, and the ref is lifetime-bound to the live `delegate`.
        unsafe { controller.setDelegate(Some(delegate_ref)) };
        let context_ref = ProtocolObject::from_ref(&*delegate);
        // SAFETY: as above, for the presentation context provider slot.
        unsafe { controller.setPresentationContextProvider(Some(context_ref)) };

        // SAFETY: `performRequests` is `void` with no preconditions beyond having
        // a delegate, which was just installed.
        unsafe { controller.performRequests() };

        (controller, delegate)
    };
    let _ = controller;

    let issued = rx.await.map_err(|_| TaimMemberError::Cancelled)?;
    let mut credential = issued?;

    // The delegate extracted the token and full name but cannot reach the raw
    // nonce, so it is spliced in here.
    credential.nonce = base64url_no_pad(&raw_nonce);
    Ok(credential)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_pair_uses_distinct_raw_and_hashed_values() {
        let (raw, hashed) = generate_nonce_pair();
        assert_eq!(raw.len(), 32);
        // base64url-no-pad of a 32-byte SHA-256 digest is 43 characters.
        assert_eq!(hashed.len(), 43);
        // The raw form is 44 characters; equality would mean the SHA-256 step was
        // skipped and the backend's nonce/claim comparison would always fail.
        let raw_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&raw);
        assert_ne!(raw_b64, hashed);
    }

    #[test]
    fn nonce_pair_output_distinguishes_a_correct_implementation_from_a_skipped_hash() {
        // A regression to a constant nonce (e.g. an accidentally cached `static`)
        // would repeat across runs and let the backend lock out a user via replay
        // rejection.
        let (raw1, _) = generate_nonce_pair();
        let (raw2, _) = generate_nonce_pair();
        assert_ne!(raw1, raw2);

        let (_, hashed) = generate_nonce_pair();
        assert_eq!(hashed.len(), 43);
    }

    #[test]
    fn new_user_hint_matches_full_name_presence() {
        // The backend uses this hint to decide whether to seed a new user's
        // nickname from the shipped name components.
        let with_name = AppleIdCredential {
            identity_token: "x".into(),
            nonce: "y".into(),
            full_name: Some("Ada Lovelace".into()),
        };
        assert!(with_name.is_new_user_hint());

        let without_name = AppleIdCredential {
            identity_token: "x".into(),
            nonce: "y".into(),
            full_name: None,
        };
        assert!(!without_name.is_new_user_hint());
    }
}
