use crate::protocol::{NetEmitMask, ReplicationPacket};
use std::collections::HashMap;
#[cfg(not(target_os = "emscripten"))]
use std::{collections::VecDeque, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering}}, sync::mpsc, thread};
#[cfg(not(target_os = "emscripten"))]
use futures_util::{SinkExt, StreamExt};
#[cfg(not(target_os = "emscripten"))]
use tokio_tungstenite::{connect_async, tungstenite::Message};

pub trait NetTransport: Send + Sync {
    fn connect(&mut self, signaling_url: &str, room: &str);
    fn send_packet(&mut self, packet: &ReplicationPacket);
    fn poll_packets(&mut self) -> Vec<ReplicationPacket>;
    fn connected_peers(&self) -> usize;
    fn is_connected(&self) -> bool;
}

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    fn voodoo_rtc_connect(url: *const std::ffi::c_char, room: *const std::ffi::c_char);
    fn voodoo_rtc_broadcast(data: *const u8, len: u32);
    fn voodoo_rtc_poll_packet(out_ptr: *mut u8, max_len: u32) -> i32;
    fn voodoo_rtc_peer_count() -> i32;
    fn voodoo_rtc_is_connected() -> i32;
    fn voodoo_rtc_matchmake(url: *const std::ffi::c_char, queue: *const std::ffi::c_char, region: *const std::ffi::c_char, max_players: u32);
    fn voodoo_emscripten_http_fetch(
        method: *const std::ffi::c_char,
        url: *const std::ffi::c_char,
        body: *const std::ffi::c_char,
        content_type: *const std::ffi::c_char,
        request_id: usize,
        timeout_ms: u32,
    );
}

#[cfg(target_os = "emscripten")]
pub fn emscripten_http_fetch(
    method: &std::ffi::CStr,
    url: &std::ffi::CStr,
    body: &std::ffi::CStr,
    content_type: &std::ffi::CStr,
    request_id: usize,
    timeout_ms: u32,
) {
    // SAFETY: all C strings remain alive for the duration of this call. The
    // Emscripten bridge copies them before starting the asynchronous request.
    unsafe {
        voodoo_emscripten_http_fetch(
            method.as_ptr(),
            url.as_ptr(),
            body.as_ptr(),
            content_type.as_ptr(),
            request_id,
            timeout_ms,
        );
    }
}

#[derive(Debug, Clone)]
pub struct NetObjectTrack {
    pub mask: NetEmitMask,
    pub emit_hz: f32,
    pub accum_dt: f32,
    pub initialized: bool,
    pub last_pos: [f32; 3],
    pub last_rot: [f32; 4],
    pub last_scale: [f32; 3],
    pub last_anim: (u32, f32, f32, f32, f32),
    pub last_sprite: (bool, u32, u32, f32, bool),
    pub last_material: ([f32; 4], f32, f32, [f32; 3]),
}

impl Default for NetObjectTrack {
    fn default() -> Self {
        Self {
            mask: NetEmitMask::NONE,
            emit_hz: 20.0,
            accum_dt: 0.0,
            initialized: false,
            last_pos: [0.0; 3],
            last_rot: [0.0, 0.0, 0.0, 1.0],
            last_scale: [1.0; 3],
            last_anim: (0, 0.0, 0.0, 0.0, 0.0),
            last_sprite: (false, 0, 1, 10.0, false),
            last_material: ([1.0; 4], 0.0, 0.5, [0.0; 3]),
        }
    }
}

pub struct NetworkSession {
    connected: bool,
    room: String,
    signaling_url: String,
    inbox: Vec<ReplicationPacket>,
    outbox: Vec<ReplicationPacket>,
    #[cfg(target_os = "emscripten")]
    recv_scratch: Vec<u8>,
    #[cfg(not(target_os = "emscripten"))]
    native_outbound: Option<mpsc::SyncSender<String>>,
    #[cfg(not(target_os = "emscripten"))]
    native_inbox: Arc<Mutex<VecDeque<ReplicationPacket>>>,
    #[cfg(not(target_os = "emscripten"))]
    native_connected: Arc<AtomicBool>,
    #[cfg(not(target_os = "emscripten"))]
    native_peers: Arc<AtomicUsize>,
    tracked: HashMap<u32, NetObjectTrack>,
}

