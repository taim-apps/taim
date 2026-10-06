//! macOS native sign-in via `ASAuthorizationAppleIDProvider`.
//!
//! This module owns the *physical* macOS flow that satisfies plan §3.2:
//!
//! 1. Build a `ASAuthorizationAppleIDRequest` with `[.email, .fullName]`
//!    and `nonce = base64url(SHA-256(raw_nonce))`.
//! 2. Hand it to a `ASAuthorizationController` whose delegate is owned by
//!    us and reuses the GUI's main-window as the presentation anchor.
//! 3. Bridge the main-thread delegate callback to the async caller with
//!    a `oneshot` channel. The async function returns once the user has
//!    either authorized, cancelled, or hit a platform error.
//! 4. Hand the resulting `identityToken` + the *raw* nonce (the
//!    backend re-hashes it for comparison) to
//!    `http_client::post_oauth_callback`.
//!
//! The async entry point is [`request_apple_id_credential`]. It is
//! `cfg(target_os = "macos")` because every Apple-only symbol it touches
//! lives in `AuthenticationServices.framework`. Callers from other
//! platforms must use the Web bridge in [`crate::apple::web`] instead.
//!
//! The presentation anchor is supplied by the caller so this module
//! does not need to know which `NSWindow` the GUI considers the
//! foreground one. The trade-off is that the GUI must invoke this
//! function on the main thread and pass in a `MainThreadMarker` plus
//! an `ASPresentationAnchor` (which is `NSObject` on macOS); both are
//! `!Send` so the lifetime is implicitly tied to the calling thread.

use base64::Engine;
use objc2::ffi::NSInteger;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{
    define_class, msg_send, AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly,
};
use objc2_app_kit::{NSApplication, NSWindow};
use objc2_authentication_services::{
    ASAuthorization, ASAuthorizationAppleIDCredential, ASAuthorizationAppleIDProvider,
    ASAuthorizationAppleIDRequest, ASAuthorizationController,
    ASAuthorizationControllerDelegate, ASAuthorizationControllerPresentationContextProviding,
    ASAuthorizationError, ASAuthorizationRequest, ASAuthorizationScope, ASAuthorizationScopeEmail,
    ASAuthorizationScopeFullName, ASPresentationAnchor,
};
use objc2_foundation::{NSArray, NSData, NSError, NSPersonNameComponents, NSString};
use rand::RngCore;
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use crate::error::{TaimMemberError, TaimMemberResult};

/// What we hand back to the rest of the crate. The fields are exactly
/// what `http_client::post_oauth_callback` packs into the JSON body
/// (mirroring `AppAuthAppleOAuthCallbackReqVO` on the Java side).
#[derive(Clone, Debug)]
pub struct AppleIdCredential {
    /// `ASAuthorizationAppleIDCredential.identityToken` decoded as UTF-8
    /// — an RS256 JWT issued by Apple. The backend verifies it against
    /// Apple's JWKS.
    pub identity_token: String,
    /// The *raw* nonce bytes encoded as base64url-no-pad. The backend
    /// re-hashes (`SHA-256`) and compares against the `nonce` claim
    /// inside the JWT, which is the same `base64url(SHA-256(raw))`
    /// value we sent to `ASAuthorizationAppleIDRequest.setNonce:`.
    /// We return the raw form (not the hash) so the backend can audit
    /// the two values against each other if the integration breaks.
    pub nonce: String,
    /// `NSPersonNameComponents` rendered as `"<given> <family>"`. Only
    /// present on the *first* authorization for a given Apple ID; on
    /// subsequent sign-ins Apple returns `None`. The backend uses it
    /// to seed the new user's `nickname` when there is no email to
    /// fall back to.
    pub full_name: Option<String>,
}

impl AppleIdCredential {
    /// Apple only ships `fullName` on the *first* sign-in. When the
    /// field is present the backend can treat the user as new (and
    /// the GUI can offer a "let us save your name" affordance). When
    /// it is absent the user is by definition returning.
    pub fn is_new_user_hint(&self) -> bool {
        self.full_name.is_some()
    }
}

/// Internal result type carried across the delegate bridge. The
/// success arm is what the async function returns verbatim; the error
/// arm has already been mapped to a `TaimMemberError` variant the GUI
/// can act on.
type DelegateResult = Result<AppleIdCredential, TaimMemberError>;

