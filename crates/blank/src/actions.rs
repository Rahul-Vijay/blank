use gpui::{App, KeyBinding, actions};

actions!(blank, [Quit, NewWindow, CloseWindow, Dismiss]);

/// Registers default application keybindings for the current platform.
pub fn bind_default_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewWindow, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("escape", Dismiss, Some("BlankWindow")),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-n", NewWindow, None),
        KeyBinding::new("ctrl-w", CloseWindow, None),
        KeyBinding::new("escape", Dismiss, Some("BlankWindow")),
    ]);
}
