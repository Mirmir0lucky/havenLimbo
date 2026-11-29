use minecraft_protocol::prelude::*;

/// Serverbound `minecraft:use_item_on`: the player right-clicked a block.
/// Only the hand and the clicked block are read; the rest of the packet is ignored.
#[derive(PacketIn)]
pub struct UseItemOnPacket {
    _hand: VarInt,
    location: Position,
    _rest: Vec<u8>,
}

impl UseItemOnPacket {
    pub fn block(&self) -> (i32, i32, i32) {
        (
            self.location.block_x(),
            self.location.block_y(),
            self.location.block_z(),
        )
    }
}