impl Default for NetworkSession {
    fn default() -> Self {
        Self::new()
    }
}

fn diff3(a: [f32; 3], b: [f32; 3], eps: f32) -> bool {
    (a[0] - b[0]).abs() > eps || (a[1] - b[1]).abs() > eps || (a[2] - b[2]).abs() > eps
}

fn diff4(a: [f32; 4], b: [f32; 4], eps: f32) -> bool {
    (a[0] - b[0]).abs() > eps
        || (a[1] - b[1]).abs() > eps
        || (a[2] - b[2]).abs() > eps
        || (a[3] - b[3]).abs() > eps
}

fn signaling_url_is_allowed(url: &str) -> bool {
    if url.starts_with("wss://") { return true; }
    ["ws://localhost", "ws://127.0.0.1", "ws://[::1]"].iter().any(|prefix| {
        url.strip_prefix(prefix).is_some_and(|tail| tail.is_empty() || matches!(tail.as_bytes().first(), Some(b'/' | b':' | b'?' | b'#')))
    })
}

impl NetworkSession {
    pub fn new() -> Self {
        Self {
            connected: false,
            room: "arena-01".into(),
            signaling_url: "ws://127.0.0.1:9090/ws".into(),
            inbox: Vec::new(),
            outbox: Vec::new(),
            #[cfg(target_os = "emscripten")]
            recv_scratch: vec![0u8; 4096],
            #[cfg(not(target_os = "emscripten"))]
            native_outbound: None,
            #[cfg(not(target_os = "emscripten"))]
            native_inbox: Arc::new(Mutex::new(VecDeque::new())),
            #[cfg(not(target_os = "emscripten"))]
            native_connected: Arc::new(AtomicBool::new(false)),
            #[cfg(not(target_os = "emscripten"))]
            native_peers: Arc::new(AtomicUsize::new(0)),
            tracked: HashMap::new(),
        }
    }

    pub fn push_incoming_packet(&mut self, packet: ReplicationPacket) {
        self.inbox.push(packet);
    }

    pub fn drain_outbox(&mut self) -> Vec<ReplicationPacket> {
        std::mem::take(&mut self.outbox)
    }

    pub fn room(&self) -> &str {
        &self.room
    }

    pub fn signaling_url(&self) -> &str {
        &self.signaling_url
    }

    /// Configures full or selective per-channel automatic replication on a scene slot.
    pub fn set_entity_sync(&mut self, slot: u32, mask: NetEmitMask, emit_hz: f32) {
        if !mask.any() {
            self.tracked.remove(&slot);
            return;
        }
        let entry = self.tracked.entry(slot).or_default();
        entry.mask = mask;
        entry.emit_hz = emit_hz.clamp(1.0, 120.0);
        entry.initialized = false;
    }

    #[allow(clippy::too_many_arguments)]
    pub fn set_entity_sync_flags(
        &mut self,
        slot: u32,
        pos: bool,
        rot: bool,
        scale: bool,
        vertex_anim: bool,
        sprite_anim: bool,
        material: bool,
        emit_hz: f32,
    ) {
        self.set_entity_sync(
            slot,
            NetEmitMask::from_flags(pos, rot, scale, vertex_anim, sprite_anim, material),
            emit_hz,
        );
    }

    pub fn set_entity_channel(
        &mut self,
        slot: u32,
        channel: NetEmitMask,
        enabled: bool,
        emit_hz: f32,
    ) {
        let cur = self.entity_sync_mask(slot);
        self.set_entity_sync(slot, cur.with(channel, enabled), emit_hz);
    }

