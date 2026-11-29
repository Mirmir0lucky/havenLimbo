use minecraft_protocol::prelude::*;

/// Serverbound `minecraft:player_action` (digging and similar).
/// Status 0 = started digging, 2 = finished digging.
#[derive(PacketIn)]
pub struct PlayerActionPacket {
    status: VarInt,
    location: Position,
    _rest: Vec<u8>,
}

impl PlayerActionPacket {
    pub fn status(&self) -> i32 {
        self.status.inner()
    }

    pub fn block(&self) -> (i32, i32, i32) {
        (
            self.location.block_x(),
            self.location.block_y(),
            self.location.block_z(),
        )
    }
}
