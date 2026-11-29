//! Block challenges for the anti-bot (`WATCH_BLOCKS`).
//!
//! The proxy sends `WATCH_BLOCKS` with the body `mode|block|times`, for example
//! `click|minecraft:crafting_table|3` or `break|minecraft:dirt|3`. The limbo builds a small stone
//! platform high in the air, teleports the player onto it and puts a column of target blocks in
//! front of them. Right-clicks (`click`) or dig attempts (`break`) on the targets are counted and
//! `BLOCKS_DONE` is sent when enough were seen. `BLOCKS_UNSUPPORTED` is sent when the block cannot be
//! resolved for the client's version. Starting the gravity check removes the platform again.

use crate::handlers::play::dialog::{ACTION_BLOCKS_DONE, ACTION_BLOCKS_UNSUPPORTED, reply};
use crate::server::batch::Batch;
use crate::server::client_state::{BlockMode, BlockWatch, ClientState};
use crate::server::packet_handler::{PacketHandler, PacketHandlerError};
use crate::server::packet_registry::PacketRegistry;
use crate::server_state::ServerState;
use blocks_report::{BlockStateLookup, InternalMapping};
use minecraft_packets::play::block_update_packet::BlockUpdatePacket;
use minecraft_packets::play::player_action_packet::PlayerActionPacket;
use minecraft_packets::play::synchronize_player_position_packet::SynchronizePlayerPositionPacket;
use minecraft_packets::play::use_item_on_packet::UseItemOnPacket;
use minecraft_protocol::prelude::ProtocolVersion;
use std::sync::OnceLock;

const PLATFORM_BLOCK: &str = "minecraft:stone";
const AIR: &str = "minecraft:air";
const MIN_TIMES: u32 = 1;
const MAX_TIMES: u32 = 9;

static INTERNAL_MAPPING: OnceLock<Option<InternalMapping>> = OnceLock::new();

/// Resolves a block name such as `minecraft:stone` to the client's block state id.
pub fn block_state_id(version: ProtocolVersion, name: &str) -> Option<i32> {
    let mapping = INTERNAL_MAPPING
        .get_or_init(|| blocks_report::load_internal_mapping().ok())
        .as_ref()?;
    let state = BlockStateLookup::new(mapping)
        .parse_state_string(name)
        .ok()?;
    let report = blocks_report::get_block_report_id_mapping(version).ok()?;
    blocks_report::get_block_id(&report, state.internal_id()).map(i32::from)
}

pub struct Request {
    pub mode: BlockMode,
    pub block: String,
    pub times: u32,
}

/// Parses `mode|block|times`.
pub fn parse_request(body: &[u8]) -> Option<Request> {
    let text = std::str::from_utf8(body).ok()?;
    let mut parts = text.split('|');
    let mode = match parts.next()?.trim() {
        "click" => BlockMode::Click,
        "break" => BlockMode::Break,
        _ => return None,
    };
    let block = parts.next()?.trim().to_string();
    if block.is_empty() || block.len() > 64 {
        return None;
    }
    let times = parts
        .next()
        .and_then(|t| t.trim().parse::<u32>().ok())
        .unwrap_or(3)
        .clamp(MIN_TIMES, MAX_TIMES);
    Some(Request { mode, block, times })
}

fn queue_update(batch: &mut Batch, pos: (i32, i32, i32), state: i32) {
    batch.queue(move || {
        PacketRegistry::BlockUpdate(BlockUpdatePacket::new(pos.0, pos.1, pos.2, state))
    });
}