    pub fn entity_sync_mask(&self, slot: u32) -> NetEmitMask {
        self.tracked
            .get(&slot)
            .map(|t| t.mask)
            .unwrap_or(NetEmitMask::NONE)
    }

    pub fn tracked_slots(&self) -> Vec<(u32, NetEmitMask)> {
        self.tracked.iter().map(|(&s, t)| (s, t.mask)).collect()
    }

    /// Emits dirty packets according to the object's `NetEmitMask` and target Hz rate.
    #[allow(clippy::too_many_arguments)]
    pub fn emit_tracked_deltas(
        &mut self,
        slot: u32,
        dt: f32,
        pos: [f32; 3],
        rot: [f32; 4],
        scale: [f32; 3],
        anim: Option<(u32, f32, f32, f32, f32)>,
        sprite: Option<(bool, u32, u32, f32, bool)>,
        material: Option<([f32; 4], f32, f32, [f32; 3])>,
    ) {
        let Some(track) = self.tracked.get_mut(&slot) else {
            return;
        };
        if !track.mask.any() {
            return;
        }
        track.accum_dt += dt;
        let interval = 1.0 / track.emit_hz.max(1.0);
        if track.initialized && track.accum_dt < interval {
            return;
        }
        track.accum_dt = 0.0;

        let first = !track.initialized;
        track.initialized = true;

        let want_pos = track.mask.contains(NetEmitMask::POSITION);
        let want_rot = track.mask.contains(NetEmitMask::ROTATION);
        let pos_changed = first || diff3(pos, track.last_pos, 1e-4);
        let rot_changed = first || diff4(rot, track.last_rot, 1e-4);

        let mut packets = Vec::new();
        if want_pos && want_rot {
            if pos_changed || rot_changed {
                packets.push(ReplicationPacket::TransformSnapshot {
                    entity_slot: slot,
                    pos,
                    rot,
                });
                track.last_pos = pos;
                track.last_rot = rot;
            }
        } else {
            if want_pos && pos_changed {
                packets.push(ReplicationPacket::PositionSync {
                    entity_slot: slot,
                    pos,
                });
                track.last_pos = pos;
            }
            if want_rot && rot_changed {
                packets.push(ReplicationPacket::RotationSync {
                    entity_slot: slot,
                    rot,
                });
                track.last_rot = rot;
            }
        }

        if track.mask.contains(NetEmitMask::SCALE) && (first || diff3(scale, track.last_scale, 1e-4))
        {
            packets.push(ReplicationPacket::ScaleSync {
                entity_slot: slot,
                scale,
            });
            track.last_scale = scale;
        }

        if track.mask.contains(NetEmitMask::VERTEX_ANIM) {
            if let Some(a) = anim {
                if first
                    || a.0 != track.last_anim.0
                    || (a.1 - track.last_anim.1).abs() > 1e-3
                    || (a.2 - track.last_anim.2).abs() > 1e-3
                    || (a.3 - track.last_anim.3).abs() > 1e-3
                    || (a.4 - track.last_anim.4).abs() > 1e-3
                {
                    packets.push(ReplicationPacket::VertexAnimSync {
                        entity_slot: slot,
                        mode: a.0,
                        speed: a.1,
                        amplitude: a.2,
                        frequency: a.3,
                        morph_weight: a.4,
                    });
                    track.last_anim = a;
                }
            }
        }

        if track.mask.contains(NetEmitMask::SPRITE_ANIM) {
            if let Some(s) = sprite {
                if first
                    || s.0 != track.last_sprite.0
                    || s.1 != track.last_sprite.1
                    || s.2 != track.last_sprite.2
                    || (s.3 - track.last_sprite.3).abs() > 1e-3
                    || s.4 != track.last_sprite.4
                {
                    packets.push(ReplicationPacket::SpriteAnimSync {
                        entity_slot: slot,
                        enabled: s.0,
                        start_frame: s.1,
                        frame_count: s.2,
                        fps: s.3,
                        flip_x: s.4,
                    });
                    track.last_sprite = s;
                }
            }
        }

        if track.mask.contains(NetEmitMask::MATERIAL) {
            if let Some(m) = material {
                if first
                    || diff4(m.0, track.last_material.0, 1e-3)
                    || (m.1 - track.last_material.1).abs() > 1e-3
                    || (m.2 - track.last_material.2).abs() > 1e-3
                    || diff3(m.3, track.last_material.3, 1e-3)
                {
                    packets.push(ReplicationPacket::MaterialSync {
                        entity_slot: slot,
                        base_color: m.0,
                        metallic: m.1,
                        roughness: m.2,
                        emissive: m.3,
                    });
                    track.last_material = m;
                }
            }
        }

        for pkt in packets {
            self.send_packet(&pkt);
        }
    }

