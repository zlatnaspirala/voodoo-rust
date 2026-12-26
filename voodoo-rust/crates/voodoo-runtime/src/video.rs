//! Runtime-owned video source lifecycle shared by browser, native and render-target providers.
//!
//! Decoders and platform media objects live in provider adapters. This module only owns
//! stable source identity, lifecycle state and the latest CPU frame handed to the renderer.

use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct VideoSourceId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoSourceKind {
    File,
    Webcam,
    CameraRenderTarget,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VideoSourceStatus {
    Created,
    PermissionPending,
    Loading,
    Ready,
    Playing,
    Paused,
    Stopped,
    PermissionDenied,
    Unavailable,
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct VideoSourceDescriptor {
    pub kind: VideoSourceKind,
    pub label: String,
}

#[derive(Debug, Clone)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    /// Tightly packed, top-to-bottom RGBA8 pixels.
    pub rgba8: Vec<u8>,
    pub sequence: u64,
}

impl VideoFrame {
    pub fn is_valid(&self) -> bool {
        self.width > 0
            && self.height > 0
            && self.rgba8.len() == self.width as usize * self.height as usize * 4
    }
}

#[derive(Debug, Clone)]
pub struct VideoSourceSnapshot {
    pub id: VideoSourceId,
    pub descriptor: VideoSourceDescriptor,
    pub status: VideoSourceStatus,
    pub width: u32,
    pub height: u32,
    pub latest_sequence: u64,
}

struct VideoSource {
    descriptor: VideoSourceDescriptor,
    status: VideoSourceStatus,
    latest_frame: Option<VideoFrame>,
    last_consumed_sequence: u64,
}

#[derive(Default)]
pub struct VideoSourceRegistry {
    next_id: u64,
    sources: BTreeMap<VideoSourceId, VideoSource>,
}

impl VideoSourceRegistry {
    pub fn create(&mut self, descriptor: VideoSourceDescriptor) -> VideoSourceId {
        self.next_id = self.next_id.wrapping_add(1).max(1);
        let id = VideoSourceId(self.next_id);
        self.sources.insert(id, VideoSource {
            descriptor,
            status: VideoSourceStatus::Created,
            latest_frame: None,
            last_consumed_sequence: 0,
        });
        id
    }

    pub fn set_status(&mut self, id: VideoSourceId, status: VideoSourceStatus) -> bool {
        let Some(source) = self.sources.get_mut(&id) else { return false; };
        source.status = status;
        true
    }

    /// Providers publish only complete RGBA frames. Invalid frames never replace a good frame.
    pub fn publish_frame(&mut self, id: VideoSourceId, frame: VideoFrame) -> bool {
        if !frame.is_valid() { return false; }
        let Some(source) = self.sources.get_mut(&id) else { return false; };
        if source.latest_frame.as_ref().is_some_and(|old| frame.sequence <= old.sequence) {
            return false;
        }
        source.status = VideoSourceStatus::Playing;
        source.latest_frame = Some(frame);
        true
    }

    /// Borrows the latest published frame without consuming it. Each material/texture
    /// consumer tracks its own uploaded sequence, so one consumer cannot starve another.
    pub fn latest_frame(&self, id: VideoSourceId) -> Option<&VideoFrame> {
        self.sources.get(&id)?.latest_frame.as_ref()
    }

    /// Legacy single-consumer helper. New renderer integrations should use latest_frame()
    /// and keep a per-consumer sequence cursor instead.
    pub fn take_latest_frame(&mut self, id: VideoSourceId) -> Option<VideoFrame> {
        let source = self.sources.get_mut(&id)?;
        let frame = source.latest_frame.as_ref()?;
        if frame.sequence <= source.last_consumed_sequence { return None; }
        source.last_consumed_sequence = frame.sequence;
        Some(frame.clone())
    }

    pub fn snapshot(&self, id: VideoSourceId) -> Option<VideoSourceSnapshot> {
        let source = self.sources.get(&id)?;
        let frame = source.latest_frame.as_ref();
        Some(VideoSourceSnapshot {
            id,
            descriptor: source.descriptor.clone(),
            status: source.status.clone(),
            width: frame.map_or(0, |f| f.width),
            height: frame.map_or(0, |f| f.height),
            latest_sequence: frame.map_or(0, |f| f.sequence),
        })
    }

    /// Removes the source record. The platform provider must stop/release its media resource
    /// before or immediately after this call.
    pub fn remove(&mut self, id: VideoSourceId) -> bool {
        self.sources.remove(&id).is_some()
    }

    pub fn len(&self) -> usize { self.sources.len() }
    pub fn is_empty(&self) -> bool { self.sources.is_empty() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn descriptor() -> VideoSourceDescriptor {
        VideoSourceDescriptor { kind: VideoSourceKind::Webcam, label: "Test camera".into() }
    }

    #[test]
    fn source_lifecycle_and_frame_sequence_are_stable() {
        let mut registry = VideoSourceRegistry::default();
        let id = registry.create(descriptor());
        assert_eq!(registry.snapshot(id).unwrap().status, VideoSourceStatus::Created);
        assert!(registry.set_status(id, VideoSourceStatus::PermissionPending));
        assert!(registry.publish_frame(id, VideoFrame {
            width: 1, height: 1, rgba8: vec![1, 2, 3, 4], sequence: 1,
        }));
        // Multiple independent consumers can observe the same frame without consuming it.
        let first_consumer_sequence = registry.latest_frame(id).unwrap().sequence;
        let second_consumer_sequence = registry.latest_frame(id).unwrap().sequence;
        assert_eq!(first_consumer_sequence, 1);
        assert_eq!(second_consumer_sequence, 1);
        assert!(registry.take_latest_frame(id).is_some());
        assert!(registry.take_latest_frame(id).is_none());
        assert_eq!(registry.latest_frame(id).unwrap().sequence, 1);
        assert!(!registry.publish_frame(id, VideoFrame {
            width: 1, height: 1, rgba8: vec![5, 6, 7, 8], sequence: 1,
        }));
        assert!(registry.remove(id));
        assert!(registry.snapshot(id).is_none());
    }

    #[test]
    fn malformed_frame_does_not_replace_source_state() {
        let mut registry = VideoSourceRegistry::default();
        let id = registry.create(descriptor());
        assert!(!registry.publish_frame(id, VideoFrame {
            width: 2, height: 2, rgba8: vec![0; 4], sequence: 1,
        }));
        assert_eq!(registry.snapshot(id).unwrap().status, VideoSourceStatus::Created);
    }
}
