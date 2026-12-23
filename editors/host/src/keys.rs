//! Key names and pointer shapes as egui knows them.

use blank_editor_wire::CursorShape;
use egui::Key;

/// The wire pointer shape for an egui cursor icon.
pub fn cursor_shape(icon: egui::CursorIcon) -> CursorShape {
    match icon {
        egui::CursorIcon::Text | egui::CursorIcon::VerticalText => CursorShape::Text,
        egui::CursorIcon::PointingHand => CursorShape::PointingHand,
        egui::CursorIcon::Grab => CursorShape::Grab,
        egui::CursorIcon::Grabbing => CursorShape::Grabbing,
        egui::CursorIcon::Crosshair | egui::CursorIcon::Cell => CursorShape::Crosshair,
        egui::CursorIcon::NotAllowed | egui::CursorIcon::NoDrop => CursorShape::NotAllowed,
        egui::CursorIcon::Wait | egui::CursorIcon::Progress => CursorShape::Wait,
        egui::CursorIcon::ResizeHorizontal
        | egui::CursorIcon::ResizeEast
        | egui::CursorIcon::ResizeWest
        | egui::CursorIcon::ResizeColumn => CursorShape::ResizeHorizontal,
        egui::CursorIcon::ResizeVertical
        | egui::CursorIcon::ResizeNorth
        | egui::CursorIcon::ResizeSouth
        | egui::CursorIcon::ResizeRow => CursorShape::ResizeVertical,
        egui::CursorIcon::ResizeNwSe
        | egui::CursorIcon::ResizeNorthWest
        | egui::CursorIcon::ResizeSouthEast => CursorShape::ResizeNwSe,
        egui::CursorIcon::ResizeNeSw
        | egui::CursorIcon::ResizeNorthEast
        | egui::CursorIcon::ResizeSouthWest => CursorShape::ResizeNeSw,
        _ => CursorShape::Arrow,
    }
}

/// The egui key for a GPUI key name, if egui has one.
pub fn key_from_gpui(name: &str) -> Option<Key> {
    let lower = name.to_ascii_lowercase();
    Some(match lower.as_str() {
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "escape" | "esc" => Key::Escape,
        "insert" => Key::Insert,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "page_up" => Key::PageUp,
        "pagedown" | "page_down" => Key::PageDown,
        "left" | "arrowleft" => Key::ArrowLeft,
        "right" | "arrowright" => Key::ArrowRight,
        "up" | "arrowup" => Key::ArrowUp,
        "down" | "arrowdown" => Key::ArrowDown,
        "copy" => Key::Copy,
        "cut" => Key::Cut,
        "paste" => Key::Paste,
        "menu" | "contextmenu" => Key::Menu,
        "capslock" | "caps_lock" => Key::CapsLock,
        "numlock" | "num_lock" => Key::NumLock,
        "scrolllock" | "scroll_lock" => Key::ScrollLock,
        "printscreen" | "print_screen" => Key::PrintScreen,
        "pause" => Key::Pause,
        "fn" => Key::Fn,
        "eject" => Key::Eject,
        "help" => Key::Help,
        "power" => Key::Power,
        "sleep" => Key::Sleep,
        "clear" => Key::Clear,
        "back" | "browserback" => Key::BrowserBack,
        "forward" | "browserforward" => Key::BrowserForward,
        "browserrefresh" => Key::BrowserRefresh,
        "browsersearch" => Key::BrowserSearch,
        "browserhome" => Key::BrowserHome,
        "browserfavorites" => Key::BrowserFavorites,
        "browserstop" => Key::BrowserStop,
        "mediaplaypause" => Key::MediaPlayPause,
        "mediatracknext" => Key::MediaTrackNext,
        "mediatrackprevious" => Key::MediaTrackPrevious,
        "mediastop" => Key::MediaStop,
        "audiovolumemute" => Key::AudioVolumeMute,
        "audiovolumedown" => Key::AudioVolumeDown,
        "audiovolumeup" => Key::AudioVolumeUp,
        "launchmail" => Key::LaunchMail,
        "launchapp1" => Key::LaunchApp1,
        "launchapp2" => Key::LaunchApp2,
        _ => {
            if let Some(number) = lower.strip_prefix('f') {
                let number: u8 = number.parse().ok()?;
                return (1..=35)
                    .contains(&number)
                    .then(|| Key::from_name(&format!("F{number}")))
                    .flatten();
            }
            if name.chars().count() != 1 {
                return None;
            }
            Key::from_name(name)?
        }
    })
}
