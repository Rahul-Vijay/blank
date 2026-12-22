use std::{ops::Range, time::Duration};

use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, CursorStyle, ElementId, ElementInputHandler,
    Entity, EntityInputHandler, EventEmitter, FocusHandle, Focusable, GlobalElementId, KeyBinding,
    LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point,
    ShapedLine, SharedString, Style, Subscription, Task, TextRun, UTF16Selection, Window, actions,
    div, fill, point, prelude::*, px, relative, size,
};

use unicode_segmentation::UnicodeSegmentation;

use crate::field::{FieldSize, field_frame};

actions!(
    number_field,
    [
        Backspace,
        Delete,
        Left,
        Right,
        Up,
        Down,
        PageUp,
        PageDown,
        SelectLeft,
        SelectRight,
        SelectAll,
        Home,
        End,
        Enter,
        Escape,
        ShowCharacterPalette,
        Paste,
        Cut,
        Copy,
    ]
);

/// Events emitted by a [`NumberField`].
#[derive(Clone, PartialEq, Eq)]
pub enum NumberFieldEvent {
    /// The value changed because of what the person typed, pasted or deleted.
    Changed,
    /// Enter was pressed. Carries the value in plain text, or `None` when the field is empty.
    Submitted(Option<String>),
    /// Esc was pressed. The field put back the value it had when it got the keyboard.
    Cancelled,
}

/// How long the caret stays on, and then off, while the field has the keyboard.
const CARET_BLINK: Duration = Duration::from_millis(500);

/// The most digits a field takes.
const MAX_DIGITS: usize = 18;

/// A field for a number, and the same field showing money. A GPUI entity: create it with
/// `cx.new(|cx| NumberField::new(window, cx).with_value(Some("1200.5")))`.
pub struct NumberField {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    decimals: Option<usize>,
    allow_negative: bool,
    money: Option<SharedString>,
    suffix: Option<SharedString>,
    size: FieldSize,
    disabled: bool,
    /// The value the field had when it got the keyboard, for Esc to put back.
    baseline: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
    is_selecting: bool,
    scroll_offset: Pixels,
    caret_on: bool,
    blink: Option<Task<()>>,
    _focus: [Subscription; 2],
}

