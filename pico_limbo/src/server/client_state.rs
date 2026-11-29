use crate::server::game_profile::GameProfile;
use minecraft_packets::login::Property;
use minecraft_protocol::prelude::{Direction, ProtocolVersion, State, Uuid};
use tracing::info;

#[derive(PartialEq, Eq)]
pub enum KeepAliveStatus {
    Disabled,
    ShouldEnable,
    Enabled,
}

/// Anti-bot gravity check: a real client falling in the air reports Y positions that follow
/// the vanilla gravity curve (`v = (v - 0.08) * 0.98` every tick). Bots that do not simulate
/// physics report a constant or linearly changing Y.
#[derive(Debug, Clone)]
pub struct FallWatch {
    required_streak: u32,
    last_y: Option<f64>,
    last_delta: f64,
    streak: u32,
    done: bool,
}

/// What the player has to do with the challenge blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockMode {
    /// Right-click the target blocks.
    Click,
    /// Start digging the target blocks.
    Break,
}

/// Anti-bot block challenge: the player stands on a small platform with target blocks in front.
#[derive(Debug, Clone)]
pub struct BlockWatch {
    pub mode: BlockMode,
    required: u32,
    count: u32,
    done: bool,
    /// Target block positions.
    pub targets: Vec<(i32, i32, i32)>,
    /// Block state id of the target block, used to restore it after a dig attempt.
    pub target_state: i32,
    /// Every block that was placed (platform and targets), removed again when the check ends.
    pub placed: Vec<(i32, i32, i32)>,
}

impl BlockWatch {
    pub fn new(
        mode: BlockMode,
        required: u32,
        targets: Vec<(i32, i32, i32)>,
        target_state: i32,
        placed: Vec<(i32, i32, i32)>,
    ) -> Self {
        Self {
            mode,
            required,
            count: 0,
            done: false,
            targets,
            target_state,
            placed,
        }
    }

    pub fn is_target(&self, pos: (i32, i32, i32)) -> bool {
        self.targets.contains(&pos)
    }

    /// Counts one interaction. Returns true exactly once, when enough were counted.
    pub const fn hit(&mut self) -> bool {
        self.count += 1;
        if !self.done && self.count >= self.required {
            self.done = true;
            return true;
        }
        false
    }
}

/// Anti-bot sneak check: the player has to press the sneak key `required` times.
#[derive(Debug, Clone)]
pub struct SneakWatch {
    required: u32,
    presses: u32,
    down: bool,
    done: bool,
}

impl SneakWatch {
    pub const fn new(required: u32) -> Self {
        Self {
            required,
            presses: 0,
            down: false,
            done: false,
        }
    }

    /// Feeds the current sneak state. Returns true exactly once, when enough presses were counted.
    pub const fn observe(&mut self, sneaking: bool) -> bool {
        if sneaking && !self.down {
            self.presses += 1;
        }
        self.down = sneaking;
        if !self.done && self.presses >= self.required {
            self.done = true;
            return true;
        }
        false
    }
}

impl FallWatch {
    const GRAVITY: f64 = 0.08;
    const DRAG: f64 = 0.98;
    const TOLERANCE: f64 = 0.003;

    pub const fn new(required_streak: u32) -> Self {
        Self {
            required_streak,
            last_y: None,
            last_delta: 0.0,
            streak: 0,
            done: false,
        }
    }

    /// Feeds one reported Y position. Returns true exactly once, when the check is passed.
    pub fn observe(&mut self, y: f64) -> bool {
        if self.done {
            return false;
        }
        let Some(last_y) = self.last_y else {
            self.last_y = Some(y);
            return false;
        };
        let delta = y - last_y;
        let expected = (self.last_delta - Self::GRAVITY) * Self::DRAG;
        if (delta - expected).abs() <= Self::TOLERANCE {
            self.streak += 1;
        } else {
            self.streak = 0;
        }
        self.last_y = Some(y);
        self.last_delta = delta;
        if self.streak >= self.required_streak {
            self.done = true;
            return true;
        }
        false
    }
}

