// SPDX-License-Identifier: MIT OR Apache-2.0

//! The background of the start menu: a near-black sky with streaks of light
//! racing through it at different depths, over a faint cyan horizon. It is made
//! of plain rectangles, so it needs no picture.

use crate::context::Ui;
use crate::draw::Color;
use crate::geom::Rect;
use crate::modern::theme::{mix, with_opacity};

/// The sky: top, horizon and bottom.
const SKY: [Color; 3] = [
    [0.010, 0.013, 0.028, 1.0],
    [0.018, 0.052, 0.090, 1.0],
    [0.008, 0.012, 0.024, 1.0],
];
/// Where the horizon is, as a share of the height, and its glow.
const HORIZON: f32 = 0.60;
const GLOW: Color = [0.10, 0.62, 0.85, 0.13];
const GLOW_HEIGHT: f32 = 0.24;
/// The colours of the streaks: cyan, a deeper blue and nearly white.
const LIGHT: [Color; 3] = [
    [0.16, 0.84, 1.00, 1.0],
    [0.24, 0.48, 1.00, 1.0],
    [0.80, 0.96, 1.00, 1.0],
];
const STARS: u32 = 70;
const STREAKS: u32 = 64;
/// Pieces the fading tail of a streak is drawn in.
const PIECES: u32 = 9;

/// A number in `0.0..1.0` that depends only on `seed`.
fn noise(seed: u32) -> f32 {
    let mut value = seed.wrapping_mul(0x9E37_79B9) ^ 0x2f6e_2b1d;
    value = (value ^ (value >> 15)).wrapping_mul(0x85EB_CA6B);
    value = (value ^ (value >> 13)).wrapping_mul(0xC2B2_AE35);
    ((value ^ (value >> 16)) & 0xFFFF) as f32 / 65_536.0
}

/// Draws the background over the whole screen, `time` ticks after it appeared;
/// `scale` is the pixels of a GUI unit. The light dims inside `quiet`, where a
/// screen has its text.
pub(crate) fn draw_warp(ui: &mut Ui, time: f32, scale: f32, quiet: Option<Rect>) {
    let screen = ui.viewport();
    let at = |share: f32| (screen.y + screen.height * share).round();
    let band = |from: f32, to: f32| Rect::new(screen.x, at(from), screen.width, at(to) - at(from));
    ui.draw()
        .vertical_gradient(band(0.0, HORIZON), SKY[0], SKY[1]);
    ui.draw()
        .vertical_gradient(band(HORIZON, 1.0), SKY[1], SKY[2]);
    let clear = with_opacity(GLOW, 0.0);
    ui.draw()
        .vertical_gradient(band(HORIZON - GLOW_HEIGHT, HORIZON), clear, GLOW);
    ui.draw()
        .vertical_gradient(band(HORIZON, HORIZON + GLOW_HEIGHT), GLOW, clear);
    stars(ui, screen, time, scale);
    for index in 0..STREAKS {
        streak(ui, screen, index, (time, scale, quiet));
    }
}

fn stars(ui: &mut Ui, screen: Rect, time: f32, scale: f32) {
    let side = (scale * 0.5).round().max(1.0);
    for index in 0..STARS {
        let twinkle = 0.6 + 0.4 * (time * 0.04 + index as f32 * 2.3).sin();
        let star = Rect::new(
            (screen.x + screen.width * noise(index * 2 + 9_000)).round(),
            (screen.y + screen.height * noise(index * 2 + 9_001)).round(),
            side,
            side,
        );
        ui.draw().rect(star, with_opacity(LIGHT[2], 0.30 * twinkle));
    }
}

/// How much of its light a streak keeps at a point: a tenth inside `area`, all
/// of it from a third of its height outside.
fn calm(area: Rect, (x, y): (f32, f32)) -> f32 {
    let away = |at: f32, low: f32, high: f32| (low - at).max(at - high).max(0.0);
    let distance = away(x, area.x, area.right()).hypot(away(y, area.y, area.bottom()));
    0.1 + 0.9 * (distance / (area.height * 0.33)).clamp(0.0, 1.0)
}

/// One streak: a bright head with a tail that fades out behind it. The near
/// ones are longer, thicker, brighter and faster.
fn streak(ui: &mut Ui, screen: Rect, index: u32, (time, scale, quiet): (f32, f32, Option<Rect>)) {
    let seed = index * 5;
    // Squared: most streaks are far away.
    let depth = noise(seed).powi(2);
    let length = (18.0 + 150.0 * depth) * scale;
    let speed = (1.6 + 13.0 * depth) * scale;
    let span = screen.width + 2.0 * length;
    let head = screen.x - length + (noise(seed + 1) * span + time * speed).rem_euclid(span);
    let y = (screen.y + screen.height * noise(seed + 2)).round();
    let thickness = (scale * (0.35 + 0.75 * depth)).round().max(1.0);
    let shade = noise(seed + 3);
    let color = if shade < 0.62 { LIGHT[0] } else { LIGHT[1] };
    let bright = 0.16 + 0.55 * depth;
    let piece = length / PIECES as f32;
    for part in 0..PIECES {
        let way = (part + 1) as f32 / PIECES as f32;
        let left = (head - length + part as f32 * piece).round();
        let right = (head - length + (part + 1) as f32 * piece).round();
        let ink = mix(color, LIGHT[2], way.powi(4));
        let calm = quiet.map_or(1.0, |area| calm(area, ((left + right) * 0.5, y)));
        ui.draw().rect(
            Rect::new(left, y, right - left, thickness),
            with_opacity(ink, bright * way * way * calm),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::DrawCommand;
    use crate::input::UiInput;
    use crate::menus::common::testing::{frame, VIEWPORT};

    fn rects(time: f32) -> Vec<Rect> {
        frame(UiInput::default(), |ui| {
            draw_warp(ui, time, 3.0, None);
            ui.draw()
                .commands()
                .iter()
                .filter_map(|command| match command {
                    DrawCommand::Rect { rect, .. } => Some(*rect),
                    _ => None,
                })
                .collect()
        })
    }

    #[test]
    fn the_light_dims_where_the_text_is() {
        let area = Rect::new(100.0, 100.0, 200.0, 90.0);
        assert_eq!(calm(area, (200.0, 150.0)), 0.1);
        assert_eq!(calm(area, (200.0, 400.0)), 1.0);
        let near = calm(area, (200.0, 200.0));
        assert!(near > 0.1 && near < 1.0, "{near}");
    }

    #[test]
    fn the_streaks_move_and_stay_on_their_height() {
        let (before, after) = (rects(100.0), rects(101.0));
        assert_eq!(before.len(), after.len());
        let first = STARS as usize;
        assert!(before[first..] != after[first..], "they race by");
        for (a, b) in before.iter().zip(&after) {
            assert_eq!(a.y, b.y);
            assert!(a.y >= VIEWPORT.y && a.y <= VIEWPORT.bottom());
        }
    }
}