impl NumberField {
    /// Creates an empty field.
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus_handle = cx.focus_handle().tab_stop(true);
        let focus = [
            cx.on_focus(&focus_handle, window, |this, _window, cx| {
                this.baseline = this.content.clone();
                this.start_blink(cx)
            }),
            cx.on_blur(&focus_handle, window, |this, _window, cx| {
                this.stop_blink(cx)
            }),
        ];
        Self {
            focus_handle,
            content: "".into(),
            placeholder: "".into(),
            decimals: None,
            allow_negative: true,
            money: None,
            suffix: None,
            size: FieldSize::Regular,
            disabled: false,
            baseline: "".into(),
            selected_range: 0..0,
            selection_reversed: false,
            last_layout: None,
            last_bounds: None,
            is_selecting: false,
            scroll_offset: px(0.0),
            caret_on: true,
            blink: None,
            _focus: focus,
        }
    }

    /// Builder: the value in plain text, such as `1200.5` or `-40`.
    pub fn with_value(mut self, value: Option<&str>) -> Self {
        let clean = value.and_then(parse_caller_number).unwrap_or_default();
        self.content = clean.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.baseline = self.content.clone();
        self
    }

    /// Builder: the quiet words shown while the field is empty.
    pub fn with_placeholder(mut self, placeholder: impl Into<SharedString>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    /// Builder: how many decimal places are taken. Defaults to 6 for a number and 2 for money.
    pub fn with_decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }

    /// Builder: whether a minus is taken. It is by default.
    pub fn allow_negative(mut self, allow: bool) -> Self {
        self.allow_negative = allow;
        self
    }

    /// Builder: shows money with this currency sign in front, such as `£` or `$`.
    pub fn money(mut self, sign: impl Into<SharedString>) -> Self {
        self.money = Some(sign.into());
        self
    }

    /// Builder: a quiet suffix shown after the number, such as `%`.
    pub fn with_suffix(mut self, suffix: impl Into<SharedString>) -> Self {
        self.suffix = Some(suffix.into());
        self
    }

    /// Builder: how tall the field is.
    pub fn with_size(mut self, size: FieldSize) -> Self {
        self.size = size;
        self
    }

    /// Builder: disables the field: words in `off`, no pointer and not a tab stop.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self.focus_handle = self.focus_handle.clone().tab_stop(!disabled);
        self
    }

    /// The value as plain text a database takes, or `None` when the field is empty.
    pub fn value(&self) -> Option<String> {
        read_number(self.content.as_str())
    }

    /// The text in the field while it is being edited, without grouping.
    pub fn text(&self) -> &str {
        self.content.as_str()
    }

    /// Whether the field has no text.
    pub fn is_empty(&self) -> bool {
        self.content.is_empty()
    }

    /// Replaces the value and puts the caret at the end.
    pub fn set_value(&mut self, value: Option<&str>, cx: &mut Context<Self>) {
        self.keep_caret_on(cx);
        let clean = value.and_then(parse_caller_number).unwrap_or_default();
        let changed = self.content.as_str() != clean;
        self.content = clean.into();
        let end = self.content.len();
        self.selected_range = end..end;
        self.selection_reversed = false;
        self.baseline = self.content.clone();
        if changed {
            cx.emit(NumberFieldEvent::Changed);
        }
        cx.notify();
    }

    /// Selects all the text.
    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.selected_range = 0..self.content.len();
        self.selection_reversed = false;
        cx.notify();
    }

    /// Types text where the caret is, keeping only what the field takes.
    pub fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.replace_text_in_range(None, text, window, cx);
    }

    /// Types what the clipboard holds where the caret is, keeping only what the field takes.
    pub fn paste_clipboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = text.replace("\r\n", "\n");
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    /// The decimal places this field takes.
    fn places(&self) -> usize {
        self.decimals
            .unwrap_or(if self.money.is_some() { 2 } else { 6 })
    }

    /// Shows the caret and starts its blinking from the beginning.
    fn start_blink(&mut self, cx: &mut Context<Self>) {
        self.caret_on = true;
        self.blink = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CARET_BLINK).await;
                let still_here = this.update(cx, |this, cx| {
                    this.caret_on = !this.caret_on;
                    cx.notify();
                });
                if still_here.is_err() {
                    break;
                }
            }
        }));
        cx.notify();
    }

    /// Stops the blinking and leaves the caret on, for when the keyboard comes back.
    fn stop_blink(&mut self, cx: &mut Context<Self>) {
        self.blink = None;
        self.caret_on = true;
        cx.notify();
    }

    /// Keeps the caret on while it is moved or typed at: the blinking starts over.
    fn keep_caret_on(&mut self, cx: &mut Context<Self>) {
        if self.blink.is_some() {
            self.start_blink(cx);
        }
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.previous_boundary(self.cursor_offset()), window, cx);
        } else {
            self.move_to(self.selected_range.start, window, cx)
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(self.next_boundary(self.selected_range.end), window, cx);
        } else {
            self.move_to(self.selected_range.end, window, cx)
        }
    }

    fn up(&mut self, _: &Up, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn down(&mut self, _: &Down, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn page_up(&mut self, _: &PageUp, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn page_down(&mut self, _: &PageDown, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.previous_boundary(self.cursor_offset()), window, cx);
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(self.next_boundary(self.cursor_offset()), window, cx);
    }

    fn on_select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.select_all(cx);
        window.notify_text_selection_changed(&self.focus_handle);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.is_empty() {
            cx.propagate();
            return;
        }
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        if self.content.is_empty() {
            cx.propagate();
            return;
        }
        self.move_to(self.content.len(), window, cx);
    }

    fn enter(&mut self, _: &Enter, _window: &mut Window, cx: &mut Context<Self>) {
        cx.emit(NumberFieldEvent::Submitted(self.value()));
    }

    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        self.keep_caret_on(cx);
        let changed = self.content != self.baseline;
        if changed {
            self.content = self.baseline.clone();
            let end = self.content.len();
            self.selected_range = end..end;
            self.selection_reversed = false;
            window.notify_text_input_changed(&self.focus_handle);
        }
        cx.emit(NumberFieldEvent::Cancelled);
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let prev = self.previous_boundary(self.cursor_offset());
            if self.cursor_offset() == prev {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let next = self.next_boundary(self.cursor_offset());
            if self.cursor_offset() == next {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx)
        }
        self.replace_text_in_range(None, "", window, cx)
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.disabled {
            return;
        }
        let had_focus = self.focus_handle.is_focused(window);
        window.focus(&self.focus_handle, cx);
        window.request_virtual_keyboard();

        if !had_focus {
            self.is_selecting = false;
            self.move_to(self.content.len(), window, cx);
            return;
        }
        self.is_selecting = true;
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx)
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting && self.layout_is_current() {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn show_character_palette(
        &mut self,
        _: &ShowCharacterPalette,
        window: &mut Window,
        _: &mut Context<Self>,
    ) {
        window.show_character_palette();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        self.paste_clipboard(window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
            self.replace_text_in_range(None, "", window, cx)
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.keep_caret_on(cx);
        let offset = self.clamp_offset(offset);
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    /// Keeps an offset inside the text and on a character boundary.
    fn clamp_offset(&self, offset: usize) -> usize {
        let mut offset = offset.min(self.content.len());
        while offset > 0 && !self.content.is_char_boundary(offset) {
            offset -= 1;
        }
        offset
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    /// Whether the last shaped line still matches the text on screen, with its bounds.
    fn layout_is_current(&self) -> bool {
        self.last_bounds.is_some()
            && self
                .last_layout
                .as_ref()
                .is_some_and(|line| line.text == self.display_text())
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        if self.content.is_empty() {
            return 0;
        }

        let (Some(bounds), Some(line)) = (self.last_bounds.as_ref(), self.last_layout.as_ref())
        else {
            return 0;
        };
        if line.text != self.display_text() {
            return 0;
        }
        let index = line.closest_index_for_x(position.x - bounds.left() + self.scroll_offset);
        self.clamp_offset(index)
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.keep_caret_on(cx);
        let offset = self.clamp_offset(offset);
        if self.selection_reversed {
            self.selected_range.start = offset
        } else {
            self.selected_range.end = offset
        };
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify()
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .rev()
            .find_map(|(idx, _)| (idx < offset).then_some(idx))
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        self.content
            .grapheme_indices(true)
            .find_map(|(idx, _)| (idx > offset).then_some(idx))
            .unwrap_or(self.content.len())
    }

    fn display_text(&self) -> SharedString {
        if self.content.is_empty() {
            self.placeholder.clone()
        } else {
            self.content.clone()
        }
    }
}

impl EntityInputHandler for NumberField {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.keep_caret_on(cx);
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        None
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|range_utf16| self.range_from_utf16(range_utf16))
            .unwrap_or(self.selected_range.clone());
        let Some((new_content, caret)) = insert_number(
            self.content.as_str(),
            range,
            new_text,
            self.places(),
            self.allow_negative,
        ) else {
            return;
        };
        self.keep_caret_on(cx);
        self.content = new_content.into();
        self.selected_range = caret..caret;
        self.selection_reversed = false;
        cx.emit(NumberFieldEvent::Changed);
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        _new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_text_in_range(range_utf16, new_text, window, cx);
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.display_text() {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        Some(Bounds::from_corners(
            point(
                bounds.left() + last_layout.x_for_index(range.start) - self.scroll_offset,
                bounds.top(),
            ),
            point(
                bounds.left() + last_layout.x_for_index(range.end) - self.scroll_offset,
                bounds.bottom(),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(range_utf16, bounds, window, cx)
            .into_iter()
            .collect()
    }

    fn character_index_for_point(
        &mut self,
        point: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text != self.display_text() {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x + self.scroll_offset);
        Some(self.offset_to_utf16(utf8_index))
    }
}

impl NumberField {
    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;

        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }

        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;

        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf8_count += ch.len_utf8();
            utf16_offset += ch.len_utf16();
        }

        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }
}

struct NumberElement {
    input: Entity<NumberField>,
}

struct PrepaintState {
    line: Option<ShapedLine>,
    line_origin: Point<Pixels>,
    cursor: Option<PaintQuad>,
    selection: Option<PaintQuad>,
}

impl Element for NumberElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let (content, selected_range, cursor, display_text, placeholder) = {
            let input = self.input.read(cx);
            (
                input.content.clone(),
                input.selected_range.clone(),
                input.cursor_offset(),
                input.display_text(),
                input.placeholder.clone(),
            )
        };
        let style = window.text_style();
        let colors = cx.theme().colors;

        let (display_text, text_color) = if content.is_empty() {
            (placeholder, colors.hint)
        } else {
            (display_text, colors.ink)
        };

        let run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: text_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = vec![run];
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line = window
            .text_system()
            .shape_line(display_text, font_size, &runs, None);

        let cursor_pos = line.x_for_index(cursor);
        let max_cursor_x = (bounds.size.width - px(1.0)).max(px(0.0));
        let max_offset = (line.width() + px(1.0) - bounds.size.width).max(px(0.0));
        let scroll_offset = self.input.update(cx, |input, _cx| {
            if cursor_pos < input.scroll_offset {
                input.scroll_offset = cursor_pos;
            } else if cursor_pos > input.scroll_offset + max_cursor_x {
                input.scroll_offset = cursor_pos - max_cursor_x;
            }
            input.scroll_offset = input.scroll_offset.max(px(0.0)).min(max_offset);
            input.scroll_offset
        });
        let line_origin = point(bounds.left() - scroll_offset, bounds.top());
        let (selection, cursor) = if selected_range.is_empty() {
            (
                None,
                Some(fill(
                    Bounds::new(
                        point(
                            bounds.left() + cursor_pos - scroll_offset,
                            bounds.center().y - (window.line_height() - px(2.0)) / 2.0,
                        ),
                        size(px(1.), window.line_height() - px(2.0)),
                    ),
                    colors.ink,
                )),
            )
        } else {
            (
                Some(fill(
                    Bounds::from_corners(
                        point(
                            bounds.left() + line.x_for_index(selected_range.start) - scroll_offset,
                            bounds.top(),
                        ),
                        point(
                            bounds.left() + line.x_for_index(selected_range.end) - scroll_offset,
                            bounds.bottom(),
                        ),
                    ),
                    colors.pick,
                )),
                None,
            )
        };
        PrepaintState {
            line: Some(line),
            line_origin,
            cursor,
            selection,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let (focus_handle, caret_on) = {
            let input = self.input.read(cx);
            (input.focus_handle.clone(), input.caret_on)
        };
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );
        let selection = prepaint.selection.take();
        let cursor = if caret_on && focus_handle.is_focused(window) {
            prepaint.cursor.take()
        } else {
            None
        };
        let line = prepaint.line.take().unwrap();
        let line_origin = prepaint.line_origin;
        window.with_content_mask(Some(ContentMask { bounds }), |window| {
            if let Some(selection) = selection {
                window.paint_quad(selection);
            }
            line.paint(
                line_origin,
                window.line_height(),
                gpui::TextAlign::Left,
                None,
                window,
                cx,
            )
            .unwrap();
            if let Some(cursor) = cursor {
                window.paint_quad(cursor);
            }
        });

        self.input.update(cx, |input, _cx| {
            input.last_layout = Some(line);
            input.last_bounds = Some(bounds);
        });
    }
}

