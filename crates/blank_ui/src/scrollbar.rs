//! A thin scrollbar for one scrolling area and one direction.

use blank_theme::ActiveTheme;
use gpui::{
    App, Bounds, IntoElement, Pixels, Point, RenderOnce, ScrollHandle, Window, canvas, fill, point,
    prelude::*, px, size,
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

    fn offset(self, offset: Point<Pixels>) -> Pixels {
        match self {
            Axis::Horizontal => offset.x,
            Axis::Vertical => offset.y,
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

fn is_scrollable(axis: Axis, scroll: &ScrollHandle) -> bool {
    axis.offset(scroll.max_offset()) > px(0.0)
}

fn thumb_for(axis: Axis, scroll: &ScrollHandle, track: Pixels) -> Option<Thumb> {
    thumb_geometry(
        track,
        axis.length(scroll.bounds().size),
        axis.offset(scroll.max_offset()),
        axis.offset(scroll.offset()),
    )
}

/// A thin scrollbar for one scrolling area and one direction. It takes no room and draws
/// nothing while everything fits.
#[derive(IntoElement)]
pub struct Scrollbar {
    axis: Axis,
    scroll: ScrollHandle,
}

impl Scrollbar {
    /// A bar under a sideways scrolling area, following `scroll`.
    pub fn horizontal(scroll: &ScrollHandle) -> Self {
        Self {
            axis: Axis::Horizontal,
            scroll: scroll.clone(),
        }
    }

    /// A bar beside an up-and-down scrolling area, following `scroll`.
    pub fn vertical(scroll: &ScrollHandle) -> Self {
        Self {
            axis: Axis::Vertical,
            scroll: scroll.clone(),
        }
    }
}

impl RenderOnce for Scrollbar {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let thumb_color = cx.theme().colors.mark;
        let Scrollbar { axis, scroll } = self;
        if !is_scrollable(axis, &scroll) {
            return canvas(|_, _, _| (), |_, _, _, _| {})
                .w(px(0.0))
                .h(px(0.0))
                .flex_none()
                .into_any_element();
        }
        let handle = scroll.clone();
        let bar = canvas(
            move |bounds, _window, _cx| thumb_for(axis, &handle, axis.length(bounds.size)),
            move |bounds, thumb, window, _cx| {
                let Some(thumb) = thumb else {
                    return;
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
                window.paint_quad(
                    fill(thumb_bounds, thumb_color).corner_radii(px(THUMB_THICKNESS / 2.0)),
                );
            },
        )
        .flex_none();
        match axis {
            Axis::Horizontal => bar.w_full().h(px(BAR_THICKNESS)).into_any_element(),
            Axis::Vertical => bar.w(px(BAR_THICKNESS)).h_full().into_any_element(),
        }
    }
}
