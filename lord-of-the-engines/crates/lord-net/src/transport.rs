use crate::protocol::ReplicationPacket;

pub trait NetTransport: Send + Sync {
    fn connect(&mut self, signaling_url: &str, room: &str);
    fn send_packet(&mut self, packet: &ReplicationPacket);
    fn poll_packets(&mut self) -> Vec<ReplicationPacket>;
    fn connected_peers(&self) -> usize;
    fn is_connected(&self) -> bool;
}

#[cfg(target_os = "emscripten")]
unsafe extern "C" {
    fn lord_rtc_connect(url: *const std::ffi::c_char, room: *const std::ffi::c_char);
    fn lord_rtc_broadcast(data: *const u8, len: u32);
    fn lord_rtc_peer_count() -> i32;
}

pub struct NetworkSession {
    connected: bool,
    room: String,
    signaling_url: String,
    outbox: Vec<ReplicationPacket>,
}

impl Default for NetworkSession {
    fn default() -> Self {
        Self::new()
    }
}

impl NetworkSession {
    pub fn new() -> Self {
        Self {
            connected: false,
            room: "arena-01".into(),
            signaling_url: "ws://127.0.0.1:9090/ws".into(),
            outbox: Vec::new(),
        }
    }

    pub fn room(&self) -> &str {
        &self.room
    }

    pub fn signaling_url(&self) -> &str {
        &self.signaling_url
    }
}

impl NetTransport for NetworkSession {
    fn connect(&mut self, signaling_url: &str, room: &str) {
        self.signaling_url = signaling_url.to_string();
        self.room = room.to_string();
        self.connected = true;

        #[cfg(target_os = "emscripten")]
        if let (Ok(u), Ok(r)) = (
            std::ffi::CString::new(signaling_url),
            std::ffi::CString::new(room),
        ) {
            unsafe { lord_rtc_connect(u.as_ptr(), r.as_ptr()) };
        }
    }

    fn send_packet(&mut self, packet: &ReplicationPacket) {
        if !self.connected {
            return;
        }
        #[cfg(target_os = "emscripten")]
        if let Ok(bytes) = serde_json::to_vec(packet) {
            unsafe { lord_rtc_broadcast(bytes.as_ptr(), bytes.len() as u32) };
            return;
        }
        self.outbox.push(packet.clone());
    }

    fn poll_packets(&mut self) -> Vec<ReplicationPacket> {
        std::mem::take(&mut self.outbox)
    }

    fn connected_peers(&self) -> usize {
        #[cfg(target_os = "emscripten")]
        {
            unsafe { lord_rtc_peer_count().max(0) as usize }
        }
        #[cfg(not(target_os = "emscripten"))]
        {
            usize::from(self.connected)
        }
    }

    fn is_connected(&self) -> bool {
        self.connected
    }
}