impl Render for NumberField {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = cx.theme().colors;
        let focused = self.focus_handle.is_focused(window) && !self.disabled;
        let height = self.size.height();
        let has_value = !self.content.is_empty();

        let mut frame = field_frame(cx, focused, self.disabled)
            .h(height)
            .gap(px(5.0))
            .track_focus(&self.focus_handle)
            .key_context("NumberField")
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::up))
            .on_action(cx.listener(Self::down))
            .on_action(cx.listener(Self::page_up))
            .on_action(cx.listener(Self::page_down))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::on_select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(Self::show_character_palette))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy));
        if !self.disabled {
            frame = frame
                .cursor(CursorStyle::IBeam)
                .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
                .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
                .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
                .on_mouse_move(cx.listener(Self::on_mouse_move));
        }

        if focused {
            if let Some(sign) = &self.money {
                frame = frame.child(
                    div()
                        .flex_none()
                        .text_color(colors.soft)
                        .child(sign.clone()),
                );
            }
            frame = frame.child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .child(NumberElement { input: cx.entity() }),
            );
            if let Some(suffix) = &self.suffix {
                frame = frame.child(
                    div()
                        .flex_none()
                        .text_color(colors.soft)
                        .child(suffix.clone()),
                );
            }
            return frame;
        }

        if !has_value {
            return frame.child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(if self.disabled {
                        colors.off
                    } else {
                        colors.hint
                    })
                    .child(self.placeholder.clone()),
            );
        }

        let raw = self.content.as_str();
        let places = self.places();
        let (sign_text, shown) = match &self.money {
            Some(sign) => {
                let formatted = format_money(raw, "", places);
                match formatted.strip_prefix('-') {
                    Some(rest) => (Some(format!("-{sign}")), rest.to_string()),
                    None => (Some(sign.to_string()), formatted),
                }
            }
            None => (None, format_grouped(raw)),
        };
        let text_color = if self.disabled {
            colors.off
        } else {
            colors.ink
        };
        let quiet_color = if self.disabled {
            colors.off
        } else {
            colors.soft
        };
        let mut row = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .justify_end()
            .gap(px(5.0));
        if let Some(sign) = sign_text {
            row = row.child(div().flex_none().text_color(quiet_color).child(sign));
        }
        row = row.child(
            div()
                .whitespace_nowrap()
                .text_color(text_color)
                .child(shown),
        );
        if let Some(suffix) = &self.suffix {
            row = row.child(
                div()
                    .flex_none()
                    .text_color(quiet_color)
                    .child(suffix.clone()),
            );
        }
        frame.child(row)
    }
}

