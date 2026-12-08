#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#include <stdint.h>

EM_JS(void, voodoo_js_rtc_connect, (const char* url_ptr, const char* room_ptr), {
    const url = UTF8ToString(url_ptr);
    const room = UTF8ToString(room_ptr);
    if (window.__voodooRtc) {
        try { window.__voodooRtc.ws.close(); } catch (_) {}
    }
    const ws = new WebSocket(url);
    const peers = new Map();
    const inbox = [];
    let myId = "";

    const makePeer = (peerId, initiator) => {
        const pc = new RTCPeerConnection({ iceServers: [{ urls: "stun:stun.l.google.com:19302" }] });
        pc.__dcs = [];
        const setupDc = (dc) => {
            dc.binaryType = "arraybuffer";
            dc.onmessage = (ev) => {
                inbox.push(new Uint8Array(ev.data));
            };
            pc.__dcs.push(dc);
        };
        if (initiator) {
            const dc = pc.createDataChannel("voodoo-state", { ordered: false, maxRetransmits: 0 });
            setupDc(dc);
        } else {
            pc.ondatachannel = (ev) => setupDc(ev.channel);
        }
        pc.onicecandidate = (ev) => {
            if (ev.candidate && ws.readyState === 1) {
                ws.send(JSON.stringify({ IceCandidate: { to: peerId, candidate: JSON.stringify(ev.candidate) } }));
            }
        };
        peers.set(peerId, pc);
        if (initiator) {
            pc.createOffer().then(offer => pc.setLocalDescription(offer).then(() => {
                ws.send(JSON.stringify({ Offer: { to: peerId, sdp: offer.sdp } }));
            }));
        }
        return pc;
    };

    ws.onopen = () => ws.send(JSON.stringify({ Join: { room } }));
    ws.onmessage = async (ev) => {
        const msg = JSON.parse(ev.data);
        if (msg.Welcome) { myId = msg.Welcome.peer_id; }
        else if (msg.PeerJoined) { makePeer(msg.PeerJoined.peer_id, true); }
        else if (msg.Offer) {
            const pc = peers.get(msg.Offer.from) || makePeer(msg.Offer.from, false);
            await pc.setRemoteDescription({ type: "offer", sdp: msg.Offer.sdp });
            const ans = await pc.createAnswer();
            await pc.setLocalDescription(ans);
            ws.send(JSON.stringify({ Answer: { to: msg.Offer.from, sdp: ans.sdp } }));
        } else if (msg.Answer) {
            const pc = peers.get(msg.Answer.from);
            if (pc) await pc.setRemoteDescription({ type: "answer", sdp: msg.Answer.sdp });
        } else if (msg.IceCandidate) {
            const pc = peers.get(msg.IceCandidate.from);
            if (pc) await pc.addIceCandidate(JSON.parse(msg.IceCandidate.candidate));
        } else if (msg.PeerLeft) {
            const pc = peers.get(msg.PeerLeft.peer_id);
            if (pc) {
                try { pc.close(); } catch (_) {}
                peers.delete(msg.PeerLeft.peer_id);
            }
        }
    };
    window.__voodooRtc = { ws, peers, inbox, myId };
});

EM_JS(void, voodoo_js_rtc_broadcast, (const uint8_t* ptr, uint32_t len), {
    if (!window.__voodooRtc) return;
    const payload = HEAPU8.slice(ptr, ptr + len);
    for (const pc of window.__voodooRtc.peers.values()) {
        for (const ch of (pc.__dcs || [])) {
            if (ch.readyState === "open") ch.send(payload);
        }
    }
});

EM_JS(int32_t, voodoo_js_rtc_poll_packet, (uint8_t* out_ptr, uint32_t max_len), {
    if (!window.__voodooRtc || window.__voodooRtc.inbox.length === 0) return 0;
    const pkt = window.__voodooRtc.inbox[0];
    if (pkt.byteLength > max_len) {
        return -(pkt.byteLength | 0);
    }
    window.__voodooRtc.inbox.shift();
    HEAPU8.set(pkt, out_ptr);
    return pkt.byteLength | 0;
});

EM_JS(int32_t, voodoo_js_rtc_peer_count, (), {
    return window.__voodooRtc ? window.__voodooRtc.peers.size : 0;
});

void voodoo_rtc_connect(const char* url, const char* room) {
    voodoo_js_rtc_connect(url, room);
}

void voodoo_rtc_broadcast(const uint8_t* data, uint32_t len) {
    voodoo_js_rtc_broadcast(data, len);
}

int32_t voodoo_rtc_poll_packet(uint8_t* out_ptr, uint32_t max_len) {
    return voodoo_js_rtc_poll_packet(out_ptr, max_len);
}

int32_t voodoo_rtc_peer_count(void) {
    return voodoo_js_rtc_peer_count();
}
#endif
