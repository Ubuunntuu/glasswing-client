// SPDX-License-Identifier: MIT OR Apache-2.0

//! The look of the mods menu: colours, text sizes and the helpers every part
//! draws with. Where things go is in [`layout`](super::layout).

use crate::context::Ui;
use crate::draw::Color;
use crate::geom::Rect;
use crate::modern::{draw_text, measure_text, theme, Align};
use crate::text::FontAtlas;

/// A faint sheet over the game, so the glass stands out on bright worlds.
pub(super) const BACKDROP: Color = [0.0, 0.01, 0.02, 0.16];
/// The tint of the glass panel: the blurred game shows through.
pub(super) const PANEL: Color = [0.020, 0.045, 0.075, 0.50];
/// The line around the panel.
pub(super) const PANEL_RIM: Color = [0.78, 0.93, 1.0, 0.26];
/// Corner radius of the panel, in GUI units.
pub(super) const PANEL_RADIUS: f32 = 12.0;
/// The panels of the HUD editor: they stand on the sharp game, so they are
/// darker than the glass.
pub(super) const SOLID_PANEL: Color = [0.030, 0.052, 0.080, 0.94];
/// Lines around groups.
pub(super) const DIVIDER: Color = [0.80, 0.94, 1.0, 0.12];
/// Lines between the rows of a settings group.
pub(super) const ROW_DIVIDER: Color = [0.80, 0.94, 1.0, 0.09];
/// Settings groups and rows at rest.
pub(super) const SURFACE_1: Color = [0.75, 0.90, 1.0, 0.07];
/// The active segment of a segmented control.
pub(super) const SURFACE_3: Color = [0.75, 0.92, 1.0, 0.24];
/// The search field and the segmented controls: what is sunk into the panel.
pub(super) const FIELD: Color = theme::WELL;
pub(super) const FIELD_BORDER: Color = [0.80, 0.94, 1.0, 0.13];
/// A card: off, off under the pointer, and on.
pub(super) const CARD: Color = [0.75, 0.90, 1.0, 0.070];
pub(super) const CARD_HOVER: Color = [0.78, 0.93, 1.0, 0.150];
pub(super) const CARD_ON: Color = [0.13, 0.80, 0.98, 0.170];
pub(super) const CARD_ON_HOVER: Color = [0.20, 0.85, 1.0, 0.270];
/// The line around a card, off and on.
pub(super) const CARD_RIM: Color = [0.80, 0.94, 1.0, 0.10];
pub(super) const CARD_RIM_ON: Color = [0.35, 0.90, 1.0, 0.42];
/// The accent of a button under the pointer.
pub(super) const ACCENT_HOVER: Color = theme::ACCENT_BRIGHT;
/// Text on the accent.
pub(super) const ON_ACCENT: Color = theme::ON_ACCENT;
/// Width of the rim of the Mods button, in GUI units.
pub(super) const RIM_WIDTH: f32 = 0.5;
/// The rim of the Mods button at rest and under the pointer (the accent).
pub(super) const RIM: Color = [1.0, 1.0, 1.0, 0.14];
pub(super) const RIM_HOVER: Color = [0.13, 0.80, 0.98, 0.70];
/// How much larger than the shared switch the switches of this menu are: the
/// design's is 40 x 24 px, 20 x 12 units.
pub(super) const TOGGLE_SCALE: f32 = 1.5;
/// Size of a name in the HUD editor, in GUI units.
pub(super) const NAME_SIZE: f32 = 6.0;
/// Size of a mod name on a card and of a page title (15 and 20 px at the
/// reference size of the design).
pub(super) const MOD_NAME_SIZE: f32 = 8.5;
pub(super) const TITLE_SIZE: f32 = 10.0;
/// Edge of the gear icon of the Mods button, in GUI units.
pub(super) const ICON_SIZE: f32 = 7.0;
/// Gap between that icon and the label.
pub(super) const ICON_GAP: f32 = 5.0;
/// Space between the capitals of the label, as a share of their size.
pub(super) const LABEL_TRACKING: f32 = 0.25;
/// Size of a description (12.5 px).
pub(super) const DESC_SIZE: f32 = 7.0;
/// Size of a tag and a count (12 px).
pub(super) const LABEL_SIZE: f32 = 6.0;

