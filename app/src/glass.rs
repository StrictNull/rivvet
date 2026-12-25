//! What we ask macOS, because GPUI does not: about glass and motion.

/// "Reduce transparency" in the accessibility settings of macOS.
#[cfg(target_os = "macos")]
pub fn is_unwanted() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceTransparency()
}

/// "Reduce motion" in the accessibility settings of macOS.
#[cfg(target_os = "macos")]
pub fn is_still() -> bool {
    objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// The blur fills the whole window, also outside the round corners of the panel.
#[cfg(target_os = "macos")]
pub fn round_corners() {
    use objc2_app_kit::{NSApplication, NSVisualEffectView};
    let Some(marker) = objc2::MainThreadMarker::new() else {
        return;
    };
    for window in NSApplication::sharedApplication(marker).windows() {
        let Some(content) = window.contentView() else { continue };
        for view in content.subviews() {
            if let Ok(blur) = view.downcast::<NSVisualEffectView>()
                && let Some(layer) = blur.layer()
            {
                layer.setCornerRadius(f64::from(crate::panel::CORNER));
                layer.setMasksToBounds(true);
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
pub fn is_unwanted() -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub fn is_still() -> bool {
    false
}

#[cfg(not(target_os = "macos"))]
pub fn round_corners() {}
