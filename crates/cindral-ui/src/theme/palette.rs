// SPDX-License-Identifier: MIT OR Apache-2.0

//! The colours of the built-in themes, sampled from the owner's mock-ups
//! (`/tmp/tes/menu-1.png` for Ember, `menu-2.png` for Amethyst).

use super::{rgb, FlatSkin};
use crate::draw::Color;

/// Ember, now the Glasswing look (the id stays, so saved options keep working):
/// clear glass controls with a light edge and the cyan accent.
pub(super) const EMBER: FlatSkin = FlatSkin {
    fill: [0.66, 0.84, 1.00, 0.10],
    hover: [0.70, 0.90, 1.00, 0.24],
    disabled: [0.66, 0.84, 1.00, 0.04],
    track: [0.66, 0.84, 1.00, 0.08],
    border: Some([0.80, 0.94, 1.00, 0.18]),
    bevel: None,
    accent: rgb(0x21CCFA),
    slider_fill: Some([0.13, 0.80, 0.98, 0.26]),
    text: rgb(0xE8F4FC),
    text_hover: rgb(0xFFFFFF),
    text_disabled: rgb(0x748696),
    text_shadow: false,
    handle_texels: 6.0,
};

/// Amethyst: purple controls with a dark border and a darker bottom bevel.
pub(super) const AMETHYST: FlatSkin = FlatSkin {
    fill: rgb(0x6E3176),
    hover: rgb(0x853E8E),
    disabled: rgb(0x221E1C),
    track: rgb(0x221E1C),
    border: Some(rgb(0x090604)),
    bevel: Some(rgb(0x4E2352)),
    accent: rgb(0x6E3176),
    slider_fill: None,
    text: rgb(0xF0EAED),
    text_hover: rgb(0xFFFFFF),
    text_disabled: rgb(0x7A7573),
    text_shadow: true,
    handle_texels: 6.0,
};

pub(super) const EMBER_SHADE: Color = [0.008, 0.014, 0.028, 0.45];
pub(super) const EMBER_LIST: Color = [0.0, 0.02, 0.04, 0.45];
pub(super) const AMETHYST_BACKDROP: Color = rgb(0x161413);
pub(super) const AMETHYST_LIST: Color = [0.0, 0.0, 0.0, 0.35];
