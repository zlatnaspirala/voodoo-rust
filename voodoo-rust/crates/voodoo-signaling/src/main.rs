use axum::{
    Router,
    extract::{State, ws::{Message, WebSocket, WebSocketUpgrade}},
    response::IntoResponse,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use std::{collections::{HashMap, VecDeque}, net::SocketAddr, sync::Arc};
use tokio::sync::RwLock;
use tokio::sync::mpsc;
use uuid::Uuid;
use voodoo_net::SignalMessage;

type PeerTx = mpsc::Sender<Message>;

#[derive(Clone)]
struct QueuedPeer {
    peer_id: String,
    tx: PeerTx,
}

#[derive(Default)]
struct SignalingState {
    rooms: HashMap<String, HashMap<String, PeerTx>>,
    peer_rooms: HashMap<String, String>,
    queues: HashMap<String, VecDeque<QueuedPeer>>,
}

#[tokio::main]
async fn main() {
    let state = Arc::new(RwLock::new(SignalingState::default()));
    let app = build_app(state);

    let addr: SocketAddr = "0.0.0.0:9090".parse().expect("valid listen address");
    println!("Voodoo multiplayer server listening on ws://{addr}/ws");
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind port 9090");
    axum::serve(listener, app).await.expect("serve multiplayer");
}

fn build_app(state: Arc<RwLock<SignalingState>>) -> Router {
    Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state)
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<RwLock<SignalingState>>>,
) -> impl IntoResponse {
    ws.max_message_size(voodoo_net::protocol::MAX_PACKET_BYTES)
        .on_upgrade(|socket| handle_peer(socket, state))
}

async fn handle_peer(socket: WebSocket, state: Arc<RwLock<SignalingState>>) {
    let peer_id = Uuid::new_v4().to_string();
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::channel::<Message>(256);
    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_tx.send(msg).await.is_err() { break; }
        }
    });

    while let Some(item) = ws_rx.next().await {
        let text = match item {
            Ok(Message::Text(text)) => text,
            Ok(Message::Close(_)) => break,
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_)) => continue,
            Err(_) => break,
        };
        if text.len() > voodoo_net::protocol::MAX_PACKET_BYTES { break; }
        let Ok(message) = serde_json::from_str::<SignalMessage>(&text) else { continue; };
        match message {
            SignalMessage::ProtocolVersion { version } => {
                if version != voodoo_net::protocol::PROTOCOL_VERSION {
                    send_signal(&tx, &SignalMessage::Error { message: format!("protocol version mismatch: server {}, client {}", voodoo_net::protocol::PROTOCOL_VERSION, version) });
                    break;
                }
            }
            SignalMessage::Join { room } => {
                join_room(&state, &peer_id, &room, &tx).await;
            }
            SignalMessage::FindMatch { queue, region, max_players } => {
                enqueue_match(&state, &peer_id, &queue, &region, max_players, &tx).await;
            }
            SignalMessage::LeaveQueue => {
                remove_from_queues(&state, &peer_id).await;
            }
            SignalMessage::Packet { packet } => {
                relay_packet(&state, &peer_id, packet).await;
            }
            SignalMessage::Offer { to, sdp, .. } => {
                relay_to_peer(&state, &peer_id, &to, SignalMessage::Offer {
                    from: Some(peer_id.clone()), to: to.clone(), sdp,
                }).await;
            }
            SignalMessage::Answer { to, sdp, .. } => {
                relay_to_peer(&state, &peer_id, &to, SignalMessage::Answer {
                    from: Some(peer_id.clone()), to: to.clone(), sdp,
                }).await;
            }
            SignalMessage::IceCandidate { to, candidate, .. } => {
                relay_to_peer(&state, &peer_id, &to, SignalMessage::IceCandidate {
                    from: Some(peer_id.clone()), to: to.clone(), candidate,
                }).await;
            }
            _ => {}
        }
    }

    remove_from_queues(&state, &peer_id).await;
    leave_room(&state, &peer_id).await;
    writer.abort();
}

fn send_signal(tx: &PeerTx, message: &SignalMessage) {
    if let Ok(json) = serde_json::to_string(message) {
        let _ = tx.try_send(Message::Text(json.into()));
    }
}

