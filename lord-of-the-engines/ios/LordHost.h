#pragma once

#ifdef __cplusplus
extern "C" {
#endif

/// Entry point exported by `liblord_editor.a` (`staticlib`) for iOS targets.
/// Starts the `winit` UIKit event loop, Metal `wgpu` surface, Jolt physics, and `egui` canvas.
void lord_ios_main(void);

#ifdef __cplusplus
}
#endif
