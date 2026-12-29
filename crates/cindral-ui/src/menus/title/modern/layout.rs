// SPDX-License-Identifier: MIT OR Apache-2.0

//! The layout of the modern title screen, in GUI units times the GUI scale.
//!
//! Everything sits in one column on the left third of the screen, over a
//! shade that darkens that side of the landscape: the logo, the "CINDRAL"
//! wordmark and a tagline, then Play, Options and Quit. The column is centred
//! vertically and keeps a fixed margin from the left edge, so the landscape
//! stays open on the right from the smallest window to a wide monitor.

use crate::geom::Rect;
use crate::menus::common::Gui;

/// Edge of the square logo box.
const LOGO_SIZE: f32 = 44.0;
/// Gap between the logo and the wordmark.
const LOGO_GAP: f32 = 6.0;
/// Height of the wordmark band.
pub(super) const WORDMARK_HEIGHT: f32 = 22.0;
/// Height of the tagline under the wordmark.
const TAGLINE_HEIGHT: f32 = 8.0;
/// Gap between the tagline and the card with the buttons.
const TAGLINE_GAP: f32 = 12.0;
/// Space between the edge of the card and the buttons.
const CARD_PAD: f32 = 9.0;
/// Size of one button of the card.
const BUTTON_WIDTH: f32 = 164.0;
/// Height of one button of the card.
const BUTTON_HEIGHT: f32 = 21.0;
/// Vertical gap between the buttons.
const BUTTON_GAP: f32 = 5.0;

/// Size of the button that switches the menu, and its distance from the corner.
const SWITCH_WIDTH: f32 = 78.0;
const SWITCH_HEIGHT: f32 = 16.0;
const SWITCH_MARGIN: f32 = 6.0;

/// The rectangles of the modern title screen, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModernTitleLayout {
    /// The square box the logo is fitted into.
    pub logo: Rect,
    /// The band the wordmark is centred in.
    pub wordmark: Rect,
    /// The band of the tagline under the wordmark.
    pub tagline: Rect,
    /// The glass card behind the buttons.
    pub card: Rect,
    /// The Play button (opens the server list).
    pub play: Rect,
    /// The Options button.
    pub options: Rect,
    /// The Quit button.
    pub quit: Rect,
    /// The small button in the top right corner that shows the default menu.
    pub switch: Rect,
}

/// Computes the modern layout for `viewport`.
///
/// Everything is centred as one block, so no part leaves the window at the
/// smallest GUI height (240).
#[must_use]
pub fn modern_title_layout(viewport: Rect) -> ModernTitleLayout {
    let gui = Gui::new(viewport);
    let card_height = 2.0 * CARD_PAD + 3.0 * BUTTON_HEIGHT + 2.0 * BUTTON_GAP;
    let block = LOGO_SIZE + LOGO_GAP + WORDMARK_HEIGHT + TAGLINE_HEIGHT + TAGLINE_GAP + card_height;
    let top = ((gui.height - block) * 0.5).floor();
    let centred = |width: f32| ((gui.width - width) * 0.5).floor();
    let wordmark_top = top + LOGO_SIZE + LOGO_GAP;
    let tagline_top = wordmark_top + WORDMARK_HEIGHT;
    let card_top = tagline_top + TAGLINE_HEIGHT + TAGLINE_GAP;
    let left = centred(BUTTON_WIDTH);
    let button = |row: f32| {
        let y = card_top + CARD_PAD + row * (BUTTON_HEIGHT + BUTTON_GAP);
        gui.rect(left, y, BUTTON_WIDTH, BUTTON_HEIGHT)
    };
    ModernTitleLayout {
        logo: gui.rect(centred(LOGO_SIZE), top, LOGO_SIZE, LOGO_SIZE),
        wordmark: gui.rect(left, wordmark_top, BUTTON_WIDTH, WORDMARK_HEIGHT),
        tagline: gui.rect(left, tagline_top, BUTTON_WIDTH, TAGLINE_HEIGHT),
        card: gui.rect(
            left - CARD_PAD,
            card_top,
            BUTTON_WIDTH + 2.0 * CARD_PAD,
            card_height,
        ),
        play: button(0.0),
        options: button(1.0),
        quit: button(2.0),
        switch: gui.rect(
            gui.width - SWITCH_WIDTH - SWITCH_MARGIN,
            SWITCH_MARGIN,
            SWITCH_WIDTH,
            SWITCH_HEIGHT,
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::menus::common::testing::VIEWPORT;

    #[test]
    fn everything_is_centred_horizontally() {
        let layout = modern_title_layout(VIEWPORT);
        let unit = Gui::new(VIEWPORT).scale;
        let middle = VIEWPORT.x + VIEWPORT.width * 0.5;
        for rect in [
            layout.logo,
            layout.wordmark,
            layout.tagline,
            layout.card,
            layout.play,
            layout.options,
            layout.quit,
        ] {
            let centre = rect.x + rect.width * 0.5;
            assert!((centre - middle).abs() <= unit, "{rect:?}");
        }
    }

    #[test]
    fn the_card_holds_the_buttons() {
        let layout = modern_title_layout(VIEWPORT);
        for rect in [layout.play, layout.options, layout.quit] {
            assert!(rect.x > layout.card.x && rect.right() < layout.card.right());
            assert!(rect.y > layout.card.y && rect.bottom() < layout.card.bottom());
        }
    }

    #[test]
    fn the_parts_stack_top_to_bottom_without_overlap() {
        let layout = modern_title_layout(VIEWPORT);
        let bottom = |rect: Rect| rect.y + rect.height;
        assert!(bottom(layout.logo) <= layout.wordmark.y);
        assert!(bottom(layout.wordmark) <= layout.tagline.y);
        assert!(bottom(layout.tagline) <= layout.card.y);
        assert!(bottom(layout.play) <= layout.options.y);
        assert!(bottom(layout.options) <= layout.quit.y);
        assert!(bottom(layout.card) <= VIEWPORT.y + VIEWPORT.height);
    }

    #[test]
    fn the_column_is_centred_vertically() {
        let layout = modern_title_layout(VIEWPORT);
        let above = layout.logo.y - VIEWPORT.y;
        let below = VIEWPORT.y + VIEWPORT.height - layout.card.bottom();
        let unit = Gui::new(VIEWPORT).scale;
        assert!((above - below).abs() <= 2.0 * unit, "{above} vs {below}");
    }

    #[test]
    fn the_smallest_window_keeps_everything_visible() {
        let viewport = Rect::new(0.0, 0.0, 320.0, 240.0);
        let layout = modern_title_layout(viewport);
        assert!(layout.logo.y >= 0.0);
        assert!(layout.card.bottom() <= 240.0);
        assert!(layout.card.right() <= 320.0);
    }
}
