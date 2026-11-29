use minecraft_protocol::prelude::*;

/// Serverbound `minecraft:player_command` (entity action).
///
/// Before 1.21.2 sneaking is reported here: action 0 = press shift, 1 = release shift.
#[derive(PacketIn)]
pub struct PlayerCommandPacket {
    _entity_id: VarInt,
    action: VarInt,
    _data: VarInt,
}

impl PlayerCommandPacket {
    pub fn action(&self) -> i32 {
        self.action.inner()
    }
}