impl Default for ClientState {
    fn default() -> Self {
        Self {
            clientbound_state: State::Handshake,
            serverbound_state: State::Handshake,
            protocol_version: ProtocolVersion::Any,
            kick_message: None,
            message_id: -1,
            game_profile: None,
            keep_alive_enabled: KeepAliveStatus::Disabled,
            feet_y: 0.0,
            is_flight_allowed: false,
            is_flying: false,
            flying_speed: 0.05,
            player_loaded: false,
            pending_dialog: None,
            fall_watch: None,
            sneak_watch: None,
            block_watch: None,
        }
    }
}

pub struct ClientState {
    clientbound_state: State,
    serverbound_state: State,
    protocol_version: ProtocolVersion,
    kick_message: Option<String>,
    message_id: i32,
    game_profile: Option<GameProfile>,
    keep_alive_enabled: KeepAliveStatus,
    feet_y: f64,
    is_flight_allowed: bool,
    is_flying: bool,
    flying_speed: f32,
    player_loaded: bool,
    pending_dialog: Option<pico_nbt::Value>,
    fall_watch: Option<FallWatch>,
    sneak_watch: Option<SneakWatch>,
    block_watch: Option<BlockWatch>,
}

impl ClientState {
    const ANONYMOUS: &'static str = "Anonymous";

    // Kick

    pub fn kick(&mut self, kick_message: &str) {
        self.kick_message = Some(kick_message.to_string());
    }

    pub fn should_kick(&self) -> Option<String> {
        self.kick_message.clone()
    }

    // State

    pub const fn clientbound_state(&self) -> State {
        self.clientbound_state
    }

    pub const fn serverbound_state(&self) -> State {
        self.serverbound_state
    }

    pub const fn set_state(&mut self, direction: Direction, new_state: State) {
        match direction {
            Direction::Clientbound => {
                self.clientbound_state = new_state;
            }
            Direction::Serverbound => {
                self.serverbound_state = new_state;
            }
        }
    }

    // Protocol version

    pub const fn protocol_version(&self) -> ProtocolVersion {
        self.protocol_version
    }

    pub const fn set_protocol_version(&mut self, new_protocol_version: ProtocolVersion) {
        self.protocol_version = new_protocol_version;
    }

    // Velocity

    pub const fn set_velocity_login_message_id(&mut self, message_id: i32) {
        self.message_id = message_id;
    }

    pub const fn get_velocity_login_message_id(&self) -> i32 {
        self.message_id
    }

    // Game profile

    pub fn set_game_profile(&mut self, game_profile: GameProfile) {
        if let Some(ref mut existing_game_profile) = self.game_profile {
            existing_game_profile.set_name(&game_profile.username());
        } else {
            self.game_profile = Some(game_profile);
        }

        if let Some(ref existing_game_profile) = self.game_profile
            && !existing_game_profile.is_anonymous()
        {
            info!(
                "UUID of player {} is {}",
                existing_game_profile.username(),
                existing_game_profile.uuid()
            );
        }
    }

    pub fn game_profile(&self) -> Option<GameProfile> {
        self.game_profile.clone()
    }

    pub fn get_username(&self) -> String {
        self.game_profile().map_or_else(
            || Self::ANONYMOUS.to_owned(),
            |profile| profile.username().to_owned(),
        )
    }

    pub fn get_unique_id(&self) -> Uuid {
        self.game_profile()
            .map_or_else(Uuid::default, |profile| profile.uuid())
    }

    pub fn get_textures(&self) -> Option<Property> {
        self.game_profile()
            .and_then(|profile| profile.textures().cloned())
    }

    // Keep alive

    pub fn should_enable_keep_alive(&self) -> bool {
        self.keep_alive_enabled == KeepAliveStatus::ShouldEnable
    }

    pub fn set_keep_alive_should_enable(&mut self) {
        if self.keep_alive_enabled == KeepAliveStatus::Disabled {
            self.keep_alive_enabled = KeepAliveStatus::ShouldEnable;
        }
    }

    pub fn set_keep_alive_enabled(&mut self) {
        if self.keep_alive_enabled == KeepAliveStatus::ShouldEnable {
            self.keep_alive_enabled = KeepAliveStatus::Enabled;
        }
    }

    // Position

    pub const fn get_y_position(&self) -> f64 {
        self.feet_y
    }

    pub const fn set_feet_position(&mut self, feet_y: f64) {
        self.feet_y = feet_y;
    }

    // Loading and dialogs