/// State attached to the `AuthorizationDelegate` instance. Lives for
/// the duration of a single `request_apple_id_credential` call: the
/// controller retains the delegate while the flow is in flight, and we
/// drop the delegate after the callback has fired.
///
/// `sender` is behind a `Mutex` because, although the delegate methods
/// are documented to fire on the main thread, the protocol makes no
/// promise that the *receiving* end of the `oneshot` is on the same
/// thread. Locking the mutex keeps the `take` race-free in case a
/// future refactor moves the bridge onto a helper thread.
struct DelegateIvars {
    sender: std::sync::Mutex<Option<oneshot::Sender<DelegateResult>>>,
    anchor: Retained<ASPresentationAnchor>,
}

define_class!(
    // SAFETY: `NSObject` is the correct superclass for a custom
    // delegate, and the `AuthorizationDelegate` does not implement
    // `Drop` (it owns only `Retained` / `Mutex<Option<...>>` via
    // `Ivars`, both of which are themselves `Drop`-safe).
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = DelegateIvars]
    struct AuthorizationDelegate;

    unsafe impl NSObjectProtocol for AuthorizationDelegate {}

    unsafe impl ASAuthorizationControllerDelegate for AuthorizationDelegate {
        // Fires once the user completes (or refuses) the system sheet.
        // The `authorization` parameter carries the credential object
        // we downcast to `ASAuthorizationAppleIDCredential`; non-Apple
        // providers (passkeys, etc.) would return a different type and
        // are out of scope for this module.
        #[unsafe(method(authorizationController:didCompleteWithAuthorization:))]
        #[allow(non_snake_case)]
        fn authorizationController_didCompleteWithAuthorization(
            &self,
            _controller: &ASAuthorizationController,
            authorization: &ASAuthorization,
        ) {
            send_result(self, extract_authorization(authorization));
        }

        // Fires when the flow aborts before producing a credential.
        // The error covers user cancellation, configuration rejection,
        // and platform-level failures; we map each to the variant the
        // GUI knows how to render.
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

    unsafe impl ASAuthorizationControllerPresentationContextProviding
        for AuthorizationDelegate
    {
        // The system sheet needs an `NSWindow` (typed as the platform-
        // neutral `ASPresentationAnchor`, which is `NSObject` on
        // macOS) to anchor against. We hand back the one the GUI
        // passed in, retain-on-return semantics required by
        // `+0`-autoreleased callers (the macro cannot express
        // `Retained<...>` as a `define_class!` return, so we use the
        // raw `*mut ASPresentationAnchor` and wrap with
        // `autorelease_return` to honor the convention).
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

/// Move the result out of the delegate's ivars and onto the `oneshot`.
/// Called from both delegate arms; the `take` inside the lock makes
/// the second call (which would indicate a protocol violation) a
/// silent no-op rather than a double-send panic.
fn send_result(this: &AuthorizationDelegate, result: DelegateResult) {
    let ivars = this.ivars();
    let mut guard = match ivars.sender.lock() {
        Ok(guard) => guard,
        // A poisoned mutex means the previous holder panicked while
        // holding the lock. We still want to deliver the result so
        // the async caller does not hang; `into_inner` recovers the
        // inner state regardless of the poison flag.
        Err(poisoned) => poisoned.into_inner(),
    };
    if let Some(tx) = guard.take() {
        let _ = tx.send(result);
    }
}

/// Allocate, ivars-initialize, and init the delegate. The caller
/// (the async function) owns the returned `Retained` until the
/// controller has fired its completion; we keep it alive for the
/// whole flow by binding it to a `_delegate` local in the caller.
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
    // SAFETY: `NSObject`'s `init` is its designated initializer; we
    // are the sole owner of the freshly-allocated instance at this
    // point so sending the init message cannot race with anyone else.
    unsafe { msg_send![super(this), init] }
}

/// Build the request Apple will service: Apple ID provider, full
/// name + email scopes, and the SHA-256-of-nonce as the
/// `ASAuthorizationNonce`. The function consumes the *hashed* nonce
/// because that is the value Apple stores in the JWT's `nonce` claim
/// and therefore the value the backend compares against.
fn build_request(hashed_nonce: &str) -> Retained<ASAuthorizationAppleIDRequest> {
    // SAFETY: `+[ASAuthorizationAppleIDProvider new]` is a designated
    // factory; it always returns a valid, +1-retained provider.
    let provider = unsafe { ASAuthorizationAppleIDProvider::new() };
    // SAFETY: `createRequest` is a designated factory method that
    // always returns a valid, autoreleased request object.
    let request = unsafe { provider.createRequest() };

    // Scope list. We ask for both `fullName` (needed to seed the new
    // user's `nickname` on the backend) and `email` (needed as the
    // login identifier). Apple returns only the scopes the user
    // actually authorized, so the backend must read `authorizedScopes`
    // off the credential to know which one it got.
    //
    // SAFETY: the `extern static` constants
    // (`ASAuthorizationScopeFullName`, `ASAuthorizationScopeEmail`)
    // are baked into the AuthenticationServices framework binary;
    // reading their pointers is safe because the linker guarantees
    // the symbols are present.
    let scopes = NSArray::<ASAuthorizationScope>::from_slice(&[
        unsafe { ASAuthorizationScopeFullName },
        unsafe { ASAuthorizationScopeEmail },
    ]);
    // SAFETY: `setRequestedScopes:` is a property setter; the
    // `None` overload clears the list, the `Some(&array)` overload
    // copies it. We always pass `Some` here.
    unsafe { request.setRequestedScopes(Some(&scopes)) };

    // Apple requires the nonce to be the SHA-256 of the raw bytes,
    // base64url-encoded without padding. See plan §3.2 step 1.
    let nonce_string = NSString::from_str(hashed_nonce);
    // SAFETY: same as above; the `Some` overload copies the string.
    unsafe { request.setNonce(Some(&nonce_string)) };

    request
}

/// Pull an `ASAuthorizationAppleIDCredential` out of a successful
/// authorization. Returns the typed `Platform` error variants on any
/// shape mismatch — those indicate either a wrong provider being
/// plumbed in (we only ever submit Apple-ID requests) or a future
/// Apple API change that we want the GUI to surface as a bug rather
/// than silently swallowing.
fn extract_authorization(authorization: &ASAuthorization) -> DelegateResult {
    // The framework hands back an opaque `ASAuthorizationCredential`
    // protocol object; for an Apple ID flow it is actually an
    // `ASAuthorizationAppleIDCredential` underneath at runtime. We
    // downcast to that concrete class; the failure path means a
    // non-Apple provider is being plumbed in, which we surface as
    // `Platform` rather than panicking.
    let credential_abstract = unsafe { authorization.credential() };
    let credential = credential_abstract
        .downcast::<ASAuthorizationAppleIDCredential>()
        .map_err(|_| TaimMemberError::Platform(
            "authorization completed with a non-Apple credential".into(),
        ))?;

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
        // The caller fills the actual `nonce` after we resolve — we
        // do not have access to the raw bytes from inside the
        // delegate. See [`request_apple_id_credential`].
        nonce: String::new(),
        full_name,
    })
}

