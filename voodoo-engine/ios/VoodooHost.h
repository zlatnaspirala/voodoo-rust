#pragma once

#ifdef __cplusplus
extern "C" {
#endif

/// Entry point exported by `libvoodoo_editor.a` (`staticlib`) for iOS targets.
/// Starts the `winit` UIKit event loop, Metal `wgpu` surface, Jolt physics, and `egui` canvas.
void voodoo_ios_main(void);

#ifdef __cplusplus
}
#endif
