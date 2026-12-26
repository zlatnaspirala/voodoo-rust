/* Browser media provider for Voodoo runtime.
 *
 * Permission is requested only from an explicit user gesture via startWebcam().
 * Frames are copied into a reusable canvas and exposed as tightly packed RGBA8 data.
 * The Rust runtime owns source IDs/status; this bridge owns DOM media tracks/elements.
 */
(function () {
  "use strict";

  const sources = new Map();

  function wasmHeapU8() {
    if (typeof HEAPU8 !== "undefined") return HEAPU8;
    if (window.Module && Module.HEAPU8) return Module.HEAPU8;
    throw new Error("Emscripten HEAPU8 is not exported to the video bridge");
  }

  function getSource(id) {
    const source = sources.get(String(id));
    if (!source) throw new Error("Unknown video source: " + id);
    return source;
  }

  async function startWebcam(id, constraints, options) {
    const key = String(id);
    stop(key);
    if (!navigator.mediaDevices || !navigator.mediaDevices.getUserMedia) {
      throw new Error("Camera capture is unavailable in this browser or insecure context");
    }
    const media = await navigator.mediaDevices.getUserMedia({
      audio: false,
      video: Object.assign({ width: { ideal: 1280 }, height: { ideal: 720 } }, constraints || {})
    });
    const video = document.createElement("video");
    video.muted = !options || options.muted !== false;
    video.playsInline = true;
    video.autoplay = true;
    video.loop = !!(options && options.loop);
    video.srcObject = media;
    const canvas = document.createElement("canvas");
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) {
      media.getTracks().forEach(track => track.stop());
      throw new Error("Could not create webcam frame context");
    }
    const source = { media, video, canvas, context, sequence: 0, lastFrame: null };
    sources.set(key, source);
    try {
      await video.play();
    } catch (error) {
      stop(key);
      throw error;
    }
    return { width: video.videoWidth, height: video.videoHeight };
  }

  async function startFileBytes(id, bytes, assetPath, options) {
    const key = String(id);
    stop(key);
    const normalized = String(assetPath).replace(/^\\/+/, "");
    const extension = normalized.split(".").pop().toLowerCase();
    const mime = ({
      mp4: "video/mp4", webm: "video/webm", ogv: "video/ogg",
      ogg: "video/ogg", mov: "video/quicktime", m4v: "video/mp4"
    })[extension] || "application/octet-stream";
    const objectUrl = URL.createObjectURL(new Blob([bytes], { type: mime }));
    const video = document.createElement("video");
    video.muted = !options || options.muted !== false;
    video.playsInline = true;
    video.autoplay = true;
    video.loop = !options || options.loop !== false;
    video.src = objectUrl;
    const canvas = document.createElement("canvas");
    const context = canvas.getContext("2d", { willReadFrequently: true });
    if (!context) {
      URL.revokeObjectURL(objectUrl);
      throw new Error("Could not create video frame context");
    }
    const source = { media: null, video, canvas, context, sequence: 0,
      lastFrame: null, lastTime: -1, objectUrl };
    sources.set(key, source);
    try {
      await video.play();
    } catch (error) {
      stop(key);
      throw error;
    }
    return { width: video.videoWidth, height: video.videoHeight };
  }

  async function startFile(id, assetPath, options) {
    const normalized = String(assetPath).replace(/^\\/+/, "");
    if (normalized.split("/").some(part => !part || part === "." || part === "..")) {
      throw new Error("Invalid video asset path");
    }
    if (typeof FS === "undefined" || typeof FS.readFile !== "function") {
      throw new Error("Runtime asset filesystem is unavailable");
    }
    return startFileBytes(id, FS.readFile("/assets/" + normalized), normalized, options);
  }

  function startFileFromWasm(id, bytesPtr, byteLength, assetPath, options) {
    const heap = wasmHeapU8();
    const bytes = heap.slice(bytesPtr, bytesPtr + byteLength);
    return startFileBytes(id, bytes, assetPath, options);
  }

  const pendingWebcams = new Map();
  function queueWebcam(id, constraints, options) {
    pendingWebcams.set(String(id), { constraints: constraints || {}, options: options || {} });
  }

  function startPendingWebcams() {
    for (const [id, pending] of pendingWebcams) {
      if (sources.has(id)) continue;
      startWebcam(id, pending.constraints, pending.options).catch(error => {
        console.warn("Video webcam could not start:", error);
      });
    }
    pendingWebcams.clear();
  }

  function consumeFrame(id) {
    const source = getSource(id);
    const video = source.video;
    if (video.readyState < HTMLMediaElement.HAVE_CURRENT_DATA ||
        !video.videoWidth || !video.videoHeight) return null;
    if (source.lastFrame && source.lastTime === video.currentTime) return source.lastFrame;
    const width = video.videoWidth;
    const height = video.videoHeight;
    if (source.canvas.width !== width || source.canvas.height !== height) {
      source.canvas.width = width;
      source.canvas.height = height;
    }
    source.context.drawImage(video, 0, 0, width, height);
    const pixels = source.context.getImageData(0, 0, width, height);
    source.sequence += 1;
    source.lastTime = video.currentTime;
    source.lastFrame = {
      width,
      height,
      sequence: source.sequence,
      rgba8: pixels.data
    };
    return source.lastFrame;
  }

  function stop(id) {
    const key = String(id);
    const source = sources.get(key);
    if (!source) return false;
    source.video.pause();
    source.video.srcObject = null;
    if (source.media) source.media.getTracks().forEach(track => track.stop());
    source.video.removeAttribute("src");
    source.video.load();
    source.canvas.width = 1;
    source.canvas.height = 1;
    if (source.objectUrl) URL.revokeObjectURL(source.objectUrl);
    sources.delete(key);
    return true;
  }

  function copyFrameToWasm(id, headerPtr, pixelsPtr, capacity) {
    if (!sources.has(String(id))) return 0;
    const frame = consumeFrame(id);
    if (!frame) return 0;
    const required = frame.rgba8.byteLength;
    const heap = wasmHeapU8();
    const header = new Uint32Array(heap.buffer, headerPtr, 5);
    header[0] = frame.width;
    header[1] = frame.height;
    header[2] = frame.sequence >>> 0;
    header[3] = Math.floor(frame.sequence / 0x100000000) >>> 0;
    header[4] = required;
    if (capacity < required) return -required;
    heap.set(frame.rgba8, pixelsPtr);
    return required;
  }

  function stopAll() {
    Array.from(sources.keys()).forEach(stop);
    pendingWebcams.clear();
  }

  window.VoodooVideoBridge = Object.freeze({
    startWebcam, startFile, startFileFromWasm, queueWebcam, startPendingWebcams,
    consumeFrame, copyFrameToWasm, stop, stopAll
  });
  window.addEventListener("pointerdown", startPendingWebcams, { once: true, capture: true });
  window.addEventListener("pagehide", stopAll);
})();