/// Builds the platform and the targets and teleports the player onto it.
pub fn start(
    batch: &mut Batch,
    client_state: &mut ClientState,
    server_state: &ServerState,
    request: &Request,
) {
    let version = client_state.protocol_version();
    let (Some(platform_state), Some(target_state)) = (
        block_state_id(version, PLATFORM_BLOCK),
        block_state_id(version, &request.block),
    ) else {
        batch.queue(|| reply(ACTION_BLOCKS_UNSUPPORTED, &[]));
        return;
    };

    let (spawn_x, spawn_y, spawn_z) = server_state.spawn_position();
    let sx = spawn_x.floor() as i32;
    let sz = spawn_z.floor() as i32;
    let base_y = (spawn_y.floor() as i32 - 20).max(-48);

    let mut placed = Vec::new();
    for dx in -2..=2 {
        for dz in -2..=2 {
            let pos = (sx + dx, base_y, sz + dz);
            queue_update(batch, pos, platform_state);
            placed.push(pos);
        }
    }
    // A column of three targets two blocks in front of the player (south, +z).
    let mut targets = Vec::new();
    for dy in 1..=3 {
        let pos = (sx, base_y + dy, sz + 2);
        queue_update(batch, pos, target_state);
        placed.push(pos);
        targets.push(pos);
    }

    let packet = SynchronizePlayerPositionPacket::new(
        f64::from(sx) + 0.5,
        f64::from(base_y + 1),
        f64::from(sz) + 0.5,
        0.0,
        0.0,
    );
    batch.queue(|| PacketRegistry::SynchronizePlayerPosition(packet));

    client_state.start_block_watch(BlockWatch::new(
        request.mode,
        request.times,
        targets,
        target_state,
        placed,
    ));
}

/// Removes the platform and the targets (called when the gravity check starts).
pub fn stop(batch: &mut Batch, client_state: &mut ClientState) {
    let Some(watch) = client_state.take_block_watch() else {
        return;
    };
    if let Some(air) = block_state_id(client_state.protocol_version(), AIR) {
        for pos in watch.placed {
            queue_update(batch, pos, air);
        }
    }
}

fn count_hit(
    batch: &mut Batch,
    client_state: &mut ClientState,
    mode: BlockMode,
    pos: (i32, i32, i32),
    restore: bool,
) {
    let Some(watch) = client_state.block_watch_mut() else {
        return;
    };
    if watch.mode != mode || !watch.is_target(pos) {
        return;
    }
    let restore_state = watch.target_state;
    let passed = watch.hit();
    if restore {
        queue_update(batch, pos, restore_state);
    }
    if passed {
        batch.queue(|| reply(ACTION_BLOCKS_DONE, &[]));
    }
}

impl PacketHandler for UseItemOnPacket {
    fn handle(
        &self,
        client_state: &mut ClientState,
        _server_state: &ServerState,
    ) -> Result<Batch, PacketHandlerError> {
        let mut batch = Batch::new();
        count_hit(
            &mut batch,
            client_state,
            BlockMode::Click,
            self.block(),
            false,
        );
        Ok(batch)
    }
}

impl PacketHandler for PlayerActionPacket {
    fn handle(
        &self,
        client_state: &mut ClientState,
        _server_state: &ServerState,
    ) -> Result<Batch, PacketHandlerError> {
        let mut batch = Batch::new();
        match self.status() {
            // Started digging: counts as one attempt. Finished digging: only restore the block.
            0 => count_hit(
                &mut batch,
                client_state,
                BlockMode::Break,
                self.block(),
                true,
            ),
            2 => {
                if let Some(watch) = client_state.block_watch_mut() {
                    if watch.mode == BlockMode::Break && watch.is_target(self.block()) {
                        queue_update(&mut batch, self.block(), watch.target_state);
                    }
                }
            }
            _ => {}
        }
        Ok(batch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_requests() {
        let r = parse_request(b"click|minecraft:crafting_table|3").unwrap();
        assert_eq!(r.mode, BlockMode::Click);
        assert_eq!(r.block, "minecraft:crafting_table");
        assert_eq!(r.times, 3);
        assert_eq!(
            parse_request(b"break|minecraft:dirt|99").unwrap().times,
            MAX_TIMES
        );
        assert!(parse_request(b"jump|x|1").is_none());
        assert!(parse_request(b"click||1").is_none());
    }
}
