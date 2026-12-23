//! The only place that builds egui structs field by field.
//!
//! The three editor programs pin three commits of the same egui fork. Anything that
//! could have gained or lost a field between them lives in this file.

use blank_editor_wire::{Modifiers, MouseButton, Position};

/// Convert the wire's modifiers to egui's.
pub fn modifiers(from: &Modifiers) -> egui::Modifiers {
    let command_key = from.platform && !cfg!(target_os = "macos");
    egui::Modifiers {
        alt: from.alt,
        ctrl: from.control || command_key,
        shift: from.shift,
        mac_cmd: from.platform && cfg!(target_os = "macos"),
        command: if cfg!(target_os = "macos") {
            from.platform
        } else {
            from.control || from.platform
        },
    }
}

/// A position in points as an egui position.
pub fn position(at: Position) -> egui::Pos2 {
    egui::pos2(at.x, at.y)
}

/// A pointer button message as an egui event.
pub fn pointer_button(
    at: Position,
    button: MouseButton,
    pressed: bool,
    held: &Modifiers,
) -> egui::Event {
    egui::Event::PointerButton {
        pos: position(at),
        button: match button {
            MouseButton::Left => egui::PointerButton::Primary,
            MouseButton::Right => egui::PointerButton::Secondary,
            MouseButton::Middle => egui::PointerButton::Middle,
        },
        pressed,
        modifiers: modifiers(held),
    }
}

/// A key message as an egui event.
pub fn key(key: egui::Key, pressed: bool, repeat: bool, held: &Modifiers) -> egui::Event {
    egui::Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat,
        modifiers: modifiers(held),
    }
}

/// A scroll message as an egui wheel event. The wire's positive y points up, as egui's does.
pub fn mouse_wheel(delta_x: f32, delta_y: f32, held: &Modifiers) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(delta_x, delta_y),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: modifiers(held),
    }
}

/// Build the raw input for one pass.
pub fn raw_input(
    size: (f32, f32),
    scale: f32,
    time: f64,
    events: Vec<egui::Event>,
    focused: bool,
) -> egui::RawInput {
    let mut raw = egui::RawInput {
        screen_rect: Some(egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(size.0, size.1),
        )),
        time: Some(time),
        events,
        focused,
        ..Default::default()
    };
    raw.viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .native_pixels_per_point = Some(scale);
    raw
}
