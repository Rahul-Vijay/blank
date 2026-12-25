//! A thin scrollbar for one scrolling area and one direction.

use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, DispatchPhase, ElementId, HitboxBehavior, IntoElement, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, RenderOnce, ScrollHandle, Window,
    canvas, fill, point, prelude::*, px, size,
};

/// The bar's thickness across its direction.
const BAR_THICKNESS: f32 = 10.0;
/// The thumb's thickness across its direction.
const THUMB_THICKNESS: f32 = 6.0;
/// The shortest a thumb may be, so a long scroll keeps a grip.
const MIN_THUMB: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    Horizontal,
    Vertical,
}

impl Axis {
    fn length(self, size: gpui::Size<Pixels>) -> Pixels {
        match self {
            Axis::Horizontal => size.width,
            Axis::Vertical => size.height,
        }
    }

    fn along(self, point: Point<Pixels>) -> Pixels {
        match self {
            Axis::Horizontal => point.x,
            Axis::Vertical => point.y,
        }
    }

    fn offset(self, offset: Point<Pixels>) -> Pixels {
        match self {
            Axis::Horizontal => offset.x,
            Axis::Vertical => offset.y,
        }
    }

    fn with_offset(self, offset: Point<Pixels>, along: Pixels) -> Point<Pixels> {
        match self {
            Axis::Horizontal => point(along, offset.y),
            Axis::Vertical => point(offset.x, along),
        }
    }
}

/// The thumb's place and length along its track.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Thumb {
    start: Pixels,
    length: Pixels,
    track: Pixels,
}

/// The thumb for a track of `track` px, showing `viewport` px of `viewport + max` px,
/// scrolled by `offset` px (zero or negative). `None` when everything fits.
fn thumb_geometry(track: Pixels, viewport: Pixels, max: Pixels, offset: Pixels) -> Option<Thumb> {
    if track <= px(0.0) || viewport <= px(0.0) || max <= px(0.0) {
        return None;
    }
    let length = (track * (viewport / (viewport + max)))
        .max(px(MIN_THUMB))
        .min(track);
    let travel = track - length;
    let progress = (-offset / max).clamp(0.0, 1.0);
    Some(Thumb {
        start: travel * progress,
        length,
        track,
    })
}

/// Where the pointer drags the scroll offset to: the thumb keeps `grab` px between its
/// start and the pointer.
fn offset_after_drag(thumb: Thumb, local: Pixels, grab: Pixels, max: Pixels) -> Pixels {
    let travel = thumb.track - thumb.length;
    if travel <= px(0.0) || max <= px(0.0) {
        return px(0.0);
    }
    let start = (local - grab).clamp(px(0.0), travel);
    -(max * (start / travel))
}

/// The scroll offset after a click on the track: one screenful toward either end.
fn offset_after_page(current: Pixels, viewport: Pixels, max: Pixels, before: bool) -> Pixels {
    let scrolled = -current;
    let next = if before {
        (scrolled - viewport).max(px(0.0))
    } else {
        (scrolled + viewport).min(max)
    };
    -next
}

fn is_shown(axis: Axis, scroll: &ScrollHandle) -> bool {
    axis.offset(scroll.max_offset()) > px(0.0) && axis.length(scroll.bounds().size) > px(0.0)
}

fn thumb_for(axis: Axis, scroll: &ScrollHandle, track: Pixels) -> Option<Thumb> {
    thumb_geometry(
        track,
        axis.length(scroll.bounds().size),
        axis.offset(scroll.max_offset()),
        axis.offset(scroll.offset()),
    )
}

#[derive(Clone, Copy)]
struct Drag {
    grab: Pixels,
}

#[derive(Default)]
struct Memory {
    drag: Option<Drag>,
    hovered: bool,
}

/// A thin scrollbar for one scrolling area and one direction. It takes no room and draws
/// nothing while everything fits.
#[derive(IntoElement)]
pub struct Scrollbar {
    id: ElementId,
    axis: Axis,
    scroll: ScrollHandle,
}