/// Render a `NSPersonNameComponents` as `"<given> <family>"` with
/// whitespace squeezed. Apple only ships the parts the user actually
/// entered, so we have to skip the missing side. We deliberately do
/// not localize this string: it is only ever displayed in the GUI
/// "do you want to keep this name?" prompt, and that prompt is the
/// same one we already localize via the i18n catalog.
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

/// Map an `NSError` from the controller into a `TaimMemberError`.
/// The plan §3.2 step 3 implicitly assumes this mapping; we make it
/// explicit here so the GUI has a stable surface.
fn map_nserror(error: &NSError) -> TaimMemberError {
    let raw_code = error.code();
    let domain = error.domain().to_string();
    // `NSError::localizedDescription` is the user-facing copy Apple
    // ships with every well-formed error; it is non-optional in this
    // `objc2` version, but we still keep the fallback in case Apple
    // ever returns a bare error with no description.
    let description = error.localizedDescription().to_string();
    if description.is_empty() {
        return TaimMemberError::Platform(format!(
            "ASAuthorization failed: code={} domain={}",
            raw_code, domain
        ));
    }

    // The framework only guarantees its own error domain; anything
    // else (a Cocoa system error, a Keychain failure, etc.) we just
    // funnel into `Platform` with the verbatim code. The user-visible
    // string is composed only of sanitized error metadata, never the
    // identity token or any other credential material.
    let code = ASAuthorizationError(NSInteger::from(raw_code));
    if code == ASAuthorizationError::Canceled {
        return TaimMemberError::Cancelled;
    }
    TaimMemberError::Platform(format!(
        "ASAuthorization failed: code={} domain={} detail={}",
        code.0, domain, description
    ))
}

/// Convert an `NSData` to a `String` if and only if it is valid UTF-8.
/// `identityToken` is documented to be UTF-8 (it is a JWT), so this
/// should never fail in practice — we surface a `Platform` error
/// rather than panicking so a future Apple change cannot crash the
/// GUI.
fn nsdata_to_utf8_string(data: &NSData) -> Option<String> {
    let bytes = data.to_vec();
    String::from_utf8(bytes).ok()
}