async fn join_room(
    state: &Arc<RwLock<RwLockState>>,
    peer_id: &str,
    room: &str,
    tx: &PeerTx,
) {
    let mut guard = state.write().await;
    if guard.peer_rooms.contains_key(peer_id) { return; }
    guard.queues.retain(|_, waiting| {
        waiting.retain(|peer| peer.peer_id != peer_id);
        !waiting.is_empty()
    });
    let peers = guard.rooms.entry(room.to_string()).or_default();
    let existing: Vec<String> = peers.keys().cloned().collect();
    for peer_tx in peers.values() {
        send_signal(peer_tx, &SignalMessage::PeerJoined { peer_id: peer_id.to_string() });
    }
    send_signal(tx, &SignalMessage::Welcome { peer_id: peer_id.to_string(), peers: existing });
    peers.insert(peer_id.to_string(), tx.clone());
    guard.peer_rooms.insert(peer_id.to_string(), room.to_string());
}

type RwLockState = SignalingState;

async fn enqueue_match(
    state: &Arc<RwLock<RwLockState>>,
    peer_id: &str,
    queue: &str,
    region: &str,
    max_players: u16,
    tx: &PeerTx,
) {
    let max_players = max_players.clamp(2, 64) as usize;
    let queue_key = format!("{}|{}|{}", queue.trim(), region.trim(), max_players);
    let mut guard = state.write().await;
    if guard.peer_rooms.contains_key(peer_id) { return; }
    for waiting in guard.queues.values_mut() {
        waiting.retain(|peer| peer.peer_id != peer_id);
    }
    let position = {
        let waiting = guard.queues.entry(queue_key.clone()).or_default();
        waiting.push_back(QueuedPeer { peer_id: peer_id.to_string(), tx: tx.clone() });
        waiting.len()
    };
    send_signal(tx, &SignalMessage::QueueStatus { position });

    loop {
        let group = {
            let Some(waiting) = guard.queues.get_mut(&queue_key) else { break; };
            if waiting.len() < max_players { break; }
            let mut group = Vec::with_capacity(max_players);
            for _ in 0..max_players {
                if let Some(peer) = waiting.pop_front() { group.push(peer); }
            }
            group
        };
        let room = format!("match-{}", Uuid::new_v4().simple());
        let peer_ids: Vec<String> = group.iter().map(|peer| peer.peer_id.clone()).collect();
        let mut room_peers = HashMap::new();
        for peer in &group {
            room_peers.insert(peer.peer_id.clone(), peer.tx.clone());
            guard.peer_rooms.insert(peer.peer_id.clone(), room.clone());
        }
        for peer in &group {
            let others = peer_ids.iter().filter(|id| *id != &peer.peer_id).cloned().collect();
            send_signal(&peer.tx, &SignalMessage::MatchFound { room: room.clone(), peers: others });
        }
        guard.rooms.insert(room, room_peers);
    }
    guard.queues.retain(|_, waiting| !waiting.is_empty());
}

async fn remove_from_queues(state: &Arc<RwLock<RwLockState>>, peer_id: &str) {
    let mut guard = state.write().await;
    guard.queues.retain(|_, waiting| {
        waiting.retain(|peer| peer.peer_id != peer_id);
        !waiting.is_empty()
    });
}

async fn leave_room(state: &Arc<RwLock<RwLockState>>, peer_id: &str) {
    let mut guard = state.write().await;
    let Some(room) = guard.peer_rooms.remove(peer_id) else { return; };
    let room_empty = if let Some(peers) = guard.rooms.get_mut(&room) {
        peers.remove(peer_id);
        for peer_tx in peers.values() {
            let _ = peer_tx.try_send(Message::Text(
                serde_json::to_string(&SignalMessage::PeerLeft { peer_id: peer_id.to_string() })
                    .unwrap_or_default().into()
            ));
        }
        peers.is_empty()
    } else {
        false
    };
    if room_empty { guard.rooms.remove(&room); }
}

async fn relay_packet(
    state: &Arc<RwLock<RwLockState>>,
    sender: &str,
    packet: voodoo_net::ReplicationPacket,
) {
    let guard = state.read().await;
    let Some(room) = guard.peer_rooms.get(sender) else { return; };
    let Some(peers) = guard.rooms.get(room) else { return; };
    let message = SignalMessage::Packet { packet };
    if let Ok(json) = serde_json::to_string(&message) {
        for (peer_id, tx) in peers {
            if peer_id != sender {
            let _ = tx.try_send(Message::Text(json.clone().into()));
            }
        }
    }
}

