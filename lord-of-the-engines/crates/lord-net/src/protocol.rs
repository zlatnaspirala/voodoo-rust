use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum SignalMessage {
    Join { room: String },
    Welcome { peer_id: String, peers: Vec<String> },
    PeerJoined { peer_id: String },
    PeerLeft { peer_id: String },
    Offer { from: Option<String>, to: String, sdp: String },
    Answer { from: Option<String>, to: String, sdp: String },
    IceCandidate { from: Option<String>, to: String, candidate: String },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ReplicationPacket {
    TransformSnapshot {
        entity_slot: u32,
        pos: [f32; 3],
        rot: [f32; 4],
    },
    ApplyImpulseRpc {
        entity_slot: u32,
        impulse: [f32; 3],
    },
}
