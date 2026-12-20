use gpui::{App, KeyBinding, actions};

actions!(
    blank,
    [
        Quit,
        NewWindow,
        CloseWindow,
        OpenSettings,
        Dismiss,
        PasteInBar,
        MoveDown,
        MoveUp,
        MovePageDown,
        MovePageUp,
        MoveToFirst,
        MoveToLast,
        OpenRow,
        FocusNext,
        FocusPrev,
        EditSheetField,
        CancelSheetEdit,
        SheetTabNext,
        SheetTabPrev,
        UndoHandChange,
        FormNext,
        FormPrev,
        FormActivate
    ]
);

/// Registers default application keybindings for the current platform.
pub fn bind_default_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewWindow, None),
        KeyBinding::new("cmd-w", CloseWindow, None),
        KeyBinding::new("cmd-,", OpenSettings, Some("BlankWindow")),
        KeyBinding::new("escape", Dismiss, Some("BlankWindow")),
        KeyBinding::new("cmd-v", PasteInBar, Some("BlankWindow")),
        KeyBinding::new("down", MoveDown, Some("BlankWindow")),
        KeyBinding::new("up", MoveUp, Some("BlankWindow")),
        KeyBinding::new("pagedown", MovePageDown, Some("BlankWindow")),
        KeyBinding::new("pageup", MovePageUp, Some("BlankWindow")),
        KeyBinding::new("home", MoveToFirst, Some("BlankWindow")),
        KeyBinding::new("end", MoveToLast, Some("BlankWindow")),
        KeyBinding::new("enter", OpenRow, Some("BlankWindow")),
        KeyBinding::new("tab", FocusNext, Some("BlankWindow")),
        KeyBinding::new("shift-tab", FocusPrev, Some("BlankWindow")),
        KeyBinding::new("enter", EditSheetField, Some("SheetField")),
        KeyBinding::new("escape", CancelSheetEdit, Some("SheetEdit")),
        KeyBinding::new("tab", SheetTabNext, Some("SheetText")),
        KeyBinding::new("shift-tab", SheetTabPrev, Some("SheetText")),
        KeyBinding::new("cmd-z", UndoHandChange, Some("BlankWindow")),
        KeyBinding::new("tab", FormNext, Some("ListForm")),
        KeyBinding::new("shift-tab", FormPrev, Some("ListForm")),
        KeyBinding::new("enter", FormActivate, Some("ListFormButton")),
        KeyBinding::new("space", FormActivate, Some("ListFormButton")),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("ctrl-n", NewWindow, None),
        KeyBinding::new("ctrl-w", CloseWindow, None),
        KeyBinding::new("ctrl-,", OpenSettings, Some("BlankWindow")),
        KeyBinding::new("escape", Dismiss, Some("BlankWindow")),
        KeyBinding::new("ctrl-v", PasteInBar, Some("BlankWindow")),
        KeyBinding::new("down", MoveDown, Some("BlankWindow")),
        KeyBinding::new("up", MoveUp, Some("BlankWindow")),
        KeyBinding::new("pagedown", MovePageDown, Some("BlankWindow")),
        KeyBinding::new("pageup", MovePageUp, Some("BlankWindow")),
        KeyBinding::new("home", MoveToFirst, Some("BlankWindow")),
        KeyBinding::new("end", MoveToLast, Some("BlankWindow")),
        KeyBinding::new("enter", OpenRow, Some("BlankWindow")),
        KeyBinding::new("tab", FocusNext, Some("BlankWindow")),
        KeyBinding::new("shift-tab", FocusPrev, Some("BlankWindow")),
        KeyBinding::new("enter", EditSheetField, Some("SheetField")),
        KeyBinding::new("escape", CancelSheetEdit, Some("SheetEdit")),
        KeyBinding::new("tab", SheetTabNext, Some("SheetText")),
        KeyBinding::new("shift-tab", SheetTabPrev, Some("SheetText")),
        KeyBinding::new("ctrl-z", UndoHandChange, Some("BlankWindow")),
        KeyBinding::new("tab", FormNext, Some("ListForm")),
        KeyBinding::new("shift-tab", FormPrev, Some("ListForm")),
        KeyBinding::new("enter", FormActivate, Some("ListFormButton")),
        KeyBinding::new("space", FormActivate, Some("ListFormButton")),
    ]);
}