impl Scrollbar {
    /// A bar under a sideways scrolling area, following `scroll`. `id` must be distinct
    /// from other scrollbars in the same view.
    pub fn horizontal(id: impl Into<ElementId>, scroll: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            axis: Axis::Horizontal,
            scroll: scroll.clone(),
        }
    }

    /// A bar beside an up-and-down scrolling area, following `scroll`. `id` must be
    /// distinct from other scrollbars in the same view.
    pub fn vertical(id: impl Into<ElementId>, scroll: &ScrollHandle) -> Self {
        Self {
            id: id.into(),
            axis: Axis::Vertical,
            scroll: scroll.clone(),
        }
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let colors = cx.theme().colors;
        let state = window.use_keyed_state(self.id, cx, |_, _| Memory::default());
        let Scrollbar { axis, scroll, .. } = self;
        if !is_shown(axis, &scroll) {
            let state = state.clone();
            let handle = scroll.clone();
            return canvas(
                move |_, window, _| {
                    if is_shown(axis, &handle) {
                        let state = state.clone();
                        window.on_next_frame(move |_, cx| {
                            state.update(cx, |_, cx| cx.notify());
                        });
                    }
                },
                |_, _, _, _| {},
            )
            .w(px(0.0))
            .h(px(0.0))
            .flex_none()
            .into_any_element();
        }
        let rest_color = colors.mark;
        let strong_color = colors.soft;
        let prepaint_handle = scroll.clone();
        let prepaint_state = state.clone();
        let paint_state = state.clone();
        let down_handle = scroll.clone();
        let down_state = state.clone();
        let move_handle = scroll.clone();
        let move_state = state.clone();
        let up_state = state;
        let bar = canvas(
            move |bounds, window, _cx| {
                let thumb = thumb_for(axis, &prepaint_handle, axis.length(bounds.size));
                if !is_shown(axis, &prepaint_handle) {
                    let state = prepaint_state.clone();
                    window.on_next_frame(move |_, cx| {
                        state.update(cx, |_, cx| cx.notify());
                    });
                }
                let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                (hitbox, thumb)
            },
            move |bounds, (hitbox, thumb), window, cx| {
                let Some(thumb) = thumb else {
                    return;
                };
                let dragging = paint_state.read(cx).drag.is_some();
                let color = if dragging || hitbox.is_hovered(window) {
                    strong_color
                } else {
                    rest_color
                };
                let inset = px((BAR_THICKNESS - THUMB_THICKNESS) / 2.0);
                let thumb_bounds = match axis {
                    Axis::Horizontal => Bounds::new(
                        point(bounds.left() + thumb.start, bounds.top() + inset),
                        size(thumb.length, px(THUMB_THICKNESS)),
                    ),
                    Axis::Vertical => Bounds::new(
                        point(bounds.left() + inset, bounds.top() + thumb.start),
                        size(px(THUMB_THICKNESS), thumb.length),
                    ),
                };
                window
                    .paint_quad(fill(thumb_bounds, color).corner_radii(px(THUMB_THICKNESS / 2.0)));

                let down_hitbox = hitbox.clone();
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble
                        || event.button != MouseButton::Left
                        || !down_hitbox.is_hovered(window)
                    {
                        return;
                    }
                    let Some(thumb) = thumb_for(axis, &down_handle, axis.length(bounds.size))
                    else {
                        return;
                    };
                    let local = axis.along(event.position) - axis.along(bounds.origin);
                    if local >= thumb.start && local <= thumb.start + thumb.length {
                        down_state.update(cx, |memory, _| {
                            memory.drag = Some(Drag {
                                grab: local - thumb.start,
                            });
                        });
                    } else {
                        let current = axis.offset(down_handle.offset());
                        let viewport = axis.length(down_handle.bounds().size);
                        let max = axis.offset(down_handle.max_offset());
                        let next = offset_after_page(current, viewport, max, local < thumb.start);
                        let offset = axis.with_offset(down_handle.offset(), next);
                        down_handle.set_offset(offset);
                    }
                    window.refresh();
                    cx.stop_propagation();
                });

                let move_hitbox = hitbox.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble {
                        return;
                    }
                    if let Some(drag) = move_state.read(cx).drag {
                        if let Some(thumb) = thumb_for(axis, &move_handle, axis.length(bounds.size))
                        {
                            let local = axis.along(event.position) - axis.along(bounds.origin);
                            let max = axis.offset(move_handle.max_offset());
                            let next = offset_after_drag(thumb, local, drag.grab, max);
                            let offset = axis.with_offset(move_handle.offset(), next);
                            move_handle.set_offset(offset);
                        }
                        window.refresh();
                        cx.stop_propagation();
                        return;
                    }
                    let hovered = move_hitbox.is_hovered(window);
                    let was_hovered = move_state.read(cx).hovered;
                    if hovered != was_hovered {
                        move_state.update(cx, |memory, _| memory.hovered = hovered);
                        window.refresh();
                    }
                });

                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase != DispatchPhase::Bubble || event.button != MouseButton::Left {
                        return;
                    }
                    let was_dragging = up_state
                        .update(cx, |memory, _| memory.drag.take())
                        .is_some();
                    if was_dragging {
                        window.refresh();
                        cx.stop_propagation();
                    }
                });
            },
        )
        .flex_none();
        match axis {
            Axis::Horizontal => bar.w_full().h(px(BAR_THICKNESS)).into_any_element(),
            Axis::Vertical => bar.w(px(BAR_THICKNESS)).h_full().into_any_element(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(offset: Pixels) -> (Pixels, Pixels) {
        let thumb = thumb_geometry(px(600.0), px(300.0), px(300.0), offset).unwrap();
        (thumb.start, thumb.length)
    }

    #[test]
    fn the_thumb_and_its_moves_follow_the_area() {
        // Half the whole is in view: a 300 px thumb on a 600 px track.
        assert!(thumb_geometry(px(600.0), px(300.0), px(0.0), px(0.0)).is_none());
        assert_eq!(at(px(0.0)), (px(0.0), px(300.0)));
        assert_eq!(at(px(-150.0)), (px(150.0), px(300.0)));
        assert_eq!(at(px(-300.0)).0, px(300.0));

        // A very long content keeps a 24 px grip.
        let tiny = thumb_geometry(px(500.0), px(100.0), px(9900.0), px(0.0)).unwrap();
        assert_eq!(tiny.length, px(MIN_THUMB));
        let tiny_end = thumb_geometry(px(500.0), px(100.0), px(9900.0), px(-9900.0)).unwrap();
        assert_eq!(tiny_end.start, px(500.0) - px(MIN_THUMB));

        // Dragging keeps the grabbed point under the pointer, and clamps at both ends.
        let thumb = thumb_geometry(px(600.0), px(300.0), px(300.0), px(0.0)).unwrap();
        let drag = |local: f32| offset_after_drag(thumb, px(local), px(50.0), px(300.0));
        assert_eq!(drag(200.0), px(-150.0));
        assert_eq!(drag(-100.0), px(0.0));
        assert_eq!(drag(1000.0), px(-300.0));

        // A click on the track moves one screenful either way.
        let page = |current: f32, before: bool| {
            offset_after_page(px(current), px(150.0), px(600.0), before)
        };
        assert_eq!(page(0.0, false), px(-150.0));
        assert_eq!(page(-300.0, false), px(-450.0));
        assert_eq!(page(-600.0, false), px(-600.0));
        assert_eq!(page(-600.0, true), px(-450.0));
        assert_eq!(page(-100.0, true), px(0.0));
    }
}
