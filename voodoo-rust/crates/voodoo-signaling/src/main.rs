use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use futures_util::{SinkExt, StreamExt};
use voodoo_net::SignalMessage;
use std::{collections::HashMap, net::SocketAddr, sync::Arc};
use tokio::sync::{RwLock, mpsc};
use uuid::Uuid;

type PeerTx = mpsc::UnboundedSender<Message>;

#[derive(Default)]
struct SignalingState {
    rooms: HashMap<String, HashMap<String, PeerTx>>,
}

#[tokio::main]
async fn main() {
    let state = Arc::new(RwLock::new(SignalingState::default()));
    let app = Router::new()
        .route("/ws", get(ws_handler))
        .with_state(state);

    let addr: SocketAddr = "0.0.0.0:9090".parse().expect("valid listen address");
    println!("voodoo-signaling WebRTC server listening on ws://{addr}/ws");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("bind port 9090");
    axum::serve(listener, app).await.expect("serve signaling");
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(state): State<Arc<RwLock<SignalingState>>>,
) -> impl IntoResponse {
    ws.on_upgrade(|socket| handle_peer(socket, state))
}

async fn handle_peer(socket: WebSocket, state: Arc<RwLock<SignalingState>>) {
    let peer_id = Uuid::new_v4().to_string();
    let (mut ws_tx, mut ws_rx) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Message>();

    let writer = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if ws_tx.send(msg).await.is_err() {
                break;
            }
        }
    });

    let mut current_room: Option<String> = None;

    while let Some(item) = ws_rx.next().await {
        let text = match item {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) => break,
            Ok(Message::Ping(_) | Message::Pong(_) | Message::Binary(_)) => continue,
            Err(_) => break,
        };
        let Ok(sig) = serde_json::from_str::<SignalMessage>(&text) else {
            continue;
        };

        match sig {
            SignalMessage::Join { room } => {
                let mut guard = state.write().await;
                let peers_map = guard.rooms.entry(room.clone()).or_default();
                let existing: Vec<String> = peers_map.keys().cloned().collect();

                // Notify existing peers
                if let Ok(joined_json) = serde_json::to_string(&SignalMessage::PeerJoined {
                    peer_id: peer_id.clone(),
                }) {
                    for ptx in peers_map.values() {
                        let _ = ptx.send(Message::Text(joined_json.clone().into()));
                    }
                }

                // Send Welcome to new peer
                if let Ok(welcome_json) = serde_json::to_string(&SignalMessage::Welcome {
                    peer_id: peer_id.clone(),
                    peers: existing,
                }) {
                    let _ = tx.send(Message::Text(welcome_json.into()));
                }

                peers_map.insert(peer_id.clone(), tx.clone());
                current_room = Some(room);
            }
            SignalMessage::Offer { to, sdp, .. } => {
                relay_to_peer(
                    &state,
                    current_room.as_deref(),
                    &to,
                    SignalMessage::Offer {
                        from: Some(peer_id.clone()),
                        to: to.clone(),
                        sdp,
                    },
                )
                .await;
            }
            SignalMessage::Answer { to, sdp, .. } => {
                relay_to_peer(
                    &state,
                    current_room.as_deref(),
                    &to,
                    SignalMessage::Answer {
                        from: Some(peer_id.clone()),
                        to: to.clone(),
                        sdp,
                    },
                )
                .await;
            }
            SignalMessage::IceCandidate { to, candidate, .. } => {
                relay_to_peer(
                    &state,
                    current_room.as_deref(),
                    &to,
                    SignalMessage::IceCandidate {
                        from: Some(peer_id.clone()),
                        to: to.clone(),
                        candidate,
                    },
                )
                .await;
            }
            _ => {}
        }
    }

    if let Some(room) = current_room {
        let mut guard = state.write().await;
        if let Some(peers_map) = guard.rooms.get_mut(&room) {
            peers_map.remove(&peer_id);
            if let Ok(left_json) = serde_json::to_string(&SignalMessage::PeerLeft {
                peer_id: peer_id.clone(),
            }) {
                for ptx in peers_map.values() {
                    let _ = ptx.send(Message::Text(left_json.clone().into()));
                }
            }
            if peers_map.is_empty() {
                guard.rooms.remove(&room);
            }
        }
    }
    writer.abort();
}

async fn relay_to_peer(
    state: &Arc<RwLock<SignalingState>>,
    room: Option<&str>,
    target_peer: &str,
    msg: SignalMessage,
) {
    let Some(room_name) = room else {
        return;
    };
    let guard = state.read().await;
    if let Some(target_tx) = guard
        .rooms
        .get(room_name)
        .and_then(|r| r.get(target_peer))
    {
        if let Ok(json) = serde_json::to_string(&msg) {
            let _ = target_tx.send(Message::Text(json.into()));
        }
    }
}
