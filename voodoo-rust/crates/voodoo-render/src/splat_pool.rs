use bytemuck::{Pod, Zeroable, cast_slice};
use glam::{Mat4, Vec3};
use voodoo_core::{BoundingSphere, Frustum, GaussianSplat, Scene, SplatId};
use voodoo_rhi::*;

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuSplatInstance {
    pub model: [[f32; 4]; 4],
    /// x = splat_scale, y = opacity_scale, z/w = pad
    pub params: [f32; 4],
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct GpuSortedSplatRef {
    pub splat_idx: u32,
    pub instance_idx: u32,
}

#[derive(Debug, Clone, Copy, Pod, Zeroable, Default)]
#[repr(C)]
pub struct CompatSplatVertex {
    pub pos_opacity: [f32; 4],
    pub scale_corner_x: [f32; 4],
    pub rot_xyzw: [f32; 4],
    pub color_corner_y: [f32; 4],
}

#[derive(Debug, Clone, Copy)]
pub struct SplatCloudRange {
    pub first_splat: u32,
    pub splat_count: u32,
    pub bounds: BoundingSphere,
}

#[derive(Clone, Copy)]
struct SortEntry {
    depth_key: u32,
    splat_idx: u32,
    instance_idx: u32,
}

pub const COMPAT_MAX_SPLATS: usize = 65_536;

/// Pool storing all 3D Gaussian Splat / point-cloud datasets and zero-alloc O(N) radix depth sorting.
pub struct SplatPool {
    pub ranges: Vec<SplatCloudRange>,
    cpu_splats: Vec<GaussianSplat>,
    dirty_splat_offset: usize,

    pub splats_buf: BufferHandle,
    splats_capacity: usize,
    pub instances_buf: BufferHandle,
    instances_capacity: usize,
    pub sorted_refs_buf: BufferHandle,
    sorted_refs_capacity: usize,

    // Scratch buffers reused every frame (zero heap allocations in hot path)
    gpu_instances_scratch: Vec<GpuSplatInstance>,
    sort_a: Vec<SortEntry>,
    sort_b: Vec<SortEntry>,
    sorted_refs_scratch: Vec<GpuSortedSplatRef>,
    radix_counts: [u32; 2048],

    // Cached view matrix/count to skip redundant sorting when camera & scene are static
    last_visible_count: u32,
}

impl SplatPool {
    pub fn new(rhi: &mut dyn RhiDevice, storage_supported: bool) -> Self {
        let init_splats = if storage_supported { 4096 } else { 16 };
        let init_instances = 64;
        let init_refs = if storage_supported { 4096 } else { 16 };

        let usage = if storage_supported {
            BufferUsage::STORAGE | BufferUsage::COPY_DST
        } else {
            BufferUsage::UNIFORM | BufferUsage::COPY_DST
        };

        let splats_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "SplatPoolCloudBuf",
                size: (init_splats * std::mem::size_of::<GaussianSplat>()) as u64,
                usage,
            },
            None,
        );
        let instances_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "SplatPoolInstancesBuf",
                size: (init_instances * std::mem::size_of::<GpuSplatInstance>()) as u64,
                usage,
            },
            None,
        );
        let sorted_refs_buf = rhi.create_buffer(
            &BufferDescriptor {
                label: "SplatPoolSortedRefsBuf",
                size: (init_refs * std::mem::size_of::<GpuSortedSplatRef>()) as u64,
                usage,
            },
            None,
        );

        Self {
            ranges: Vec::new(),
            cpu_splats: Vec::new(),
            dirty_splat_offset: 0,
            splats_buf,
            splats_capacity: init_splats,
            instances_buf,
            instances_capacity: init_instances,
            sorted_refs_buf,
            sorted_refs_capacity: init_refs,
            gpu_instances_scratch: Vec::with_capacity(64),
            sort_a: Vec::new(),
            sort_b: Vec::new(),
            sorted_refs_scratch: Vec::new(),
            radix_counts: [0; 2048],
            last_visible_count: 0,
        }
    }

    pub fn push_cloud(&mut self, splats: &[GaussianSplat], bounds: BoundingSphere) -> SplatId {
        let id = self.ranges.len() as u32;
        let first_splat = self.cpu_splats.len() as u32;
        self.cpu_splats.extend_from_slice(splats);
        self.ranges.push(SplatCloudRange {
            first_splat,
            splat_count: splats.len() as u32,
            bounds,
        });
        SplatId(id)
    }

    pub fn total_splat_count(&self) -> usize {
        self.cpu_splats.len()
    }

    pub fn cloud_splat_count(&self, id: SplatId) -> u32 {
        self.ranges
            .get(id.0 as usize)
            .map(|r| r.splat_count)
            .unwrap_or(0)
    }

    /// Uploads newly appended splats to GPU storage (GPU-driven tiers only).
    pub fn flush(&mut self, rhi: &mut dyn RhiDevice) {
        if self.dirty_splat_offset >= self.cpu_splats.len() {
            return;
        }
        if self.cpu_splats.len() > self.splats_capacity {
            let new_cap = self.cpu_splats.len().next_power_of_two().max(4096);
            rhi.destroy_buffer(self.splats_buf);
            self.splats_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "SplatPoolCloudBuf",
                    size: (new_cap * std::mem::size_of::<GaussianSplat>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );
            self.splats_capacity = new_cap;
            self.dirty_splat_offset = 0;
        }

        let offset_bytes =
            (self.dirty_splat_offset * std::mem::size_of::<GaussianSplat>()) as u64;
        rhi.write_buffer(
            self.splats_buf,
            offset_bytes,
            cast_slice(&self.cpu_splats[self.dirty_splat_offset..]),
        );
        self.dirty_splat_offset = self.cpu_splats.len();
    }

    /// Collects visible splats across active scene attachments and sorts back-to-front
    /// using an allocation-free 2-pass 11+11 bit LSB radix sort over 22-bit view depth.
    fn collect_and_sort(&mut self, scene: &Scene, view: Mat4, vp: Mat4, max_total: usize) {
        self.gpu_instances_scratch.clear();
        self.sort_a.clear();
        if scene.splat_instances.is_empty() {
            return;
        }

        let frustum = Frustum::from_view_proj(vp);
        let row2_view = [view.x_axis.z, view.y_axis.z, view.z_axis.z, view.w_axis.z];

        for inst in &scene.splat_instances {
            if !inst.visible {
                continue;
            }
            if let Some(meta) = scene.entities.get(inst.entity) {
                if !meta.active {
                    continue;
                }
            } else {
                continue;
            }
            let Some(range) = self.ranges.get(inst.splat.0 as usize).copied() else {
                continue;
            };
            if range.splat_count == 0 {
                continue;
            }

            let world = scene.transforms.world(inst.entity).unwrap_or(Mat4::IDENTITY);
            let ws = inst.local_bounds.transformed(world);
            if !frustum.intersects_sphere(ws) {
                continue;
            }

            let inst_idx = self.gpu_instances_scratch.len() as u32;
            self.gpu_instances_scratch.push(GpuSplatInstance {
                model: world.to_cols_array_2d(),
                params: [
                    inst.splat_scale.max(0.01),
                    inst.opacity_scale.clamp(0.0, 2.0),
                    0.0,
                    0.0,
                ],
            });

            // Transform view row2 into splat-local space so depth = dot(local_z_row, splat_pos) + w
            // -> avoids full Mat4 transform per splat!
            let lz0 = row2_view[0] * world.x_axis.x
                + row2_view[1] * world.x_axis.y
                + row2_view[2] * world.x_axis.z;
            let lz1 = row2_view[0] * world.y_axis.x
                + row2_view[1] * world.y_axis.y
                + row2_view[2] * world.y_axis.z;
            let lz2 = row2_view[0] * world.z_axis.x
                + row2_view[1] * world.z_axis.y
                + row2_view[2] * world.z_axis.z;
            let lzw = row2_view[0] * world.w_axis.x
                + row2_view[1] * world.w_axis.y
                + row2_view[2] * world.w_axis.z
                + row2_view[3];

            let near_cutoff = -scene.camera.near * 0.5;
            let far_cutoff = scene.camera.far.max(10.0);
            let inv_range = 1.0 / (far_cutoff + 1.0);
            let max_key = ((1u32 << 22) - 1) as f32;

            let start = range.first_splat as usize;
            let end = (start + range.splat_count as usize).min(self.cpu_splats.len());
            let slice = &self.cpu_splats[start..end];

            // Stride automatically if hitting Compat cap on huge clouds
            let remaining = max_total.saturating_sub(self.sort_a.len());
            if remaining == 0 {
                break;
            }
            let step = if slice.len() > remaining {
                (slice.len() + remaining - 1) / remaining
            } else {
                1
            };

            let mut local_offset = 0usize;
            while local_offset < slice.len() && self.sort_a.len() < max_total {
                let s = &slice[local_offset];
                let vz = lz0 * s.position_opacity[0]
                    + lz1 * s.position_opacity[1]
                    + lz2 * s.position_opacity[2]
                    + lzw;
                if vz < near_cutoff {
                    let dist = (-vz).min(far_cutoff);
                    // Back-to-front: larger depth -> smaller key so radix ascending puts farthest first
                    let norm = (1.0 - (dist * inv_range).clamp(0.0, 1.0)) * max_key;
                    self.sort_a.push(SortEntry {
                        depth_key: norm as u32,
                        splat_idx: (start + local_offset) as u32,
                        instance_idx: inst_idx,
                    });
                }
                local_offset += step;
            }
        }

        let n = self.sort_a.len();
        if n <= 1 {
            return;
        }
        if self.sort_b.len() < n {
            self.sort_b.resize(
                n,
                SortEntry {
                    depth_key: 0,
                    splat_idx: 0,
                    instance_idx: 0,
                },
            );
        }

        // Pass 0: bits 0..11
        self.radix_counts.fill(0);
        for e in &self.sort_a[..n] {
            self.radix_counts[(e.depth_key & 0x7FF) as usize] += 1;
        }
        let mut sum = 0u32;
        for c in &mut self.radix_counts {
            let v = *c;
            *c = sum;
            sum += v;
        }
        for e in &self.sort_a[..n] {
            let b = (e.depth_key & 0x7FF) as usize;
            let dst = self.radix_counts[b] as usize;
            self.radix_counts[b] += 1;
            self.sort_b[dst] = *e;
        }

        // Pass 1: bits 11..22
        self.radix_counts.fill(0);
        for e in &self.sort_b[..n] {
            self.radix_counts[((e.depth_key >> 11) & 0x7FF) as usize] += 1;
        }
        sum = 0;
        for c in &mut self.radix_counts {
            let v = *c;
            *c = sum;
            sum += v;
        }
        for e in &self.sort_b[..n] {
            let b = ((e.depth_key >> 11) & 0x7FF) as usize;
            let dst = self.radix_counts[b] as usize;
            self.radix_counts[b] += 1;
            self.sort_a[dst] = *e;
        }
    }

    /// Prepares GPU-driven storage buffers for rendering sorted visible splats. Returns draw count.
    pub fn prepare_gpu_driven(
        &mut self,
        rhi: &mut dyn RhiDevice,
        scene: &Scene,
        view: Mat4,
        vp: Mat4,
    ) -> u32 {
        self.flush(rhi);
        if scene.splat_instances.is_empty() || self.cpu_splats.is_empty() {
            self.last_visible_count = 0;
            return 0;
        }

        self.collect_and_sort(scene, view, vp, 2_000_000);
        let count = self.sort_a.len();
        self.last_visible_count = count as u32;
        if count == 0 {
            return 0;
        }

        if self.gpu_instances_scratch.len() > self.instances_capacity {
            let new_cap = self.gpu_instances_scratch.len().next_power_of_two().max(64);
            rhi.destroy_buffer(self.instances_buf);
            self.instances_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "SplatPoolInstancesBuf",
                    size: (new_cap * std::mem::size_of::<GpuSplatInstance>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );
            self.instances_capacity = new_cap;
        }
        rhi.write_buffer(
            self.instances_buf,
            0,
            cast_slice(&self.gpu_instances_scratch),
        );

        if count > self.sorted_refs_capacity {
            let new_cap = count.next_power_of_two().max(4096);
            rhi.destroy_buffer(self.sorted_refs_buf);
            self.sorted_refs_buf = rhi.create_buffer(
                &BufferDescriptor {
                    label: "SplatPoolSortedRefsBuf",
                    size: (new_cap * std::mem::size_of::<GpuSortedSplatRef>()) as u64,
                    usage: BufferUsage::STORAGE | BufferUsage::COPY_DST,
                },
                None,
            );
            self.sorted_refs_capacity = new_cap;
        }

        self.sorted_refs_scratch.clear();
        if self.sorted_refs_scratch.capacity() < count {
            self.sorted_refs_scratch
                .reserve(count - self.sorted_refs_scratch.capacity());
        }
        for e in &self.sort_a {
            self.sorted_refs_scratch.push(GpuSortedSplatRef {
                splat_idx: e.splat_idx,
                instance_idx: e.instance_idx,
            });
        }
        rhi.write_buffer(
            self.sorted_refs_buf,
            0,
            cast_slice(&self.sorted_refs_scratch),
        );
        count as u32
    }

    /// Populates expanded quad vertices into caller's scratch buffers for Tier 3 Compat WebGL2.
    pub fn prepare_compat_quads(
        &mut self,
        scene: &Scene,
        view: Mat4,
        vp: Mat4,
        out_verts: &mut Vec<CompatSplatVertex>,
        out_indices: &mut Vec<u32>,
    ) -> u32 {
        out_verts.clear();
        out_indices.clear();
        if scene.splat_instances.is_empty() || self.cpu_splats.is_empty() {
            return 0;
        }

        self.collect_and_sort(scene, view, vp, COMPAT_MAX_SPLATS);
        let count = self.sort_a.len();
        if count == 0 {
            return 0;
        }

        if out_verts.capacity() < count * 4 {
            out_verts.reserve(count * 4 - out_verts.capacity());
        }
        if out_indices.capacity() < count * 6 {
            out_indices.reserve(count * 6 - out_indices.capacity());
        }

        // Precompute world rotations & scales per visible instance
        let corners = [[-1.0_f32, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];
        for e in &self.sort_a {
            let s = self.cpu_splats[e.splat_idx as usize];
            let gi = &self.gpu_instances_scratch[e.instance_idx as usize];
            let model = Mat4::from_cols_array_2d(&gi.model);
            let (m_scale, m_rot, _) = model.to_scale_rotation_translation();
            let wp = model.transform_point3(Vec3::new(
                s.position_opacity[0],
                s.position_opacity[1],
                s.position_opacity[2],
            ));
            let w_rot = (m_rot * glam::Quat::from_array(s.rotation)).normalize();
            let splat_scale = gi.params[0];
            let w_scale = [
                s.scale_pad[0] * m_scale.x.abs() * splat_scale,
                s.scale_pad[1] * m_scale.y.abs() * splat_scale,
                s.scale_pad[2] * m_scale.z.abs() * splat_scale,
            ];
            let opacity = (s.position_opacity[3] * gi.params[1]).clamp(0.0, 1.0);
            let base = out_verts.len() as u32;

            for &[cx, cy] in &corners {
                out_verts.push(CompatSplatVertex {
                    pos_opacity: [wp.x, wp.y, wp.z, opacity],
                    scale_corner_x: [w_scale[0], w_scale[1], w_scale[2], cx],
                    rot_xyzw: w_rot.to_array(),
                    color_corner_y: [s.color[0], s.color[1], s.color[2], cy],
                });
            }
            out_indices.extend_from_slice(&[
                base,
                base + 1,
                base + 2,
                base,
                base + 2,
                base + 3,
            ]);
        }

        count as u32
    }

    pub fn last_visible_count(&self) -> u32 {
        self.last_visible_count
    }
}
