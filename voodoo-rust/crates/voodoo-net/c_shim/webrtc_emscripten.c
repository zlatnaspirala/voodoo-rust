#ifdef __EMSCRIPTEN__
#include <emscripten/emscripten.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

EM_JS(void, voodoo_js_rtc_connect, (const char* url_ptr, const char* room_ptr), {
    const url = UTF8ToString(url_ptr);
    const room = UTF8ToString(room_ptr);
    if (window.__voodooRtc) {
        try { window.__voodooRtc.ws.close(); } catch (_) {}
    }
    const ws = new WebSocket(url);
    const peers = new Map();
    const peerIds = new Set();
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

    ws.onopen = () => {
        if (room.startsWith("__MATCHMAKE__|")) {
            const parts = room.split("|");
            ws.send(JSON.stringify({ FindMatch: {
                queue: parts[1] || "default",
                region: parts[2] || "global",
                max_players: Number(parts[3]) || 2
            }}));
        } else {
            ws.send(JSON.stringify({ Join: { room } }));
        }
    };
    ws.onmessage = async (ev) => {
        const msg = JSON.parse(ev.data);
        if (msg.Welcome) {
            myId = msg.Welcome.peer_id;
            if (window.__voodooRtc) window.__voodooRtc.myId = myId;
            for (const id of (msg.Welcome.peers || [])) peerIds.add(id);
        }
        else if (msg.MatchFound) {
            for (const id of (msg.MatchFound.peers || [])) peerIds.add(id);
        }
        else if (msg.QueueStatus) {
            if (window.__voodooRtc) window.__voodooRtc.queuePosition = msg.QueueStatus.position;
        }
        else if (msg.Packet) {
            const bytes = new TextEncoder().encode(JSON.stringify(msg.Packet.packet));
            inbox.push(bytes);
        }
        else if (msg.PeerJoined) {
            peerIds.add(msg.PeerJoined.peer_id);
            makePeer(msg.PeerJoined.peer_id, true);
        }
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
            peerIds.delete(msg.PeerLeft.peer_id);
            const pc = peers.get(msg.PeerLeft.peer_id);
            if (pc) {
                try { pc.close(); } catch (_) {}
                peers.delete(msg.PeerLeft.peer_id);
            }
        }
    };
    window.__voodooRtc = { ws, peers, peerIds, inbox, myId, queuePosition: 0 };
});

EM_JS(void, voodoo_js_rtc_broadcast, (const uint8_t* ptr, uint32_t len), {
    if (!window.__voodooRtc) return;
    const payload = HEAPU8.slice(ptr, ptr + len);
    const rtc = window.__voodooRtc;
    if (rtc.ws.readyState !== WebSocket.OPEN) return;
    try {
        const packet = JSON.parse(new TextDecoder().decode(payload));
        rtc.ws.send(JSON.stringify({ Packet: { packet } }));
    } catch (_) {}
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
    return window.__voodooRtc ? window.__voodooRtc.peerIds.size : 0;
});

EM_JS(int32_t, voodoo_js_rtc_is_connected, (), {
    if (!window.__voodooRtc || window.__voodooRtc.ws.readyState !== WebSocket.OPEN) return 0;
    return window.__voodooRtc.myId !== "" || window.__voodooRtc.queuePosition > 0 ? 1 : 0;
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

int32_t voodoo_rtc_is_connected(void) {
    return voodoo_js_rtc_is_connected();
}

void voodoo_rtc_matchmake(const char* url, const char* queue, const char* region, uint32_t max_players) {
    char room[512];
    snprintf(room, sizeof(room), "__MATCHMAKE__|%s|%s|%u", queue, region, max_players);
    voodoo_js_rtc_connect(url, room);
}

extern void voodoo_http_complete(uintptr_t request_id, int status, const char *body, int success);

EM_JS(void, voodoo_emscripten_http_fetch,
      (const char *method_ptr,
       const char *url_ptr,
       const char *body_ptr,
       const char *content_type_ptr,
       uintptr_t request_id,
       unsigned int timeout_ms), {
    const method = UTF8ToString(method_ptr);
    const url = UTF8ToString(url_ptr);
    const body = UTF8ToString(body_ptr);
    const contentType = UTF8ToString(content_type_ptr);

    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), timeout_ms);
    const options = {
        method: method,
        headers: {},
        signal: controller.signal
    };

    if (contentType.length > 0 && method !== "GET" && method !== "HEAD") {
        options.headers["Content-Type"] = contentType;
    }
    if (method !== "GET" && method !== "HEAD") {
        options.body = body;
    }

    const complete = (status, message, success) => {
        const size = lengthBytesUTF8(message) + 1;
        const messagePtr = _malloc(size);
        if (!messagePtr) {
            _voodoo_http_complete_from_js(request_id, status, 0, success ? 1 : 0);
            return;
        }
        stringToUTF8(message, messagePtr, size);
        _voodoo_http_complete_from_js(request_id, status, messagePtr, success ? 1 : 0);
        _free(messagePtr);
    };

    Promise.resolve()
        .then(() => fetch(url, options))
        .then(async response => {
            const text = await response.text();
            complete(response.status, text, response.ok);
        })
        .catch(error => {
            const message = error && error.name === "AbortError"
                ? "HTTP request timed out after " + timeout_ms + " ms"
                : String(error);
            complete(0, message, false);
        })
        .finally(() => clearTimeout(timeout));
});

EMSCRIPTEN_KEEPALIVE
void voodoo_http_complete_from_js(uintptr_t request_id, int status,
                                  const char *body, int success) {
    voodoo_http_complete(request_id, status, body, success);
}
#endif