    pub fn emit_position(&mut self, slot: u32, pos: [f32; 3]) {
        self.send_packet(&ReplicationPacket::PositionSync {
            entity_slot: slot,
            pos,
        });
    }

    pub fn emit_rotation(&mut self, slot: u32, rot: [f32; 4]) {
        self.send_packet(&ReplicationPacket::RotationSync {
            entity_slot: slot,
            rot,
        });
    }

    pub fn emit_scale(&mut self, slot: u32, scale: [f32; 3]) {
        self.send_packet(&ReplicationPacket::ScaleSync {
            entity_slot: slot,
            scale,
        });
    }

    pub fn emit_transform(&mut self, slot: u32, pos: [f32; 3], rot: [f32; 4]) {
        self.send_packet(&ReplicationPacket::TransformSnapshot {
            entity_slot: slot,
            pos,
            rot,
        });
    }

    pub fn emit_vertex_anim(
        &mut self,
        slot: u32,
        mode: u32,
        speed: f32,
        amplitude: f32,
        frequency: f32,
        morph_weight: f32,
    ) {
        self.send_packet(&ReplicationPacket::VertexAnimSync {
            entity_slot: slot,
            mode,
            speed,
            amplitude,
            frequency,
            morph_weight,
        });
    }

    pub fn emit_sprite_anim(
        &mut self,
        slot: u32,
        enabled: bool,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
    ) {
        self.send_packet(&ReplicationPacket::SpriteAnimSync {
            entity_slot: slot,
            enabled,
            start_frame,
            frame_count,
            fps,
            flip_x,
        });
    }

    pub fn emit_material(
        &mut self,
        slot: u32,
        base_color: [f32; 4],
        metallic: f32,
        roughness: f32,
        emissive: [f32; 3],
    ) {
        self.send_packet(&ReplicationPacket::MaterialSync {
            entity_slot: slot,
            base_color,
            metallic,
            roughness,
            emissive,
        });
    }
}


