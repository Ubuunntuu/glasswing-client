// SPDX-License-Identifier: MIT OR Apache-2.0

//! The last packets the game sent, written to the log when the server moves or
//! kicks the player.
//!
//! A server that refuses a packet only says so ("Invalid packet"), often
//! through a proxy that keeps the connection, so the log had nothing to look
//! into. What the player typed never goes into the log.

use std::collections::VecDeque;
use std::fmt::Write;
use std::time::Instant;

use cindral_protocol::packets::play::ItemStack;

use crate::network::ClientCommand;

/// The lines kept, a few seconds of a fight.
const LINES: usize = 120;

/// One packet, or several equal ones in a row.
#[derive(Debug)]
struct Entry {
    line: String,
    times: u32,
    at: Instant,
}

/// The last packets sent, oldest first.
#[derive(Debug, Default)]
pub(super) struct Trail(VecDeque<Entry>);

impl Trail {
    /// Notes a packet that left.
    pub(super) fn note(&mut self, line: String) {
        let at = Instant::now();
        if let Some(last) = self.0.back_mut().filter(|last| last.line == line) {
            last.times += 1;
            last.at = at;
            return;
        }
        if self.0.len() == LINES {
            self.0.pop_front();
        }
        self.0.push_back(Entry { line, times: 1, at });
    }

    /// Writes the packets to the log and forgets them.
    pub(super) fn log(&mut self, why: &str) {
        if !self.0.is_empty() {
            let packets = self.text(Instant::now());
            tracing::info!(why, "the last packets sent (ms before): {packets}");
            self.0.clear();
        }
    }

    fn text(&self, now: Instant) -> String {
        let mut text = String::new();
        for entry in &self.0 {
            let ago = now.saturating_duration_since(entry.at).as_millis();
            let _ = write!(text, "[{ago}] {}", entry.line);
            if entry.times > 1 {
                let _ = write!(text, " x{}", entry.times);
            }
            text.push_str("; ");
        }
        text
    }
}

/// The item without its NBT, which can hold any text.
fn item(stack: &ItemStack) -> String {
    format!("{}:{}x{}", stack.item_id, stack.damage, stack.stack_size)
}

/// The command as the log shows it.
pub(super) fn line(command: &ClientCommand) -> String {
    match command {
        ClientCommand::Chat { .. } => "Chat".into(),
        ClientCommand::TabComplete { .. } => "TabComplete".into(),
        ClientCommand::UpdateSign { .. } => "UpdateSign".into(),
        ClientCommand::ResourcePackStatus { result, .. } => format!("ResourcePack {result:?}"),
        ClientCommand::PluginMessage { channel, data } => {
            format!("PluginMessage {channel} {} bytes", data.len())
        }
        ClientCommand::UseItem { item: used } => format!("UseItem {}", item(used)),
        ClientCommand::PlayerBlockPlacement {
            x,
            y,
            z,
            face,
            item: used,
            ..
        } => format!("Place {x} {y} {z} {face:?} {}", item(used)),
        ClientCommand::CreativeSlot { slot, item: stack }
        | ClientCommand::CreativeInventoryAction { slot, stack } => {
            format!("Creative {slot} {}", item(stack))
        }
        ClientCommand::ClickWindow {
            window_id,
            slot,
            button,
            action_number,
            mode,
            clicked_item,
        } => format!(
            "Click window {window_id} slot {slot} button {button} mode {mode} #{action_number} {}",
            item(clicked_item)
        ),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_trail_keeps_the_newest_packets_and_counts_equal_ones() {
        let mut trail = Trail::default();
        for slot in 0..200 {
            trail.note(line(&ClientCommand::HeldItemChange { slot }));
        }
        trail.note(line(&ClientCommand::Swing));
        trail.note(line(&ClientCommand::Swing));
        assert_eq!(trail.0.len(), LINES);
        let text = trail.text(Instant::now());
        assert!(!text.contains("slot: 80 "), "{text}");
        assert!(text.contains("slot: 199 "), "{text}");
        assert!(text.ends_with("Swing x2; "), "{text}");
    }

    #[test]
    fn what_the_player_typed_stays_out_of_the_log() {
        let secret = || "/login secret".to_string();
        let nbt = ItemStack {
            item_id: 1,
            stack_size: 2,
            damage: 0,
            nbt: Some(b"secret".to_vec()),
        };
        for command in [
            ClientCommand::Chat { message: secret() },
            ClientCommand::TabComplete { message: secret() },
            ClientCommand::UseItem { item: nbt },
        ] {
            let line = line(&command);
            assert!(!line.contains("secret") && !line.contains("115"), "{line}");
        }
    }
}
