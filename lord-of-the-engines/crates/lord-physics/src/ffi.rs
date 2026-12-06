#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct LordJoltBodyTransform {
    pub body_id: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct LordJoltCollisionEvent {
    pub body_a: u32,
    pub body_b: u32,
    pub impulse: f32,
}

#[cfg(feature = "jolt-cpp")]
#[repr(C)]
pub struct LordJoltWorld {
    _private: [u8; 0],
}

#[cfg(feature = "jolt-cpp")]
unsafe extern "C" {
    pub fn lord_jolt_create(gx: f32, gy: f32, gz: f32) -> *mut LordJoltWorld;
    pub fn lord_jolt_destroy(world: *mut LordJoltWorld);
    pub fn lord_jolt_add_box(
        world: *mut LordJoltWorld,
        hx: f32,
        hy: f32,
        hz: f32,
        px: f32,
        py: f32,
        pz: f32,
        qx: f32,
        qy: f32,
        qz: f32,
        qw: f32,
        motion_type: u8,
        mass: f32,
    ) -> u32;
    pub fn lord_jolt_add_sphere(
        world: *mut LordJoltWorld,
        radius: f32,
        px: f32,
        py: f32,
        pz: f32,
        motion_type: u8,
        mass: f32,
    ) -> u32;
    pub fn lord_jolt_add_convex_hull(
        world: *mut LordJoltWorld,
        points_xyz: *const f32,
        point_count: u32,
        px: f32,
        py: f32,
        pz: f32,
        qx: f32,
        qy: f32,
        qz: f32,
        qw: f32,
        motion_type: u8,
        mass: f32,
        max_convex_radius: f32,
    ) -> u32;
    pub fn lord_jolt_add_mesh(
        world: *mut LordJoltWorld,
        vertices_xyz: *const f32,
        vertex_count: u32,
        indices: *const u32,
        index_count: u32,
        px: f32,
        py: f32,
        pz: f32,
    ) -> u32;
    pub fn lord_jolt_apply_impulse(
        world: *mut LordJoltWorld,
        body_id: u32,
        ix: f32,
        iy: f32,
        iz: f32,
    );
    pub fn lord_jolt_step(world: *mut LordJoltWorld, dt: f32);
    pub fn lord_jolt_read_transforms(
        world: *mut LordJoltWorld,
        out_buf: *mut LordJoltBodyTransform,
        max_count: u32,
    ) -> u32;
    pub fn lord_jolt_poll_collisions(
        world: *mut LordJoltWorld,
        out_buf: *mut LordJoltCollisionEvent,
        max_count: u32,
    ) -> u32;
}
