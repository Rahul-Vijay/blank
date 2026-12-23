//! Turning messages from Blank into egui events.

use blank_editor_wire::ToEditor;
use egui::Event;

use crate::{egui_compat, keys};

/// The input state the host keeps between frames.
pub struct Input {
    modifiers: egui::Modifiers,
}

impl Input {
    /// Start with no modifiers held.
    pub fn new() -> Self {
        Self {
            modifiers: egui::Modifiers::default(),
        }
    }

    /// Add the events `message` stands for. Returns whether a person changed something.
    pub fn push(&mut self, message: &ToEditor, events: &mut Vec<Event>) -> bool {
        match message {
            ToEditor::PointerMoved { position } => {
                events.push(Event::PointerMoved(egui_compat::position(*position)));
                true
            }
            ToEditor::PointerLeft => {
                events.push(Event::PointerGone);
                true
            }
            ToEditor::MouseDown {
                position,
                button,
                modifiers,
            } => {
                self.sync(modifiers, events);
                events.push(Event::PointerMoved(egui_compat::position(*position)));
                events.push(egui_compat::pointer_button(
                    *position, *button, true, modifiers,
                ));
                true
            }
            ToEditor::MouseUp {
                position,
                button,
                modifiers,
            } => {
                self.sync(modifiers, events);
                events.push(Event::PointerMoved(egui_compat::position(*position)));
                events.push(egui_compat::pointer_button(
                    *position, *button, false, modifiers,
                ));
                true
            }
            ToEditor::Scroll {
                position,
                delta_x,
                delta_y,
                modifiers,
            } => {
                self.sync(modifiers, events);
                events.push(Event::PointerMoved(egui_compat::position(*position)));
                events.push(egui_compat::mouse_wheel(*delta_x, *delta_y, modifiers));
                true
            }
            ToEditor::Pinch { position, factor } => {
                events.push(Event::PointerMoved(egui_compat::position(*position)));
                events.push(Event::Zoom(*factor));
                true
            }
            ToEditor::KeyDown {
                key,
                modifiers,
                repeat,
            } => {
                self.sync(modifiers, events);
                if let Some(key) = keys::key_from_gpui(key) {
                    events.push(egui_compat::key(key, true, *repeat, modifiers));
                }
                true
            }
            ToEditor::KeyUp { key, modifiers } => {
                self.sync(modifiers, events);
                if let Some(key) = keys::key_from_gpui(key) {
                    events.push(egui_compat::key(key, false, false, modifiers));
                }
                true
            }
            ToEditor::TextInput { text } => {
                events.push(Event::Text(text.clone()));
                true
            }
            ToEditor::Copy => {
                events.push(Event::Copy);
                true
            }
            ToEditor::Cut => {
                events.push(Event::Cut);
                true
            }
            ToEditor::Paste { text } => {
                events.push(Event::Paste(text.clone()));
                true
            }
            ToEditor::Focus { focused } => {
                events.push(Event::WindowFocused(*focused));
                if !focused {
                    self.modifiers = egui::Modifiers::default();
                }
                false
            }
            _ => false,
        }
    }

    fn sync(&mut self, held: &blank_editor_wire::Modifiers, events: &mut Vec<Event>) {
        let modifiers = egui_compat::modifiers(held);
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            events.push(Event::ModifiersChanged(modifiers));
        }
    }
}