    /// The client reported `player_loaded`: it has left the loading screen.
    pub const fn is_player_loaded(&self) -> bool {
        self.player_loaded
    }

    pub const fn set_player_loaded(&mut self) {
        self.player_loaded = true;
    }

    /// Keeps a dialog until the client has finished loading. A newer dialog replaces the older one.
    pub fn set_pending_dialog(&mut self, dialog: pico_nbt::Value) {
        self.pending_dialog = Some(dialog);
    }

    pub const fn take_pending_dialog(&mut self) -> Option<pico_nbt::Value> {
        self.pending_dialog.take()
    }

    // Anti-bot

    pub fn start_fall_watch(&mut self, required_streak: u32) {
        self.fall_watch = Some(FallWatch::new(required_streak));
    }

    pub fn start_sneak_watch(&mut self, required: u32) {
        self.sneak_watch = Some(SneakWatch::new(required));
    }

    pub fn start_block_watch(&mut self, watch: BlockWatch) {
        self.block_watch = Some(watch);
    }

    pub const fn block_watch_mut(&mut self) -> Option<&mut BlockWatch> {
        self.block_watch.as_mut()
    }

    pub const fn take_block_watch(&mut self) -> Option<BlockWatch> {
        self.block_watch.take()
    }

    pub const fn sneak_watch_mut(&mut self) -> Option<&mut SneakWatch> {
        self.sneak_watch.as_mut()
    }

    pub const fn fall_watch_mut(&mut self) -> Option<&mut FallWatch> {
        self.fall_watch.as_mut()
    }

    // Movement

    pub const fn is_flight_allowed(&self) -> bool {
        self.is_flight_allowed
    }

    pub const fn set_is_flight_allowed(&mut self, allow_flight: bool) {
        self.is_flight_allowed = allow_flight;
    }

    pub const fn is_flying(&self) -> bool {
        self.is_flying
    }

    pub const fn set_is_flying(&mut self, is_flying: bool) {
        self.is_flying = is_flying;
    }

    pub const fn get_flying_speed(&self) -> f32 {
        self.flying_speed
    }

    pub const fn set_flying_speed(&mut self, flying_speed: f32) {
        self.flying_speed = flying_speed;
    }
}

#[cfg(test)]
mod fall_watch_tests {
    use super::FallWatch;

    fn falling_positions(start: f64, ticks: usize) -> Vec<f64> {
        let mut y = start;
        let mut v = 0.0;
        let mut out = vec![y];
        for _ in 0..ticks {
            v = (v - 0.08) * 0.98;
            y += v;
            out.push(y);
        }
        out
    }

    #[test]
    fn real_fall_passes_once() {
        let mut watch = FallWatch::new(10);
        let results: Vec<bool> = falling_positions(300.0, 30)
            .into_iter()
            .map(|y| watch.observe(y))
            .collect();
        assert_eq!(results.iter().filter(|r| **r).count(), 1);
    }

    #[test]
    fn standing_still_never_passes() {
        let mut watch = FallWatch::new(10);
        assert!(!(0..100).any(|_| watch.observe(64.0)));
    }

    #[test]
    fn constant_speed_fall_never_passes() {
        let mut watch = FallWatch::new(10);
        assert!(!(0..100).any(|i| watch.observe(300.0 - f64::from(i) * 0.5)));
    }
}

#[cfg(test)]
mod sneak_watch_tests {
    use super::SneakWatch;

    #[test]
    fn counts_presses_not_ticks() {
        let mut w = SneakWatch::new(2);
        assert!(!w.observe(true));
        assert!(!w.observe(true)); // still held: one press
        assert!(!w.observe(false));
        assert!(w.observe(true)); // second press
        assert!(!w.observe(false));
        assert!(!w.observe(true)); // fires only once
    }
}

#[cfg(test)]
mod block_watch_tests {
    use super::{BlockMode, BlockWatch};

    #[test]
    fn counts_hits_on_targets() {
        let mut w = BlockWatch::new(BlockMode::Click, 2, vec![(0, 1, 2)], 5, vec![]);
        assert!(w.is_target((0, 1, 2)));
        assert!(!w.is_target((9, 9, 9)));
        assert!(!w.hit());
        assert!(w.hit());
        assert!(!w.hit());
    }
}
