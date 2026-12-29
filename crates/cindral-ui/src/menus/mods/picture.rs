// SPDX-License-Identifier: MIT OR Apache-2.0

//! The picture of a mod: a small window sunk into the glass, with the mod's own
//! widget over it (drawn by the code of the HUD, in the font of the game) or
//! the Minecraft item that stands for it. The window of a mod that is on glows.

use crate::context::Ui;
use crate::draw::Color;
use crate::geom::Rect;
use crate::mod_widget::{draw_mod_widgets, ModLine, ModWidgetView};
use crate::modern::theme::{self, mix, with_opacity};
use crate::modern::{draw_icon, Align};

use super::card::mod_icon;
use super::style::Paint;
use super::view::ModCardView;

/// The share of the window a widget or an item may take.
const ROOM: (f32, f32) = (0.88, 0.80);
/// The largest and the smallest unit of a widget, relative to the unit of the
/// menu. What does not fit at the smallest is left out: a readable part of a
/// widget says more than all of it in unreadable print.
const MAX_ZOOM: f32 = 1.5;
const MIN_ZOOM: f32 = 0.8;
/// What separates the fields of a one-line widget; a line too wide is broken there.
const FIELD_BREAK: &str = "  |  ";

/// The window: sunk into the glass, lit in the accent while the mod is on.
const WELL_ON: Color = [0.08, 0.52, 0.70, 0.40];
/// The sheet over the picture of a mod that is off.
const OFF_SHEET: Color = [0.030, 0.055, 0.085, 1.0];
/// How much of what stands in the window is hidden while the mod is off.
const FADED: f32 = 0.22;
/// The share of its place a sprite takes, about that of an item.
const SPRITE_ROOM: f32 = 0.88;
/// Draws the picture of `card` in `rect`; `on` is how lit it is, `0.0` to `1.0`.
pub(super) fn picture(ui: &mut Ui, paint: Paint<'_>, rect: Rect, card: &ModCardView, on: f32) {
    ui.draw()
        .notched_rect(rect, paint.scale * 0.8, mix(theme::WELL, WELL_ON, on));
    ui.push_clip(rect);
    if let Some(widget) = card.picture.widget.as_ref() {
        let shown = fitted(paint, widget, rect);
        draw_mod_widgets(ui.draw(), &[shown], paint.scale, paint.game);
    } else {
        // A whole number of pixels per texel keeps the item crisp.
        let room = (rect.height * ROOM.1).min(rect.width * ROOM.0);
        let side = if room >= 16.0 {
            (room / 16.0).floor() * 16.0
        } else {
            room
        };
        symbol(ui, paint, centred(rect, side, side), card, on);
    }
    ui.pop_clip();
    if on < 1.0 {
        let sheet = with_opacity(OFF_SHEET, FADED * (1.0 - on));
        ui.draw().notched_rect(rect, paint.scale * 0.8, sheet);
    }
}

/// Draws the sprite or the item of `card` over `rect`, or its pictogram without
/// either.
pub(super) fn symbol(ui: &mut Ui, paint: Paint<'_>, rect: Rect, card: &ModCardView, on: f32) {
    if let Some(sprite) = card.picture.sprite {
        // A sprite fills its rectangle; an item has a margin of its own.
        let side = rect.width.min(rect.height) * SPRITE_ROOM;
        let (width, height) = if sprite.aspect >= 1.0 {
            (side, side / sprite.aspect)
        } else {
            (side * sprite.aspect, side)
        };
        let place = centred(rect, width.round(), height.round());
        ui.draw().image(sprite.src, place, [1.0; 4]);
        return;
    }
    if let Some(key) = card.picture.item {
        ui.draw().item(key, rect, false);
        return;
    }
    let ink = mix(with_opacity(theme::TEXT, 0.75), theme::ACCENT_BRIGHT, on);
    let centre = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    draw_icon(
        ui,
        paint.brand,
        mod_icon(&card.id),
        centre,
        (rect.height * 0.8, ink),
    );
}

/// `widget` at the largest size that fits `rect`, centred. Its unit is a whole
/// number of pixels, so the font stays sharp; see [`MIN_ZOOM`] for one too big.
fn fitted(paint: Paint<'_>, widget: &ModWidgetView, rect: Rect) -> ModWidgetView {
    let mut widget = widget.clone();
    widget.scale = 1.0;
    let least = (MIN_ZOOM * paint.scale).round().max(1.0);
    let room = (rect.width * ROOM.0 / least, rect.height * ROOM.1 / least);
    if widget.size(paint.game).0 > room.0 {
        break_fields(&mut widget);
    }
    let bottom = room.1 - 2.0 * widget.style.padding;
    widget
        .cells
        .retain(|cell| cell.rect[1] + cell.rect[3] <= bottom);
    while widget.lines.len() > 1 && widget.size(paint.game).1 > room.1 {
        widget.lines.pop();
    }
    let (width, height) = widget.size(paint.game);
    let unit = (rect.width * ROOM.0 / width.max(1.0))
        .min(rect.height * ROOM.1 / height.max(1.0))
        .min(MAX_ZOOM * paint.scale)
        .floor()
        .max(least);
    let place = centred(rect, width * unit, height * unit);
    widget.scale = unit / paint.scale;
    widget.position = [place.x / paint.scale, place.y / paint.scale];
    widget
}

/// Puts every field of a line on a line of its own.
fn break_fields(widget: &mut ModWidgetView) {
    widget.lines = std::mem::take(&mut widget.lines)
        .into_iter()
        .flat_map(|line| {
            let fields: Vec<_> = line
                .text
                .split(FIELD_BREAK)
                .map(|field| ModLine {
                    text: field.to_owned(),
                    ..line.clone()
                })
                .collect();
            fields
        })
        .collect();
}

/// A box of `width` by `height` pixels in the middle of `rect`, on whole pixels.
fn centred(rect: Rect, width: f32, height: f32) -> Rect {
    Rect::new(
        (rect.x + (rect.width - width) * 0.5).round(),
        (rect.y + (rect.height - height) * 0.5).round(),
        width,
        height,
    )
}

/// Draws `text` over at most `lines` lines of `width` pixels from the centre of
/// the first one, breaking between words; the last line ends in dots when the
/// text goes on. Returns where the next line would be.
pub(super) fn wrapped(
    ui: &mut Ui,
    paint: Paint<'_>,
    text: &str,
    (x, mut y, width): (f32, f32, f32),
    (size, color, lines): (f32, Color, usize),
) -> f32 {
    let pixels = size * paint.scale;
    let mut rest = text.trim();
    for line in 0..lines {
        if rest.is_empty() {
            break;
        }
        let mut end = 0;
        for (at, _) in rest
            .match_indices(' ')
            .chain(std::iter::once((rest.len(), "")))
        {
            if crate::modern::measure_text(paint.brand, &rest[..at], pixels) > width {
                break;
            }
            end = at;
        }
        if line + 1 == lines || end == 0 {
            paint.fitted(ui, rest, (x, y, width), (size, color));
            y += pixels * 1.35;
            break;
        }
        paint.text(ui, &rest[..end], (x, y), (size, color, Align::Left));
        rest = rest[end..].trim_start();
        y += pixels * 1.35;
    }
    y
}