#[cfg(not(target_os = "emscripten"))]
fn spawn_native_socket(
    url: String,
    room: Option<String>,
    matchmaking: Option<(String, String, u16)>,
    inbox: Arc<Mutex<VecDeque<ReplicationPacket>>>,
    connected: Arc<AtomicBool>,
    peers: Arc<AtomicUsize>,
) -> mpsc::SyncSender<String> {
    let (out_tx, out_rx) = mpsc::sync_channel::<String>(1024);
    thread::spawn(move || {
        let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(error) => {
                log::error!("Voodoo network runtime failed: {}", error);
                return;
            }
        };
        let join = if let Some((queue, region, max_players)) = matchmaking {
            crate::protocol::SignalMessage::FindMatch { queue, region, max_players }
        } else {
            crate::protocol::SignalMessage::Join { room: room.unwrap_or_else(|| "arena-01".into()) }
        };
        let Ok(join_json) = serde_json::to_string(&join) else { return; };
        runtime.block_on(async move {
          let mut retry = std::time::Duration::from_millis(500);
          loop {
            let (socket, _) = match connect_async(url.as_str()).await {
                Ok(result) => { retry = std::time::Duration::from_millis(500); result },
                Err(error) => {
                    log::warn!("Voodoo WebSocket connection failed; retrying: {}", error);
                    tokio::time::sleep(retry).await;
                    retry = (retry * 2).min(std::time::Duration::from_secs(15));
                    continue;
                }
            };
            let (mut writer, mut reader) = socket.split();
            let version = serde_json::to_string(&crate::protocol::SignalMessage::ProtocolVersion { version: crate::protocol::PROTOCOL_VERSION }).unwrap();
            if writer.send(Message::Text(version.into())).await.is_err() { return; }
            if writer.send(Message::Text(join_json.clone().into())).await.is_err() { return; }

            let mut poll = tokio::time::interval(std::time::Duration::from_millis(4));
            loop {
                tokio::select! {
                    incoming = reader.next() => {
                        let Some(Ok(frame)) = incoming else { break; };
                        let text = match frame {
                            Message::Text(text) => text,
                            Message::Ping(payload) => {
                                if writer.send(Message::Pong(payload)).await.is_err() { break; }
                                continue;
                            }
                            Message::Pong(_) | Message::Binary(_) | Message::Frame(_) => continue,
                            Message::Close(_) => break,
                        };
                        let Ok(message) = serde_json::from_str::<crate::protocol::SignalMessage>(&text) else { continue; };
                        match message {
                            crate::protocol::SignalMessage::ProtocolVersion { version } if version != crate::protocol::PROTOCOL_VERSION => {
                                log::error!("Voodoo protocol version mismatch: server {}, client {}", version, crate::protocol::PROTOCOL_VERSION);
                                break;
                            }
                            crate::protocol::SignalMessage::Welcome { peers: current, .. }
                            | crate::protocol::SignalMessage::MatchFound { peers: current, .. } => {
                                peers.store(current.len(), Ordering::Relaxed);
                                connected.store(true, Ordering::Release);
                            }
                            crate::protocol::SignalMessage::PeerJoined { .. } => {
                                peers.fetch_add(1, Ordering::Relaxed);
                            }
                            crate::protocol::SignalMessage::PeerLeft { .. } => {
                                let _ = peers.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| Some(n.saturating_sub(1)));
                            }
                            crate::protocol::SignalMessage::Packet { packet } => {
                                if let Ok(mut queue) = inbox.lock() {
                                    if queue.len() < 4096 { queue.push_back(packet); }
                                }
                            }
                            crate::protocol::SignalMessage::Error { message } => {
                                log::warn!("Voodoo multiplayer server: {}", message);
                            }
                            _ => {}
                        }
                    }
                    _ = poll.tick() => {
                        loop {
                            let json = match out_rx.try_recv() {
                                Ok(json) => json,
                                Err(mpsc::TryRecvError::Empty) => break,
                                Err(mpsc::TryRecvError::Disconnected) => {
                                    connected.store(false, Ordering::Release);
                                    return;
                                }
                            };
                            if writer.send(Message::Text(json.into())).await.is_err() {
                                connected.store(false, Ordering::Release);
                                break;
                            }
                        }
                    }
                }
            }
            connected.store(false, Ordering::Release);
            peers.store(0, Ordering::Relaxed);
            tokio::time::sleep(retry).await;
            retry = (retry * 2).min(std::time::Duration::from_secs(15));
          }
        });
    });
    out_tx
}

