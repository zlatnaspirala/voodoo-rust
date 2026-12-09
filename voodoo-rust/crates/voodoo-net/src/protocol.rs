use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u16 = 1;
pub const MAX_PACKET_BYTES: usize = 64 * 1024;

/// Per-entity bitmask controlling which scene channels a networked entity emits automatically.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NetEmitMask(pub u32);

impl NetEmitMask {
    pub const NONE: Self = Self(0);
    pub const POSITION: Self = Self(1 << 0);
    pub const ROTATION: Self = Self(1 << 1);
    pub const SCALE: Self = Self(1 << 2);
    pub const VERTEX_ANIM: Self = Self(1 << 3);
    pub const SPRITE_ANIM: Self = Self(1 << 4);
    pub const MATERIAL: Self = Self(1 << 5);

    pub const POS_AND_ROT: Self = Self(Self::POSITION.0 | Self::ROTATION.0);
    pub const FULL_TRANSFORM: Self = Self(Self::POSITION.0 | Self::ROTATION.0 | Self::SCALE.0);
    pub const ALL: Self = Self(
        Self::POSITION.0
            | Self::ROTATION.0
            | Self::SCALE.0
            | Self::VERTEX_ANIM.0
            | Self::SPRITE_ANIM.0
            | Self::MATERIAL.0,
    );

    #[inline]
    pub const fn contains(self, flag: Self) -> bool {
        (self.0 & flag.0) == flag.0
    }

    #[inline]
    pub const fn any(self) -> bool {
        self.0 != 0
    }

    #[inline]
    pub const fn with(self, flag: Self, enabled: bool) -> Self {
        if enabled {
            Self(self.0 | flag.0)
        } else {
            Self(self.0 & !flag.0)
        }
    }

    pub const fn from_flags(
        pos: bool,
        rot: bool,
        scale: bool,
        vertex_anim: bool,
        sprite_anim: bool,
        material: bool,
    ) -> Self {
        let mut bits = 0_u32;
        if pos {
            bits |= Self::POSITION.0;
        }
        if rot {
            bits |= Self::ROTATION.0;
        }
        if scale {
            bits |= Self::SCALE.0;
        }
        if vertex_anim {
            bits |= Self::VERTEX_ANIM.0;
        }
        if sprite_anim {
            bits |= Self::SPRITE_ANIM.0;
        }
        if material {
            bits |= Self::MATERIAL.0;
        }
        Self(bits)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SignalMessage {
    ProtocolVersion { version: u16 },
    Join { room: String },
    Welcome { peer_id: String, peers: Vec<String> },
    PeerJoined { peer_id: String },
    PeerLeft { peer_id: String },
    Offer { from: Option<String>, to: String, sdp: String },
    Answer { from: Option<String>, to: String, sdp: String },
    IceCandidate { from: Option<String>, to: String, candidate: String },
    /// Server-relayed gameplay packet. Used by native clients and as the
    /// cross-platform fallback when direct WebRTC is unavailable.
    Packet { packet: ReplicationPacket },
    /// Join a matchmaking queue. The server creates a room when max_players
    /// compatible clients have queued.
    FindMatch { queue: String, region: String, max_players: u16 },
    MatchFound { room: String, peers: Vec<String> },
    QueueStatus { position: usize },
    LeaveQueue,
    Error { message: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ReplicationPacket {
    /// Full Position + Rotation snapshot for synchronized articulated/player actors.
    TransformSnapshot {
        entity_slot: u32,
        pos: [f32; 3],
        rot: [f32; 4],
    },
    /// Position-only channel update.
    PositionSync {
        entity_slot: u32,
        pos: [f32; 3],
    },
    /// Rotation-only quaternion channel update.
    RotationSync {
        entity_slot: u32,
        rot: [f32; 4],
    },
    /// Scale-only channel update.
    ScaleSync {
        entity_slot: u32,
        scale: [f32; 3],
    },
    /// GPU Vertex Animation Set / MorphTarget weight synchronization.
    VertexAnimSync {
        entity_slot: u32,
        mode: u32,
        speed: f32,
        amplitude: f32,
        frequency: f32,
        morph_weight: f32,
    },
    /// Pseudo-2D SpriteSheet animation state synchronization.
    SpriteAnimSync {
        entity_slot: u32,
        enabled: bool,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
    },
    /// PBR material color, metallic, roughness, and emissive synchronization.
    MaterialSync {
        entity_slot: u32,
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
    },
    ApplyImpulseRpc {
        entity_slot: u32,
        impulse: [f32; 3],
    },
}
