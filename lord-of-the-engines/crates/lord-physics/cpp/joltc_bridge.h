#pragma once
#include <stdint.h>
#include <stdbool.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct LordJoltWorld LordJoltWorld;

typedef struct LordJoltBodyTransform {
    uint32_t body_id;
    float pos[3];
    float rot[4];
} LordJoltBodyTransform;

typedef struct LordJoltCollisionEvent {
    uint32_t body_a;
    uint32_t body_b;
    float impulse;
} LordJoltCollisionEvent;

LordJoltWorld* lord_jolt_create(float gx, float gy, float gz);
void lord_jolt_destroy(LordJoltWorld* world);
uint32_t lord_jolt_add_box(LordJoltWorld* world, float hx, float hy, float hz, float px, float py, float pz, float qx, float qy, float qz, float qw, uint8_t motion_type, float mass);
uint32_t lord_jolt_add_sphere(LordJoltWorld* world, float radius, float px, float py, float pz, uint8_t motion_type, float mass);
uint32_t lord_jolt_add_convex_hull(
    LordJoltWorld* world,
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
uint32_t lord_jolt_add_mesh(
    LordJoltWorld* world,
    const float* vertices_xyz,
    uint32_t vertex_count,
    const uint32_t* indices,
    uint32_t index_count,
    float px,
    float py,
    float pz
);
void lord_jolt_apply_impulse(LordJoltWorld* world, uint32_t body_id, float ix, float iy, float iz);
void lord_jolt_step(LordJoltWorld* world, float dt);
uint32_t lord_jolt_read_transforms(LordJoltWorld* world, LordJoltBodyTransform* out_buf, uint32_t max_count);
uint32_t lord_jolt_poll_collisions(LordJoltWorld* world, LordJoltCollisionEvent* out_buf, uint32_t max_count);

#ifdef __cplusplus
}
#endif