/// What every part needs to draw: the two fonts and the pixels per GUI unit.
#[derive(Debug, Clone, Copy)]
pub(super) struct Paint<'a> {
    /// The atlas of the brand face.
    pub brand: &'a FontAtlas,
    /// The atlas of the game font, for the widgets shown on the cards.
    pub game: &'a FontAtlas,
    /// Physical pixels per GUI unit.
    pub scale: f32,
}

impl Paint<'_> {
    /// Draws a single line with an ellipsis when it exceeds its reserved width.
    pub(super) fn fitted(
        self,
        ui: &mut Ui,
        text: &str,
        (x, y, width): (f32, f32, f32),
        (size, color): (f32, Color),
    ) {
        let text = text.lines().next().unwrap_or_default();
        let pixels = size * self.scale;
        if measure_text(self.brand, text, pixels) <= width {
            self.text(ui, text, (x, y), (size, color, Align::Left));
            return;
        }

        let ellipsis = "...";
        let remaining = width - measure_text(self.brand, ellipsis, pixels);
        if remaining <= 0.0 {
            return;
        }
        let mut advance = 0.0;
        let mut end = 0;
        for (i, character) in text.char_indices() {
            let mut encoded = [0; 4];
            advance += measure_text(self.brand, character.encode_utf8(&mut encoded), pixels);
            if advance > remaining {
                break;
            }
            end = i + character.len_utf8();
        }
        let mut fitted = String::with_capacity(end + ellipsis.len());
        fitted.push_str(text[..end].trim_end());
        fitted.push_str(ellipsis);
        self.text(ui, &fitted, (x, y), (size, color, Align::Left));
    }

    /// Draws one line of text; `at` is the left (or aligned) edge and the
    /// vertical centre of the line, `size` is in GUI units.
    pub(super) fn text(
        self,
        ui: &mut Ui,
        text: &str,
        at: (f32, f32),
        (size, color, align): (f32, Color, Align),
    ) {
        draw_text(ui, self.brand, text, at, (size * self.scale, color, align));
    }
}

/// The hover level of a widget in `rect`: `1.0` under the pointer, else `0.0`.
/// The screen keeps no fade per widget, the menu is mostly static.
pub(super) fn hover_level(ui: &Ui, rect: Rect) -> f32 {
    f32::from(u8::from(ui.is_hovered(rect)))
}

/// Draws `rect` with `fill`, its corners cut by one `unit`, then a one-pixel
/// `border` along its edge.
///
/// The border is a stroke, not a rectangle laid under the fill: both are
/// translucent, so a border laid under the fill would add to it.
pub(super) fn bordered(ui: &mut Ui, rect: Rect, unit: f32, (fill, border): (Color, Color)) {
    ui.draw().notched_rect(rect, unit, fill);
    outline(ui, rect, unit, border);
}

/// Draws a one-pixel `border` along the edge of a `rect` with cut corners.
pub(super) fn outline(ui: &mut Ui, rect: Rect, unit: f32, border: Color) {
    ui.draw().notched_ring(rect, unit, 1.0, border);
}

/// Draws the glass panel: its tint over the blurred game, and the light
/// along its edge. The blur itself is drawn by the
/// renderer in the pane of `ModsScreen::glass`.
pub(super) fn glass_panel(ui: &mut Ui, rect: Rect, scale: f32) {
    let radius = PANEL_RADIUS * scale;
    ui.draw().rounded_rect(rect, radius, PANEL);
    let line = (0.5 * scale).round().max(1.0);
    ui.draw().rounded_ring(rect, radius, line, PANEL_RIM);
    let shine = Rect::new(rect.x + radius, rect.y, rect.width - 2.0 * radius, line);
    ui.draw().rect(shine, [1.0, 1.0, 1.0, 0.35]);
}