impl Focusable for NumberField {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl EventEmitter<NumberFieldEvent> for NumberField {}

/// Takes only what a number field takes from text a person adds: digits, one decimal point
/// when decimal places are taken, and a minus only as the first character. With no decimal
/// places, what follows the first point is dropped.
fn clean_inserted(raw: &str, decimals: usize, allow_minus: bool, allow_point: bool) -> String {
    let mut out = String::new();
    let mut has_point = false;

    for ch in raw.chars() {
        match ch {
            '-' if allow_minus && out.is_empty() && !has_point => out.push('-'),
            '0'..='9' => out.push(ch),
            '.' if decimals == 0 => break,
            '.' if allow_point && !has_point => {
                out.push('.');
                has_point = true;
            }
            _ => {}
        }
    }
    out
}

/// Whether text has the shape of a number being edited: an optional leading minus, then
/// digits and at most one decimal point.
fn is_number_shape(text: &str) -> bool {
    let rest = text.strip_prefix('-').unwrap_or(text);
    let mut points = 0usize;
    for ch in rest.chars() {
        match ch {
            '0'..='9' => {}
            '.' => points += 1,
            _ => return false,
        }
    }
    points <= 1
}

/// Applies text a person typed or pasted over `range`, judging the limits only by the text
/// added and leaving the rest of the number as it was. Returns the new text and its caret
/// position, or `None` when the change is not taken.
fn insert_number(
    content: &str,
    range: Range<usize>,
    new_text: &str,
    decimals: usize,
    allow_negative: bool,
) -> Option<(String, usize)> {
    if decimals == 0 && new_text == "." {
        return None;
    }
    let prefix = &content[..range.start];
    let suffix = &content[range.end..];
    let existing_point = prefix.contains('.') || suffix.contains('.');
    if decimals > 0 {
        let points = new_text.chars().filter(|ch| *ch == '.').count();
        if points > 1 || (points == 1 && existing_point) {
            return None;
        }
    }
    let allow_minus = allow_negative && prefix.is_empty() && !suffix.starts_with('-');
    let allow_point = decimals > 0 && !existing_point;
    let inserted = clean_inserted(new_text, decimals, allow_minus, allow_point);
    if !new_text.is_empty() && inserted.is_empty() {
        return None;
    }
    let combined = format!("{prefix}{inserted}{suffix}");
    if combined == content || !is_number_shape(&combined) {
        return None;
    }
    if !inserted.is_empty() {
        let digits = combined
            .bytes()
            .filter(|byte| byte.is_ascii_digit())
            .count();
        let after_point = match combined.split_once('.') {
            Some((_, fraction)) => fraction
                .bytes()
                .filter(|byte| byte.is_ascii_digit())
                .count(),
            None => 0,
        };
        if digits > MAX_DIGITS || after_point > decimals {
            return None;
        }
    }
    Some((combined, range.start + inserted.len()))
}

/// Reads a value given by the caller: an optional minus, digits and an optional point with
/// digits, kept whole. Any other text counts as no value.
fn parse_caller_number(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut index = 0;
    if bytes.first() == Some(&b'-') {
        index += 1;
    }
    let whole_start = index;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
    }
    let whole = index > whole_start;
    let mut fraction = false;
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        let fraction_start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        fraction = index > fraction_start;
    }
    if index != bytes.len() || (!whole && !fraction) {
        return None;
    }
    Some(text.to_string())
}

