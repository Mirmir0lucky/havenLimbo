//! Anti-bot helpers for the `haventriton:dialog` relay channel.
//!
//! The proxy sends `WATCH_FALL` (body: the required streak as text, e.g. `10`). From then on every
//! reported Y position is checked against the vanilla gravity curve. When enough consecutive ticks
//! match, `FALL_DONE` is sent back once. The limbo needs a survival world with the player spawning
//! high in the air (see `havenAntiBot/server.toml`).

use crate::handlers::play::dialog::{ACTION_FALL_DONE, ACTION_SNEAK_DONE, reply};
use crate::server::batch::Batch;
use crate::server::client_state::ClientState;
use crate::server::packet_handler::{PacketHandler, PacketHandlerError};
use crate::server_state::ServerState;
use minecraft_packets::play::player_command_packet::PlayerCommandPacket;
use minecraft_packets::play::player_input_packet::PlayerInputPacket;
use minecraft_protocol::prelude::ProtocolVersion;

pub const MIN_STREAK: u32 = 5;
pub const MAX_STREAK: u32 = 60;
pub const DEFAULT_STREAK: u32 = 10;

/// Parses the `WATCH_FALL` body. Falls back to the default for anything unreadable.
pub fn parse_streak(body: &[u8]) -> u32 {
    std::str::from_utf8(body)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map_or(DEFAULT_STREAK, |n| n.clamp(MIN_STREAK, MAX_STREAK))
}

/// Parses a count from the body; falls back to `default` and is clamped to `min..=max`.
pub fn parse_count(body: &[u8], default: u32, min: u32, max: u32) -> u32 {
    std::str::from_utf8(body)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .map_or(default, |n| n.clamp(min, max))
}

fn observe_sneak(batch: &mut Batch, client_state: &mut ClientState, sneaking: bool) {
    let passed = client_state
        .sneak_watch_mut()
        .is_some_and(|watch| watch.observe(sneaking));
    if passed {
        batch.queue(|| reply(ACTION_SNEAK_DONE, &[]));
    }
}

impl PacketHandler for PlayerInputPacket {
    fn handle(
        &self,
        client_state: &mut ClientState,
        _server_state: &ServerState,
    ) -> Result<Batch, PacketHandlerError> {
        let mut batch = Batch::new();
        if let Some(sneaking) = self.sneaking() {
            observe_sneak(&mut batch, client_state, sneaking);
        }
        Ok(batch)
    }
}

impl PacketHandler for PlayerCommandPacket {
    fn handle(
        &self,
        client_state: &mut ClientState,
        _server_state: &ServerState,
    ) -> Result<Batch, PacketHandlerError> {
        let mut batch = Batch::new();
        // Before 1.21.2 sneaking is an entity action (0 = press, 1 = release); later versions use player_input.
        if !client_state
            .protocol_version()
            .is_after_inclusive(ProtocolVersion::V1_21_2)
            && matches!(self.action(), 0 | 1)
        {
            observe_sneak(&mut batch, client_state, self.action() == 0);
        }
        Ok(batch)
    }
}

/// Called for every position packet.
pub fn observe_fall(batch: &mut Batch, client_state: &mut ClientState, feet_y: f64) {
    let passed = client_state
        .fall_watch_mut()
        .is_some_and(|watch| watch.observe(feet_y));
    if passed {
        batch.queue(|| reply(ACTION_FALL_DONE, &[]));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_is_clamped_and_defaults() {
        assert_eq!(parse_streak(b"10"), 10);
        assert_eq!(parse_streak(b"1"), MIN_STREAK);
        assert_eq!(parse_streak(b"9999"), MAX_STREAK);
        assert_eq!(parse_streak(b"abc"), DEFAULT_STREAK);
        assert_eq!(parse_streak(b""), DEFAULT_STREAK);
    }
}