impl NetworkSession {
    /// Connects to the server and asks it to place this client into a compatible room.
    pub fn connect_matchmaking(&mut self, server_url: &str, queue: &str, region: &str, max_players: u16) {
        if !signaling_url_is_allowed(server_url) { log::error!("Signaling URL must use wss:// outside localhost"); return; }
        self.signaling_url = server_url.to_string();
        self.room.clear();
        self.connected = false;
        #[cfg(target_os = "emscripten")]
        if let (Ok(url), Ok(q), Ok(r)) = (
            std::ffi::CString::new(server_url),
            std::ffi::CString::new(queue),
            std::ffi::CString::new(region),
        ) {
            unsafe { voodoo_rtc_matchmake(url.as_ptr(), q.as_ptr(), r.as_ptr(), max_players as u32) };
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            self.native_connected.store(false, Ordering::Release);
            self.native_peers.store(0, Ordering::Relaxed);
            self.native_outbound = Some(spawn_native_socket(
                server_url.to_string(), None,
                Some((queue.to_string(), region.to_string(), max_players.max(2))),
                Arc::clone(&self.native_inbox), Arc::clone(&self.native_connected),
                Arc::clone(&self.native_peers),
            ));
        }
    }
}

impl NetTransport for NetworkSession {
    fn connect(&mut self, signaling_url: &str, room: &str) {
        if !signaling_url_is_allowed(signaling_url) { log::error!("Signaling URL must use wss:// outside localhost"); return; }
        self.signaling_url = signaling_url.to_string();
        self.room = room.to_string();
        self.connected = false;
        #[cfg(target_os = "emscripten")]
        if let (Ok(u), Ok(r)) = (
            std::ffi::CString::new(signaling_url),
            std::ffi::CString::new(room),
        ) {
            unsafe { voodoo_rtc_connect(u.as_ptr(), r.as_ptr()) };
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            self.native_connected.store(false, Ordering::Release);
            self.native_peers.store(0, Ordering::Relaxed);
            self.native_outbound = Some(spawn_native_socket(
                signaling_url.to_string(), Some(room.to_string()), None,
                Arc::clone(&self.native_inbox), Arc::clone(&self.native_connected),
                Arc::clone(&self.native_peers),
            ));
        }
    }

    fn send_packet(&mut self, packet: &ReplicationPacket) {
        #[cfg(target_os = "emscripten")]
        {
            if let Ok(bytes) = serde_json::to_vec(packet) {
                unsafe { voodoo_rtc_broadcast(bytes.as_ptr(), bytes.len() as u32) };
            }
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            if !self.native_connected.load(Ordering::Acquire) { return; }
            if let (Some(tx), Ok(json)) = (&self.native_outbound, serde_json::to_string(
                &crate::protocol::SignalMessage::Packet { packet: packet.clone() }
            )) {
                if json.len() <= crate::protocol::MAX_PACKET_BYTES { let _ = tx.try_send(json); }
            }
        }
    }

    fn poll_packets(&mut self) -> Vec<ReplicationPacket> {
        #[cfg(target_os = "emscripten")]
        {
            loop {
                let n = unsafe {
                    voodoo_rtc_poll_packet(self.recv_scratch.as_mut_ptr(), self.recv_scratch.len() as u32)
                };
                if n == 0 { break; }
                if n < 0 {
                    let needed = (-n) as usize;
                    if needed > 1024 * 1024 { break; }
                    self.recv_scratch.resize(needed, 0);
                    continue;
                }
                if let Ok(pkt) = serde_json::from_slice::<ReplicationPacket>(&self.recv_scratch[..n as usize]) {
                    self.inbox.push(pkt);
                }
            }
            std::mem::take(&mut self.inbox)
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            let mut packets = std::mem::take(&mut self.inbox);
            if let Ok(mut queue) = self.native_inbox.lock() {
                packets.extend(queue.drain(..));
            }
            packets
        }
    }

    fn connected_peers(&self) -> usize {
        #[cfg(target_os = "emscripten")]
        { unsafe { voodoo_rtc_peer_count().max(0) as usize } }
        #[cfg(not(target_os = "emscripten"))]
        { self.native_peers.load(Ordering::Relaxed) }
    }

    fn is_connected(&self) -> bool {
        #[cfg(target_os = "emscripten")]
        { unsafe { voodoo_rtc_is_connected() != 0 } }
        #[cfg(not(target_os = "emscripten"))]
        { self.native_connected.load(Ordering::Acquire) }
    }
}
