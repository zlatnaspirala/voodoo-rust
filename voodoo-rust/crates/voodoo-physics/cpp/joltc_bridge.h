#pragma once
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct VoodooJoltWorld VoodooJoltWorld;

typedef struct VoodooJoltBodyTransform {
    uint32_t body_id;
    float pos[3];
    float rot[4];
} VoodooJoltBodyTransform;

typedef struct VoodooJoltCollisionEvent {
    uint32_t body_a;
    uint32_t body_b;
    float impulse;
} VoodooJoltCollisionEvent;

VoodooJoltWorld* voodoo_jolt_create(float gx, float gy, float gz);
void voodoo_jolt_destroy(VoodooJoltWorld* world);
void voodoo_jolt_remove_body(VoodooJoltWorld* world, uint32_t body_id);
uint32_t voodoo_jolt_add_box(VoodooJoltWorld* world, float hx, float hy, float hz, float px, float py, float pz, float qx, float qy, float qz, float qw, uint8_t motion_type, float mass);
uint32_t voodoo_jolt_add_sphere(VoodooJoltWorld* world, float radius, float px, float py, float pz, uint8_t motion_type, float mass);
uint32_t voodoo_jolt_add_convex_hull(
    VoodooJoltWorld* world,
    const float* points_xyz,
    uint32_t point_count,
    float px,
    float py,
    float pz,
    float qx,
    float qy,
    float qz,
    float qw,
    uint8_t motion_type,
    float mass,
    float max_convex_radius
);
uint32_t voodoo_jolt_add_mesh(
    VoodooJoltWorld* world,
    const float* vertices_xyz,
    uint32_t vertex_count,
    const uint32_t* indices,
    uint32_t index_count,
    float px,
    float py,
    float pz
);
void voodoo_jolt_apply_impulse(VoodooJoltWorld* world, uint32_t body_id, float ix, float iy, float iz);
void voodoo_jolt_set_motion_type(VoodooJoltWorld* world, uint32_t body_id, uint8_t motion_type);
void voodoo_jolt_move_kinematic(
    VoodooJoltWorld* world,
    uint32_t body_id,
    float px,
    float py,
    float pz,
    float qx,
    float qy,
    float qz,
    float qw,
    float dt
);
void voodoo_jolt_set_position_and_rotation(
    VoodooJoltWorld* world,
    uint32_t body_id,
    float px,
    float py,
    float pz,
    float qx,
    float qy,
    float qz,
    float qw
);
void voodoo_jolt_step(VoodooJoltWorld* world, float dt);
uint32_t voodoo_jolt_read_transforms(VoodooJoltWorld* world, VoodooJoltBodyTransform* out_buf, uint32_t max_count);
uint32_t voodoo_jolt_poll_collisions(VoodooJoltWorld* world, VoodooJoltCollisionEvent* out_buf, uint32_t max_count);

#ifdef __cplusplus
}
#endif