async fn relay_to_peer(
    state: &Arc<RwLock<RwLockState>>,
    sender: &str,
    target_peer: &str,
    message: SignalMessage,
) {
    let guard = state.read().await;
    let Some(room) = guard.peer_rooms.get(sender) else { return; };
    if let Some(target_tx) = guard.rooms.get(room).and_then(|room| room.get(target_peer)) {
        send_signal(target_tx, &message);
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use voodoo_net::{NetTransport, NetworkSession, ReplicationPacket};

    async fn start_test_server() -> String {
        let state = Arc::new(RwLock::new(SignalingState::default()));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move {
            axum::serve(listener, build_app(state)).await.unwrap();
        });
        format!("ws://{}/ws", address)
    }

    async fn wait_connected(session: &NetworkSession) {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while !session.is_connected() {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.expect("client should join the room");
    }

    async fn wait_peer_count(session: &NetworkSession, expected: usize) {
        tokio::time::timeout(std::time::Duration::from_secs(3), async {
            while session.connected_peers() != expected {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.expect("room peer count should converge");
    }

    #[tokio::test]
    async fn native_clients_join_room_and_relay_gameplay_packets() {
        let url = start_test_server().await;
        let mut host = NetworkSession::new();
        let mut client = NetworkSession::new();
        host.connect(&url, "native-relay-test");
        client.connect(&url, "native-relay-test");
        wait_connected(&host).await;
        wait_connected(&client).await;
        wait_peer_count(&host, 1).await;
        wait_peer_count(&client, 1).await;

        host.emit_position(17, [1.0, 2.0, 3.0]);
        let received = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let packets = client.poll_packets();
                if !packets.is_empty() { break packets; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.expect("replication packet should be relayed");

        assert!(matches!(
            received.first(),
            Some(ReplicationPacket::PositionSync { entity_slot: 17, pos })
                if *pos == [1.0, 2.0, 3.0]
        ));
        assert_eq!(host.connected_peers(), 1);
        assert_eq!(client.connected_peers(), 1);
    }

    #[tokio::test]
    async fn matchmaking_assigns_compatible_clients_to_same_room() {
        let url = start_test_server().await;
        let mut first = NetworkSession::new();
        let mut second = NetworkSession::new();
        first.connect_matchmaking(&url, "deathmatch", "local", 2);
        second.connect_matchmaking(&url, "deathmatch", "local", 2);
        wait_connected(&first).await;
        wait_connected(&second).await;
        wait_peer_count(&first, 1).await;
        wait_peer_count(&second, 1).await;

        first.emit_position(3, [4.0, 5.0, 6.0]);
        let received = tokio::time::timeout(std::time::Duration::from_secs(3), async {
            loop {
                let packets = second.poll_packets();
                if !packets.is_empty() { break packets; }
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
        }).await.expect("matched players should share gameplay packets");
        assert!(matches!(received.first(), Some(ReplicationPacket::PositionSync { entity_slot: 3, .. })));
    }

    #[tokio::test]
    async fn joining_room_removes_peer_from_matchmaking_queue() {
        let state = Arc::new(RwLock::new(SignalingState::default()));
        let (queued_tx, _queued_rx) = mpsc::channel(16);
        let (joining_tx, _joining_rx) = mpsc::channel(16);
        let (other_tx, _other_rx) = mpsc::channel(16);

        enqueue_match(&state, "peer-1", "deathmatch", "local", 2, &queued_tx).await;
        join_room(&state, "peer-1", "private-room", &joining_tx).await;
        enqueue_match(&state, "peer-2", "deathmatch", "local", 2, &other_tx).await;

        let guard = state.read().await;
        assert_eq!(guard.peer_rooms.get("peer-1").map(String::as_str), Some("private-room"));
        assert_eq!(
            guard.rooms.get("private-room").map(|peers| peers.len()),
            Some(1)
        );
        assert_eq!(
            guard.queues.get("deathmatch|local|2").map(VecDeque::len),
            Some(1)
        );
        assert!(guard.peer_rooms.get("peer-2").is_none());
    }
}
