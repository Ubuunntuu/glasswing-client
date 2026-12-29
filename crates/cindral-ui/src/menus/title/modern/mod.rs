// SPDX-License-Identifier: MIT OR Apache-2.0

//! The modern title screen (ADR-0056), the client's own design.
//!
//! Over streaks of light racing by (see `menus::warp`), all of it centred: the
//! logo, the wordmark in the brand face and a tagline, then a glass card with
//! **Play** in the accent (it opens the server list), **Options** and **Quit**.
//! The version and the non-affiliation credit sit in the bottom corners.
//!
//! When the game starts the screen opens in stages (see [`Stage`]): the dark
//! lifts, the logo grows into place, the letters of the wordmark come in one
//! by one, the three buttons rise in turn, then the tagline and the footer
//! fade in.
//! The opening only runs while the window has the focus, so it is not spent
//! unseen: it starts when the player first comes to the window, and waits
//! again if the focus is lost.

mod animation;
mod footer;
mod layout;
pub(crate) mod wordmark;

pub use layout::{modern_title_layout, ModernTitleLayout};
pub use wordmark::WORDMARK;

pub(crate) use animation::{lowered, scaled, Stage};
use animation::{
    BUTTON_RISE, CHROME, INTRO_TICKS, LOGO, LOGO_RISE, LOGO_START_SCALE, OPTIONS, PLAY, QUIT, VEIL,
    WORD,
};
use footer::draw_footer;

use cindral_core::lang::Lang;

use crate::context::Ui;
use crate::draw::Color;
use crate::geom::Rect;
use crate::menus::common::Gui;
use crate::menus::panorama::PanoramaView;
use crate::menus::warp::draw_warp;
use crate::modern::{draw_text, theme, Align, HoverFade, ModernButton};

use super::{TitleInfo, TitleOutcome};

/// The glass card behind the buttons, its edge and its corner radius in GUI
/// units.
const CARD: Color = [0.55, 0.82, 1.0, 0.075];
const CARD_EDGE: Color = [0.78, 0.93, 1.0, 0.20];
const CARD_RADIUS: f32 = 10.0;

/// The buttons of the screen, in [`ModernTitle::fades`] order.
const BUTTONS: [TitleOutcome; 4] = [
    TitleOutcome::Multiplayer,
    TitleOutcome::Options,
    TitleOutcome::Quit,
    TitleOutcome::SwitchStyle,
];

/// The modern title screen state: the clock of the background, the hover fades and the
/// opening animation.
#[derive(Debug, Clone, Default)]
pub struct ModernTitle {
    /// Ticks the landscape has drifted.
    ticks: u32,
    fades: [HoverFade; BUTTONS.len()],
    hovered: [bool; BUTTONS.len()],
    /// Ticks the opening has run, up to [`INTRO_TICKS`]; they only count
    /// while the window has the focus.
    intro_ticks: u8,
    /// True while the window lacks the focus (not so by default).
    unfocused: bool,
}

impl ModernTitle {
    /// Creates the screen at the start of its opening.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Tells the screen whether the window has the focus.
    /// The opening waits for it: nobody sees an animation that plays in a
    /// window the player is not on.
    pub fn set_focused(&mut self, focused: bool) {
        self.unfocused = !focused;
    }

    /// Ends the opening at once: everything is in place on the next frame.
    pub fn settle(&mut self) {
        self.intro_ticks = INTRO_TICKS;
        self.unfocused = false;
    }

    /// Advances the landscape, the hover fades and the opening by one game tick.
    pub fn tick(&mut self) {
        self.ticks = self.ticks.wrapping_add(1);
        if !self.unfocused {
            self.intro_ticks = (self.intro_ticks + 1).min(INTRO_TICKS);
        }
        for (fade, hovered) in self.fades.iter_mut().zip(self.hovered) {
            fade.tick(hovered);
        }
    }

    /// Ticks since the opening began, `partial_tick` of the way into the
    /// current one. It stands still while the window lacks the focus.
    fn intro_elapsed(&self, partial_tick: f32) -> f32 {
        let running = self.intro_ticks < INTRO_TICKS && !self.unfocused;
        let partial = if running {
            partial_tick.clamp(0.0, 1.0)
        } else {
            0.0
        };
        f32::from(self.intro_ticks) + partial
    }