/// The value a field reads as plain text a database takes, or `None` when it holds no
/// number.
pub(crate) fn read_number(text: &str) -> Option<String> {
    let (negative, rest) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text),
    };
    if rest.is_empty() || rest.matches('.').count() > 1 {
        return None;
    }
    if !rest.chars().all(|ch| ch.is_ascii_digit() || ch == '.') {
        return None;
    }
    if !rest.chars().any(|ch| ch.is_ascii_digit()) {
        return None;
    }

    let (whole_raw, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (rest, ""),
    };
    let whole = whole_raw.trim_start_matches('0');
    let whole = if whole.is_empty() { "0" } else { whole };
    let is_zero = whole == "0" && fraction.chars().all(|ch| ch == '0');

    let mut out = String::new();
    if negative && !is_zero {
        out.push('-');
    }
    out.push_str(whole);
    if !fraction.is_empty() {
        out.push('.');
        out.push_str(fraction);
    }
    Some(out)
}

/// Puts a comma between every three digits before the decimal point.
fn group_digits(digits: &str) -> String {
    let mut out = String::new();
    let count = digits.len();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (count - index).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// A number grouped for show, with its fraction as it was typed.
pub(crate) fn format_grouped(raw: &str) -> String {
    let Some(value) = read_number(raw) else {
        return String::new();
    };
    let (negative, rest) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value.as_str()),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (rest, None),
    };
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(&group_digits(whole));
    if let Some(fraction) = fraction {
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// Money grouped for show, with its currency sign in front and always its decimal places.
pub(crate) fn format_money(raw: &str, sign: &str, decimals: usize) -> String {
    let Some(value) = read_number(raw) else {
        return String::new();
    };
    let (negative, rest) = match value.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, value.as_str()),
    };
    let (whole, fraction) = match rest.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (rest, ""),
    };
    let mut digits: String = fraction.chars().take(decimals).collect();
    while digits.len() < decimals {
        digits.push('0');
    }
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    out.push_str(sign);
    out.push_str(&group_digits(whole));
    if decimals > 0 {
        out.push('.');
        out.push_str(&digits);
    }
    out
}

