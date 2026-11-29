use minecraft_protocol::prelude::*;

/// Clientbound `minecraft:block_update`: changes a single block on the client.
#[derive(PacketOut)]
pub struct BlockUpdatePacket {
    location: Position,
    block_state: VarInt,
}

impl BlockUpdatePacket {
    pub fn new(x: i32, y: i32, z: i32, block_state: i32) -> Self {
        Self {
            location: Position::new(f64::from(x), f64::from(y), f64::from(z)),
            block_state: VarInt::from(block_state),
        }
    }
}