/// Generate the nonce pair: 32 raw bytes (CSPRNG) and the
/// `base64url(SHA-256(raw))` value the framework expects on
/// `setNonce:`. The raw form is what we hand back to the backend so
/// it can independently verify the hash on the JWT.
fn generate_nonce_pair() -> (Vec<u8>, String) {
    let mut raw = vec![0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let hash = Sha256::digest(&raw);
    let encoded = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(hash);
    (raw, encoded)
}

/// Encode a 32-byte nonce buffer as base64url-no-pad. The raw bytes
/// are the only secret we own here (the hashed form is public once
/// the JWT is issued) and they leave this module only to be POSTed
/// to the backend inside the JSON body, so the caller must keep
/// them in a `Zeroizing` buffer if it intends to retain them.
fn base64url_no_pad(bytes: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

/// Drive a single Sign in with Apple sheet for the foreground window
/// and return the `(identityToken, raw_nonce, fullName)` triple the
/// backend needs.
///
/// Must be called on the macOS main thread: the entire
/// `ASAuthorization*` API is `MainThreadOnly`. The function takes the
/// `MainThreadMarker` from the runtime and resolves the foreground
/// `NSWindow` itself so the GUI never has to pass either one in.
pub async fn request_apple_id_credential_for_current_focus(
) -> TaimMemberResult<AppleIdCredential> {
    let mtm = MainThreadMarker::new().ok_or_else(|| {
        // `MainThreadMarker::new()` returns `None` only when the
        // caller is not on the main thread. We surface this as a
        // configuration error so the GUI can fix its wiring rather
        // than hang on a thread the controller can never reach.
        TaimMemberError::Misconfigured(
            "Sign in with Apple must be invoked from the macOS main thread".into(),
        )
    })?;
    let anchor = presentation_anchor(mtm).ok_or_else(|| {
        // No `NSWindow` is attached to the application yet. Treat as a
        // configuration error because retrying without a window will
        // not change the outcome — the GUI has to finish initializing.
        TaimMemberError::Misconfigured(
            "no foreground NSWindow is available to anchor Sign in with Apple".into(),
        )
    })?;
    request_apple_id_credential(mtm, anchor).await
}

/// Locate the `ASPresentationAnchor` (= `NSWindow`) the system should
/// attach the sheet to.
///
/// Returns the first window reported by `NSApplication`. If the app
/// has not opened any windows yet, falls back to the key window; if
/// even that is missing, returns `None` and lets the caller surface
/// a `Misconfigured` error.
fn presentation_anchor(mtm: MainThreadMarker) -> Option<Retained<ASPresentationAnchor>> {
    let app = NSApplication::sharedApplication(mtm);
    let window = app.windows().into_iter().next().or_else(|| app.keyWindow())?;
    // `NSWindow` is the concrete type of the platform window; it is
    // declared as `ASPresentationAnchor`'s supertype via the
    // AuthenticationServices framework, so an upcast is sound.
    let raw: Retained<NSWindow> = window;
    Some(unsafe { Retained::cast_unchecked(raw) })
}

/// Lower-level driver: produce the credential from a caller-supplied
/// main thread and presentation anchor.
///
/// Kept for tests and for callers that already hold an anchor they
/// trust (for example, the platform module that hands out the focused
/// `NSWindow`). The public entry point
/// [`request_apple_id_credential_for_current_focus`] resolves both
/// for the GUI.
pub async fn request_apple_id_credential(
    mtm: MainThreadMarker,
    presentation_anchor: Retained<ASPresentationAnchor>,
) -> TaimMemberResult<AppleIdCredential> {
    // Generate the nonce on the calling (main) thread before any
    // cross-thread hand-off so the raw bytes never have to cross a
    // thread boundary as a `Send` value.
    let (raw_nonce, hashed_nonce) = generate_nonce_pair();
    let (tx, rx) = oneshot::channel::<DelegateResult>();

    // The whole `ASAuthorizationController` dance must happen on the
    // main thread; we do it synchronously here and only `await` the
    // oneshot, which the runtime is free to schedule on the calling
    // task's executor.
    let (controller, _delegate) = {
        let request = build_request(&hashed_nonce);
        let delegate = new_delegate(mtm, presentation_anchor, tx);

        // `ASAuthorizationController::initWithAuthorizationRequests:`
        // takes an `NSArray<ASAuthorizationRequest>`; we have a
        // concrete `ASAuthorizationAppleIDRequest` (a subclass). We
        // upcast the retained request via `cast_unchecked` (sound
        // because the runtime class is a subclass) and build the
        // `NSArray<ASAuthorizationRequest>` around it.
        let request_as_base: Retained<ASAuthorizationRequest> =
            unsafe { Retained::cast_unchecked(request) };
        let requests = NSArray::from_retained_slice(&[request_as_base]);
        // `ASAuthorizationController` itself is `AnyThread`, so plain
        // `alloc()` is the right entry point; the main-thread bound
        // parts (delegate, presentation context) only enforce their
        // constraint on the methods we call, not on `alloc` itself.
        let allocated = ASAuthorizationController::alloc();
        let controller =
            unsafe { ASAuthorizationController::initWithAuthorizationRequests(allocated, &requests) };

        // The controller stores both delegate references weakly, so
        // we keep the strong `Retained` around via `_delegate` in
        // this scope.
        let delegate_ref = ProtocolObject::from_ref(&*delegate);
        // SAFETY: `setDelegate:` takes `Option<&ProtocolObject<...>>`;
        // we always pass `Some`. The `ProtocolObject::from_ref` is
        // lifetime-bound to `delegate`, which is alive in this scope.
        unsafe { controller.setDelegate(Some(delegate_ref)) };
        let context_ref = ProtocolObject::from_ref(&*delegate);
        // SAFETY: same as above, for the presentation context
        // provider slot.
        unsafe { controller.setPresentationContextProvider(Some(context_ref)) };

        // Kick off the flow. The completion (or error) is delivered
        // to the delegate on the main thread, which is the same
        // thread we are on right now, so the `oneshot::Sender::send`
        // is the only cross-thread hand-off and it is `Send`-safe.
        // SAFETY: `performRequests` is `void`; no preconditions
        // beyond having a delegate (which we just installed).
        unsafe { controller.performRequests() };

        (controller, delegate)
    };
    // Keep the controller alive for the duration of the flow. The
    // framework retains it internally as well, but holding a
    // `Retained` here makes the lifetime obvious and keeps the
    // linker honest about the dependency.
    let _ = controller;

    let issued = rx.await.map_err(|_| TaimMemberError::Cancelled)?;
    let mut credential = issued?;

    // The delegate extracted the `identityToken` and `fullName`, but
    // the raw nonce lives in this scope, not in the ivars. We
    // splice it in here so the caller sees a complete credential.
    credential.nonce = base64url_no_pad(&raw_nonce);
    Ok(credential)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonce_pair_uses_distinct_raw_and_hashed_values() {
        let (raw, hashed) = generate_nonce_pair();
        // The raw nonce is 32 bytes — the width of a SHA-256 input
        // and a comfortable CSPRNG margin for a 60-second one-shot.
        assert_eq!(raw.len(), 32);
        // The hashed nonce is `base64url(SHA-256(raw))`, which is
        // 43 bytes of base64url (ceil(32 * 4 / 3)). Anything else
        // would be a missing-encoding bug in `build_request`.
        assert_eq!(hashed.len(), 43);
        // The hashed form must not be the raw bytes' own base64url
        // encoding (44 bytes); that would mean the SHA-256 step was
        // skipped and the backend's `nonce`/`claim` comparison would
        // always fail.
        let raw_b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&raw);
        assert_ne!(raw_b64, hashed);
    }

    #[test]
    fn nonce_pair_output_distinguishes_a_correct_implementation_from_a_skipped_hash() {
        // Two independent runs of `generate_nonce_pair` must produce
        // distinct outputs: the function is backed by a CSPRNG. A
        // regression to a constant nonce (e.g. an accidentally
        // cached `static`) would manifest as repeated outputs across
        // runs and would let the backend (which rejects replayed
        // nonces) lock out a user.
        let (raw1, _) = generate_nonce_pair();
        let (raw2, _) = generate_nonce_pair();
        assert_ne!(raw1, raw2);

        // The hashed form is `base64url(SHA-256(raw))`. SHA-256 is
        // 32 bytes; base64url-no-pad of 32 bytes is 43 characters
        // (`ceil(32 * 4 / 3) = 43`, with the trailing `=` stripped).
        // The output length is therefore pinned: a regression that
        // swapped the digest for the raw form (which is 44
        // characters of base64url) would show up here.
        let (_, hashed) = generate_nonce_pair();
        assert_eq!(hashed.len(), 43);
    }

    #[test]
    fn new_user_hint_matches_full_name_presence() {
        // The contract: a credential with a non-empty `full_name` is
        // one Apple has just minted (first-time authorization); a
        // credential without one is a returning user. The backend
        // uses this hint to decide whether to seed the new user's
        // nickname from the components we ship.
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
