#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct VoodooJoltBodyTransform {
    pub body_id: u32,
    pub pos: [f32; 3],
    pub rot: [f32; 4],
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct VoodooJoltCollisionEvent {
    pub body_a: u32,
    pub body_b: u32,
    pub impulse: f32,
}

#[cfg(feature = "jolt-cpp")]
#[repr(C)]
pub struct VoodooJoltWorld {
    _private: [u8; 0],
}

#[cfg(feature = "jolt-cpp")]
unsafe extern "C" {
    pub fn voodoo_jolt_create(gx: f32, gy: f32, gz: f32) -> *mut VoodooJoltWorld;
    pub fn voodoo_jolt_destroy(world: *mut VoodooJoltWorld);
    pub fn voodoo_jolt_remove_body(world: *mut VoodooJoltWorld, body_id: u32);
    pub fn voodoo_jolt_add_box(
        world: *mut VoodooJoltWorld,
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
    pub fn voodoo_jolt_add_sphere(
        world: *mut VoodooJoltWorld,
        radius: f32,
        px: f32,
        py: f32,
        pz: f32,
        motion_type: u8,
        mass: f32,
    ) -> u32;
    pub fn voodoo_jolt_add_convex_hull(
        world: *mut VoodooJoltWorld,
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
    pub fn voodoo_jolt_add_mesh(
        world: *mut VoodooJoltWorld,
        vertices_xyz: *const f32,
        vertex_count: u32,
        indices: *const u32,
        index_count: u32,
        px: f32,
        py: f32,
        pz: f32,
    ) -> u32;
    pub fn voodoo_jolt_apply_impulse(
        world: *mut VoodooJoltWorld,
        body_id: u32,
        ix: f32,
        iy: f32,
        iz: f32,
    );
    pub fn voodoo_jolt_set_motion_type(
        world: *mut VoodooJoltWorld,
        body_id: u32,
        motion_type: u8,
    );
    pub fn voodoo_jolt_move_kinematic(
        world: *mut VoodooJoltWorld,
        body_id: u32,
        px: f32,
        py: f32,
        pz: f32,
        qx: f32,
        qy: f32,
        qz: f32,
        qw: f32,
        dt: f32,
    );
    pub fn voodoo_jolt_set_position_and_rotation(
        world: *mut VoodooJoltWorld,
        body_id: u32,
        px: f32,
        py: f32,
        pz: f32,
        qx: f32,
        qy: f32,
        qz: f32,
        qw: f32,
    );
    pub fn voodoo_jolt_step(world: *mut VoodooJoltWorld, dt: f32);
    pub fn voodoo_jolt_read_transforms(
        world: *mut VoodooJoltWorld,
        out_buf: *mut VoodooJoltBodyTransform,
        max_count: u32,
    ) -> u32;
    pub fn voodoo_jolt_poll_collisions(
        world: *mut VoodooJoltWorld,
        out_buf: *mut VoodooJoltCollisionEvent,
        max_count: u32,
    ) -> u32;
}
