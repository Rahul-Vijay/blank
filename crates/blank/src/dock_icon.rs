//! Shows Blank's icon in the Dock and the app switcher while the app runs.

/// Blank's Dock icon as a 512 px PNG, the dark ground from the brand kit.
const ICON: &[u8] = include_bytes!("../assets/brand/icon_512x512.png");

/// Sets the running application's icon image to Blank's own.
///
/// This is called once from the main thread as the app starts. A failure is
/// ignored after one log line, so the app starts the same either way.
#[cfg(target_os = "macos")]
pub fn show() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        tracing::warn!("could not set the Dock icon: not on the main thread");
        return;
    };
    let data = NSData::with_bytes(ICON);
    let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) else {
        tracing::warn!("could not set the Dock icon: the image could not be read");
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    #[expect(
        unsafe_code,
        reason = "AppKit sets the application icon through an unsafe call"
    )]
    // SAFETY: `app` is the shared NSApplication on the main thread and `image`
    // is a live NSImage; AppKit copies the image when the icon is set.
    unsafe {
        app.setApplicationIconImage(Some(&image));
    }
}