    /// The hover level button `index` reaches at the end of this tick.
    #[cfg(test)]
    pub(super) fn fade_level(&self, index: usize) -> f32 {
        self.fades[index].level(1.0)
    }

    /// Draws one frame and returns the entry the player chose. This
    /// screen covers the window itself, so there is never a panorama to draw.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        lang: &Lang,
        info: &TitleInfo<'_>,
    ) -> (Option<TitleOutcome>, Option<PanoramaView>) {
        let viewport = ui.viewport();
        let gui = Gui::new(viewport);
        let layout = modern_title_layout(viewport);
        let brand = info.brand_font;
        let time = self.ticks as f32 + info.partial_tick;
        // Calm behind the lettering and the card.
        let quiet = Rect::new(
            layout.card.x,
            layout.logo.y,
            layout.card.width,
            layout.card.bottom() - layout.logo.y,
        );
        draw_warp(ui, time, gui.scale, Some(quiet));

        let elapsed = self.intro_elapsed(info.partial_tick);
        let logo = LOGO.at(elapsed);
        let (play_in, options_in, quit_in, chrome) = (
            PLAY.at(elapsed),
            OPTIONS.at(elapsed),
            QUIT.at(elapsed),
            CHROME.at(elapsed),
        );
        let art = ui.menu_art().brand;
        let logo_box = lowered(layout.logo, LOGO_RISE, gui.scale, logo);
        let logo_box = scaled(logo_box, LOGO_START_SCALE + (1.0 - LOGO_START_SCALE) * logo);
        wordmark::draw_logo(ui, art.logo, logo_box, logo);
        wordmark::draw_centred_wordmark(ui, brand, layout.wordmark, gui.scale, WORD.at(elapsed));
        draw_text(
            ui,
            brand,
            lang.tr("cindral.title.tagline"),
            (
                layout.tagline.x + layout.tagline.width * 0.5,
                layout.tagline.y + layout.tagline.height * 0.5,
            ),
            (
                theme::TEXT_SIZE_SMALL * gui.scale,
                theme::with_opacity(theme::TEXT_MUTED, chrome),
                Align::Center,
            ),
        );
        draw_footer(ui, brand, &gui, lang, info.version, chrome);

        // The card comes in with the first button.
        let card = lowered(layout.card, BUTTON_RISE, gui.scale, play_in);
        let radius = CARD_RADIUS * gui.scale;
        ui.draw()
            .rounded_rect(card, radius, theme::with_opacity(CARD, play_in));
        let edge = theme::with_opacity(CARD_EDGE, play_in);
        ui.draw().rounded_ring(card, radius, 1.0, edge);

        ui.push_id("modern_title");
        let levels = self.fades.map(|fade| fade.level(info.partial_tick));
        let play_rect = lowered(layout.play, BUTTON_RISE, gui.scale, play_in);
        let options_rect = lowered(layout.options, BUTTON_RISE, gui.scale, options_in);
        let quit_rect = lowered(layout.quit, BUTTON_RISE, gui.scale, quit_in);
        let play = ModernButton::new(ui.id("play"), play_rect, lang.tr("cindral.title.play"))
            .primary()
            .with_alpha(play_in);
        let options_id = ui.id("options");
        let options = ModernButton::new(options_id, options_rect, lang.tr("cindral.title.options"))
            .with_alpha(options_in);
        let quit =
            ModernButton::new(ui.id("quit"), quit_rect, lang.tr("menu.quit")).with_alpha(quit_in);
        let switch_id = ui.id("switch");
        let switch_label = lang.tr("cindral.title.switch.classic");
        let switch = ModernButton::new(switch_id, layout.switch, switch_label).with_alpha(chrome);
        let responses = [
            play.show(ui, brand, gui.scale, levels[0]),
            options.show(ui, brand, gui.scale, levels[1]),
            quit.show(ui, brand, gui.scale, levels[2]),
            switch.show(ui, brand, gui.scale, levels[3]),
        ];
        ui.pop_id();

        // The black sheet goes over everything and lifts first.
        let veil = 1.0 - VEIL.at(elapsed);
        if veil > 0.0 {
            ui.draw().rect(viewport, [0.0, 0.0, 0.0, veil]);
        }

        self.hovered = responses.map(|response| response.hovered);
        let outcome = BUTTONS
            .into_iter()
            .zip(responses)
            .find_map(|(outcome, response)| response.clicked.then_some(outcome));
        (outcome, None)
    }
}
