// SPDX-License-Identifier: MIT OR Apache-2.0

//! The bar along the top of the panel pages: the logo, one tab per category
//! with the number of mods in it, and the button that opens the HUD editor.

use cindral_core::lang::Lang;

use crate::context::Ui;
use crate::geom::Rect;
use crate::icons::Icon;
use crate::menus::title::modern::wordmark::draw_logo;
use crate::modern::theme::{self, mix, with_opacity};
use crate::modern::{draw_icon, fit_text, measure_text, Align};

use super::layout::{item_rect, ModsLayout};
use super::search::ALL_TAB;
use super::style::{
    hover_level, Paint, ACCENT_HOVER, DIVIDER, LABEL_SIZE, ON_ACCENT, SURFACE_1, SURFACE_3,
};
use super::view::ModsView;
use super::ModsScreen;

/// Size of the label of a tab and of the button.
const TAB_SIZE: f32 = 7.5;
/// Gap between a label and the count beside it.
const COUNT_GAP: f32 = 4.0;
/// Edge of the icon of the button.
const ICON: f32 = 8.0;
/// Height of the line of light under the open tab.
const MARK: f32 = 1.5;

/// What the player did on the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BarAction {
    /// The tab with this number (`ALL_TAB`, or the category plus one) was clicked.
    Select(usize),
    /// The button of the HUD editor was clicked.
    EditHud,
}

impl ModsScreen {
    /// Draws the bar with tab `active` open and reports a click.
    pub(super) fn topbar(
        &mut self,
        ui: &mut Ui,
        paint: Paint<'_>,
        (lang, view, layout): (&Lang, &ModsView, &ModsLayout),
        active: usize,
    ) -> Option<BarAction> {
        // A line parts the bar from the page; the glass runs through under both.
        let line = Rect::new(
            layout.bar.x + 1.0,
            layout.bar.bottom() - 1.0,
            layout.bar.width - 2.0,
            1.0,
        );
        ui.draw().rect(line, DIVIDER);
        let logo = ui.menu_art().brand.logo;
        draw_logo(ui, logo, layout.brand, 1.0);

        let all = lang.tr("cindral.mods.tab.all");
        let labels = std::iter::once(all).chain(view.categories.iter().map(String::as_str));
        let mut action = None;
        ui.push_id("tabs");
        for (tab, label) in labels.enumerate() {
            let rect = item_rect(layout.items, tab);
            let count = if tab == ALL_TAB {
                view.cards.len()
            } else {
                view.cards.iter().filter(|c| c.category + 1 == tab).count()
            };
            let id = ui.id(label);
            let response = ui.response(id, rect);
            if response.clicked {
                ui.note_button_press();
                action = Some(BarAction::Select(tab));
            }
            draw_tab(
                ui,
                paint,
                rect,
                (label, count),
                (tab == active, response.hovered),
            );
        }
        ui.pop_id();

        if !view.hud.entries.is_empty() && edit_button(ui, paint, layout.edit, lang) {
            action = Some(BarAction::EditHud);
        }
        action
    }
}

/// One tab: a pill of brighter glass while open, with a line of light under it.
fn draw_tab(
    ui: &mut Ui,
    paint: Paint<'_>,
    rect: Rect,
    (label, count): (&str, usize),
    (active, hovered): (bool, bool),
) {
    let scale = paint.scale;
    if active || hovered {
        let inset = 5.5 * scale;
        let body = Rect::new(
            rect.x + 1.5 * scale,
            rect.y + inset,
            rect.width - 3.0 * scale,
            rect.height - 2.0 * inset,
        );
        let fill = if active { SURFACE_3 } else { SURFACE_1 };
        ui.draw().notched_rect(body, scale, fill);
        if active {
            let width = body.width * 0.4;
            let mark = Rect::new(
                body.x + (body.width - width) * 0.5,
                rect.bottom() - MARK * scale,
                width,
                MARK * scale,
            );
            ui.draw()
                .rounded_rect(mark, MARK * scale * 0.5, theme::ACCENT);
        }
    }
    let ink = if active || hovered {
        theme::TEXT
    } else {
        theme::TEXT_MUTED
    };
    let count = count.to_string();
    let count_width = measure_text(paint.brand, &count, LABEL_SIZE * scale);
    let gap = COUNT_GAP * scale;
    let room = rect.width - count_width - gap - 6.0 * scale;
    let label = fit_text(paint.brand, label, TAB_SIZE * scale, room);
    let width = measure_text(paint.brand, &label, TAB_SIZE * scale);
    let left = rect.x + (rect.width - width - gap - count_width) * 0.5;
    let middle = rect.y + rect.height * 0.5;
    paint.text(ui, &label, (left, middle), (TAB_SIZE, ink, Align::Left));
    let count_at = (left + width + gap, middle);
    let faint = with_opacity(theme::TEXT_MUTED, 0.75);
    paint.text(ui, &count, count_at, (LABEL_SIZE, faint, Align::Left));
}

/// The button that opens the HUD editor, only its icon when it is narrow;
/// whether it was clicked.
fn edit_button(ui: &mut Ui, paint: Paint<'_>, rect: Rect, lang: &Lang) -> bool {
    let scale = paint.scale;
    let id = ui.id("edit_hud");
    let response = ui.response(id, rect);
    if response.clicked {
        ui.note_button_press();
    }
    let fill = mix(theme::ACCENT, ACCENT_HOVER, hover_level(ui, rect));
    ui.draw().notched_rect(rect, scale, fill);
    let icon = ICON * scale;
    let gap = 4.0 * scale;
    let label = fit_text(
        paint.brand,
        lang.tr("cindral.mods.editor.open"),
        TAB_SIZE * scale,
        (rect.width - icon - gap - 8.0 * scale).max(0.0),
    );
    let text_width = if rect.width > 2.0 * rect.height {
        gap + measure_text(paint.brand, &label, TAB_SIZE * scale)
    } else {
        0.0
    };
    let left = rect.x + (rect.width - icon - text_width) * 0.5;
    let middle = rect.y + rect.height * 0.5;
    let icon_at = (left + icon * 0.5, middle);
    draw_icon(ui, paint.brand, Icon::Target, icon_at, (icon, ON_ACCENT));
    if text_width > 0.0 {
        let text_at = (left + icon + gap, middle);
        paint.text(ui, &label, text_at, (TAB_SIZE, ON_ACCENT, Align::Left));
    }
    response.clicked
}
