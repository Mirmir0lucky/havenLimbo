use minecraft_protocol::prelude::*;

/// Serverbound `minecraft:player_input`.
///
/// 1.21.2+: a single flags byte (`0x20` = sneak). 1.21.0 - 1.21.1: `f32 sideways, f32 forward, u8 flags`
/// (`0x02` = sneak). The raw bytes are kept and decoded by length so both layouts work.
#[derive(PacketIn)]
pub struct PlayerInputPacket {
    data: Vec<u8>,
}

impl PlayerInputPacket {
    /// True while the sneak key is held, or `None` when the layout is not recognised.
    pub fn sneaking(&self) -> Option<bool> {
        match self.data.len() {
            1 => Some(self.data[0] & 0x20 != 0),
            9 => Some(self.data[8] & 0x02 != 0),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::PlayerInputPacket;

    #[test]
    fn decodes_both_layouts() {
        assert_eq!(
            PlayerInputPacket { data: vec![0x20] }.sneaking(),
            Some(true)
        );
        assert_eq!(
            PlayerInputPacket { data: vec![0x10] }.sneaking(),
            Some(false)
        );
        let mut old = vec![0u8; 9];
        old[8] = 0x02;
        assert_eq!(PlayerInputPacket { data: old }.sneaking(), Some(true));
        assert_eq!(PlayerInputPacket { data: vec![] }.sneaking(), None);
    }
}