/// Registers the number field's key bindings (key context "NumberField"). Call once at
/// start-up.
pub(crate) fn bind_number_field_keys(cx: &mut App) {
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("NumberField")),
        KeyBinding::new("delete", Delete, Some("NumberField")),
        KeyBinding::new("left", Left, Some("NumberField")),
        KeyBinding::new("right", Right, Some("NumberField")),
        KeyBinding::new("up", Up, Some("NumberField")),
        KeyBinding::new("down", Down, Some("NumberField")),
        KeyBinding::new("pageup", PageUp, Some("NumberField")),
        KeyBinding::new("pagedown", PageDown, Some("NumberField")),
        KeyBinding::new("shift-left", SelectLeft, Some("NumberField")),
        KeyBinding::new("shift-right", SelectRight, Some("NumberField")),
        KeyBinding::new("cmd-a", SelectAll, Some("NumberField")),
        KeyBinding::new("cmd-v", Paste, Some("NumberField")),
        KeyBinding::new("cmd-c", Copy, Some("NumberField")),
        KeyBinding::new("cmd-x", Cut, Some("NumberField")),
        KeyBinding::new("home", Home, Some("NumberField")),
        KeyBinding::new("end", End, Some("NumberField")),
        KeyBinding::new("enter", Enter, Some("NumberField")),
        KeyBinding::new("escape", Escape, Some("NumberField")),
        KeyBinding::new("ctrl-cmd-space", ShowCharacterPalette, Some("NumberField")),
    ]);

    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, Some("NumberField")),
        KeyBinding::new("delete", Delete, Some("NumberField")),
        KeyBinding::new("left", Left, Some("NumberField")),
        KeyBinding::new("right", Right, Some("NumberField")),
        KeyBinding::new("up", Up, Some("NumberField")),
        KeyBinding::new("down", Down, Some("NumberField")),
        KeyBinding::new("pageup", PageUp, Some("NumberField")),
        KeyBinding::new("pagedown", PageDown, Some("NumberField")),
        KeyBinding::new("shift-left", SelectLeft, Some("NumberField")),
        KeyBinding::new("shift-right", SelectRight, Some("NumberField")),
        KeyBinding::new("ctrl-a", SelectAll, Some("NumberField")),
        KeyBinding::new("ctrl-v", Paste, Some("NumberField")),
        KeyBinding::new("ctrl-c", Copy, Some("NumberField")),
        KeyBinding::new("ctrl-x", Cut, Some("NumberField")),
        KeyBinding::new("home", Home, Some("NumberField")),
        KeyBinding::new("end", End, Some("NumberField")),
        KeyBinding::new("enter", Enter, Some("NumberField")),
        KeyBinding::new("escape", Escape, Some("NumberField")),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_a_number_from_typed_and_pasted_text() {
        assert_eq!(clean_inserted("£1,200.50", 2, true, true), "1200.50");
        assert_eq!(clean_inserted("1200.507x-", 2, true, true), "1200.507");
        assert_eq!(clean_inserted("-40", 0, true, true), "-40");
        assert_eq!(clean_inserted("12.5", 0, true, true), "12");
        assert_eq!(clean_inserted("1,234.50", 0, true, true), "1234");
        assert_eq!(clean_inserted("5-", 6, true, true), "5");
        assert_eq!(clean_inserted("-5-", 6, true, true), "-5");
        assert_eq!(clean_inserted("1.2.3", 6, true, true), "1.23");
        assert_eq!(clean_inserted(".5", 6, true, true), ".5");
        assert_eq!(clean_inserted("-40", 6, false, true), "40");

        let inserted = |content: &str, at: usize, text: &str, decimals: usize| {
            insert_number(content, at..at, text, decimals, true)
        };
        assert_eq!(
            inserted("", 0, "£1,200.50", 2),
            Some(("1200.50".to_string(), 7))
        );
        assert_eq!(inserted("", 0, "1200.507", 2), None);
        assert_eq!(inserted("", 0, "1234567890123456789012", 0), None);
        assert_eq!(inserted("1234", 2, ".", 0), None);
        assert_eq!(
            inserted("1234", 2, "1,234.50", 0),
            Some(("12123434".to_string(), 6))
        );
        assert_eq!(inserted("1234567890123456789012", 22, "5", 6), None);
        assert_eq!(
            insert_number("1234567890123456789012", 21..22, "", 6, true),
            Some(("123456789012345678901".to_string(), 21))
        );
        assert_eq!(inserted("1200.507", 8, "5", 2), None);
        assert_eq!(
            insert_number("1200.507", 7..8, "", 2, true),
            Some(("1200.50".to_string(), 7))
        );
        assert_eq!(inserted("123456789012345678", 18, "9", 0), None);
        assert_eq!(insert_number("12", 0..2, "a", 6, true), None);
        assert_eq!(insert_number("1.25", 2..4, ".", 2, true), None);
        assert_eq!(insert_number("12", 0..2, "-", 6, false), None);
        assert_eq!(inserted("1.", 2, "1.5", 2), None);
        assert_eq!(inserted("", 0, "1.2.3", 6), None);
        assert_eq!(
            insert_number("1.25", 1..4, "2.5", 2, true),
            Some(("12.5".to_string(), 4))
        );
    }

    #[test]
    fn keeps_a_caller_value_whole() {
        assert_eq!(
            parse_caller_number("1234567890123456789012"),
            Some("1234567890123456789012".to_string())
        );
        assert_eq!(
            parse_caller_number("1200.507"),
            Some("1200.507".to_string())
        );
        assert_eq!(parse_caller_number("-40"), Some("-40".to_string()));
        assert_eq!(parse_caller_number("1e-07"), None);
        assert_eq!(parse_caller_number("NaN"), None);
        assert_eq!(parse_caller_number(""), None);
    }

    #[test]
    fn reads_a_plain_value_or_none() {
        assert_eq!(read_number("007"), Some("7".to_string()));
        assert_eq!(read_number(".5"), Some("0.5".to_string()));
        assert_eq!(read_number("5."), Some("5".to_string()));
        assert_eq!(read_number("-.5"), Some("-0.5".to_string()));
        assert_eq!(read_number("1200.50"), Some("1200.50".to_string()));
        assert_eq!(read_number(""), None);
        assert_eq!(read_number("-"), None);
        assert_eq!(read_number("."), None);
        assert_eq!(read_number("-."), None);
    }

    #[test]
    fn groups_a_number_for_show() {
        assert_eq!(format_grouped("12400"), "12,400");
        assert_eq!(format_grouped("1200.5"), "1,200.5");
        assert_eq!(format_grouped("-40"), "-40");
        assert_eq!(format_grouped("1000000"), "1,000,000");
        assert_eq!(format_money("1200.5", "£", 2), "£1,200.50");
        assert_eq!(format_money("-1200.5", "£", 2), "-£1,200.50");
    }
}
