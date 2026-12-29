// SPDX-License-Identifier: MIT OR Apache-2.0
//! Modern Crouch: the view sinks as far and as smoothly when sneaking as in
//! 1.21.11.
//!
//! The mod holds only its switch. The client reads it with the 1.7 animations
//! (`ModsRuntime::legacy_animations`) and only the camera moves: the hitbox,
//! the speed, the reach and every packet stay those of 1.8.

use crate::id::{ModCategory, ModId};
use crate::meta::ModMeta;
use crate::traits::BuiltinMod;

static META: ModMeta = ModMeta {
    id: ModId::new("modern_crouch"),
    name_key: "cindral.mods.modern_crouch.name",
    description_key: "cindral.mods.modern_crouch.desc",
    category: ModCategory::Gameplay,
    default_enabled: false,
};

/// The modern crouch mod.
pub(super) struct ModernCrouch;

impl BuiltinMod for ModernCrouch {
    fn meta(&self) -> &'static ModMeta {
        &META
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_a_visual_mod_that_starts_off_and_has_no_settings() {
        assert_eq!(ModernCrouch.meta().category, ModCategory::Gameplay);
        assert!(!ModernCrouch.meta().default_enabled);
        assert!(ModernCrouch.settings().is_empty());
        assert!(ModernCrouch.hud().is_none());
    }
}
