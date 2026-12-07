#include "joltc_bridge.h"

#include <Jolt/Jolt.h>
#include <Jolt/RegisterTypes.h>
#include <Jolt/Core/Factory.h>
#include <Jolt/Core/TempAllocator.h>
#include <Jolt/Core/JobSystemThreadPool.h>
#include <Jolt/Core/JobSystemSingleThreaded.h>
#include <Jolt/Physics/PhysicsSettings.h>
#include <Jolt/Physics/PhysicsSystem.h>
#include <Jolt/Physics/Collision/Shape/BoxShape.h>
#include <Jolt/Physics/Collision/Shape/SphereShape.h>
#include <Jolt/Physics/Collision/Shape/ConvexHullShape.h>
#include <Jolt/Physics/Collision/Shape/MeshShape.h>
#include <Jolt/Physics/Body/BodyCreationSettings.h>
#include <Jolt/Physics/Body/BodyActivationListener.h>
#include <vector>
#include <algorithm>
#include <mutex>

namespace Layers {
    static constexpr JPH::ObjectLayer NON_MOVING = 0;
    static constexpr JPH::ObjectLayer MOVING = 1;
    static constexpr JPH::ObjectLayer NUM_LAYERS = 2;
}

class BPLayerInterfaceImpl final : public JPH::BroadPhaseLayerInterface {
public:
    JPH::uint GetNumBroadPhaseLayers() const override { return Layers::NUM_LAYERS; }
    JPH::BroadPhaseLayer GetBroadPhaseLayer(JPH::ObjectLayer inLayer) const override {
        return JPH::BroadPhaseLayer(static_cast<JPH::BroadPhaseLayer::Type>(inLayer));
    }
};

class ObjVsBPLayerFilterImpl final : public JPH::ObjectVsBroadPhaseLayerFilter {
public:
    bool ShouldCollide(JPH::ObjectLayer inLayer1, JPH::BroadPhaseLayer inLayer2) const override {
        if (inLayer1 == Layers::NON_MOVING) return inLayer2 == JPH::BroadPhaseLayer(Layers::MOVING);
        return true;
    }
};

class ObjLayerPairFilterImpl final : public JPH::ObjectLayerPairFilter {
public:
    bool ShouldCollide(JPH::ObjectLayer inA, JPH::ObjectLayer inB) const override {
        if (inA == Layers::NON_MOVING) return inB == Layers::MOVING;
        return true;
    }
};

class ContactQueueListener final : public JPH::ContactListener {
public:
    std::mutex mtx;
    std::vector<VoodooJoltCollisionEvent> events;

    void OnContactAdded(const JPH::Body& inBody1, const JPH::Body& inBody2, const JPH::ContactManifold&, JPH::ContactSettings& ioSettings) override {
        std::lock_guard<std::mutex> lock(mtx);
        events.push_back({
            inBody1.GetID().GetIndexAndSequenceNumber(),
            inBody2.GetID().GetIndexAndSequenceNumber(),
            ioSettings.mCombinedRestitution
        });
    }
};

struct VoodooJoltWorld {
    JPH::TempAllocatorImpl temp_alloc{ 10 * 1024 * 1024 };
#ifdef __EMSCRIPTEN__
    JPH::JobSystemSingleThreaded job_system{ JPH::cMaxPhysicsJobs };
#else
    JPH::JobSystemThreadPool job_system{ JPH::cMaxPhysicsJobs, JPH::cMaxPhysicsBarriers, 4 };
#endif
    BPLayerInterfaceImpl bp_interface;
    ObjVsBPLayerFilterImpl obj_vs_bp;
    ObjLayerPairFilterImpl obj_pair;
    ContactQueueListener contact_listener;
    JPH::PhysicsSystem physics;
    std::vector<JPH::BodyID> tracked_bodies;
};

static inline JPH::EMotionType map_motion(uint8_t mt) {
    return mt == 0 ? JPH::EMotionType::Static
         : (mt == 1 ? JPH::EMotionType::Kinematic : JPH::EMotionType::Dynamic);
}

VoodooJoltWorld* voodoo_jolt_create(float gx, float gy, float gz) {
    JPH::RegisterDefaultAllocator();
    if (!JPH::Factory::sInstance) {
        JPH::Factory::sInstance = new JPH::Factory();
    }
    JPH::RegisterTypes();

    auto* w = new VoodooJoltWorld();
    w->physics.Init(4096, 0, 4096, 4096, w->bp_interface, w->obj_vs_bp, w->obj_pair);
    w->physics.SetGravity(JPH::Vec3(gx, gy, gz));
    w->physics.SetContactListener(&w->contact_listener);
    return w;
}

void voodoo_jolt_destroy(VoodooJoltWorld* world) {
    delete world;
}

void voodoo_jolt_remove_body(VoodooJoltWorld* world, uint32_t body_id) {
    if (!world || body_id == 0) return;
    JPH::BodyID id(body_id);
    auto& bi = world->physics.GetBodyInterface();
    if (bi.IsAdded(id)) bi.RemoveBody(id);
    if (bi.IsValid(id)) bi.DestroyBody(id);
    world->tracked_bodies.erase(
        std::remove_if(world->tracked_bodies.begin(), world->tracked_bodies.end(),
            [id](const JPH::BodyID& tracked) { return tracked == id; }),
        world->tracked_bodies.end()
    );
}

uint32_t voodoo_jolt_add_box(VoodooJoltWorld* world, float hx, float hy, float hz, float px, float py, float pz, float qx, float qy, float qz, float qw, uint8_t motion_type, float mass) {
    auto& bi = world->physics.GetBodyInterface();
    JPH::BoxShapeSettings shape_settings(JPH::Vec3(hx, hy, hz));
    auto shape = shape_settings.Create().Get();
    JPH::ObjectLayer layer = motion_type == 0 ? Layers::NON_MOVING : Layers::MOVING;
    JPH::BodyCreationSettings bcs(shape, JPH::RVec3(px, py, pz), JPH::Quat(qx, qy, qz, qw), map_motion(motion_type), layer);
    bcs.mAllowDynamicOrKinematic = true;
    if (mass > 0.0f) {
        bcs.mOverrideMassProperties = JPH::EOverrideMassProperties::CalculateInertia;
        bcs.mMassPropertiesOverride.mMass = mass;
    }
    JPH::BodyID bid = bi.CreateAndAddBody(bcs, JPH::EActivation::Activate);
    world->tracked_bodies.push_back(bid);
    return bid.GetIndexAndSequenceNumber();
}

uint32_t voodoo_jolt_add_sphere(VoodooJoltWorld* world, float radius, float px, float py, float pz, uint8_t motion_type, float mass) {
    auto& bi = world->physics.GetBodyInterface();
    JPH::SphereShapeSettings shape_settings(radius);
    auto shape = shape_settings.Create().Get();
    JPH::ObjectLayer layer = motion_type == 0 ? Layers::NON_MOVING : Layers::MOVING;
    JPH::BodyCreationSettings bcs(shape, JPH::RVec3(px, py, pz), JPH::Quat::sIdentity(), map_motion(motion_type), layer);
    bcs.mAllowDynamicOrKinematic = true;
    if (mass > 0.0f) {
        bcs.mOverrideMassProperties = JPH::EOverrideMassProperties::CalculateInertia;
        bcs.mMassPropertiesOverride.mMass = mass;
    }
    JPH::BodyID bid = bi.CreateAndAddBody(bcs, JPH::EActivation::Activate);
    world->tracked_bodies.push_back(bid);
    return bid.GetIndexAndSequenceNumber();
}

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
) {
    if (!world || !points_xyz || point_count < 4) return 0;
    auto& bi = world->physics.GetBodyInterface();
    JPH::Array<JPH::Vec3> pts;
    pts.reserve(point_count);
    for (uint32_t i = 0; i < point_count; ++i) {
        pts.push_back(JPH::Vec3(points_xyz[i * 3 + 0], points_xyz[i * 3 + 1], points_xyz[i * 3 + 2]));
    }
    JPH::ConvexHullShapeSettings shape_settings(pts, max_convex_radius > 0.0f ? max_convex_radius : JPH::cDefaultConvexRadius);
    auto result = shape_settings.Create();
    if (!result.IsValid()) return 0;

    JPH::ObjectLayer layer = motion_type == 0 ? Layers::NON_MOVING : Layers::MOVING;
    JPH::BodyCreationSettings bcs(result.Get(), JPH::RVec3(px, py, pz), JPH::Quat(qx, qy, qz, qw), map_motion(motion_type), layer);
    bcs.mAllowDynamicOrKinematic = true;
    if (mass > 0.0f) {
        bcs.mOverrideMassProperties = JPH::EOverrideMassProperties::CalculateInertia;
        bcs.mMassPropertiesOverride.mMass = mass;
    }
    JPH::BodyID bid = bi.CreateAndAddBody(bcs, JPH::EActivation::Activate);
    world->tracked_bodies.push_back(bid);
    return bid.GetIndexAndSequenceNumber();
}

uint32_t voodoo_jolt_add_mesh(
    VoodooJoltWorld* world,
    const float* vertices_xyz,
    uint32_t vertex_count,
    const uint32_t* indices,
    uint32_t index_count,
    float px,
    float py,
    float pz
) {
    if (!world || !vertices_xyz || !indices || vertex_count < 3 || index_count < 3) return 0;
    auto& bi = world->physics.GetBodyInterface();
    JPH::TriangleList tris;
    tris.reserve(index_count / 3);
    for (uint32_t i = 0; i + 2 < index_count; i += 3) {
        uint32_t i0 = indices[i];
        uint32_t i1 = indices[i + 1];
        uint32_t i2 = indices[i + 2];
        if (i0 >= vertex_count || i1 >= vertex_count || i2 >= vertex_count) continue;
        JPH::Float3 v0(vertices_xyz[i0 * 3 + 0], vertices_xyz[i0 * 3 + 1], vertices_xyz[i0 * 3 + 2]);
        JPH::Float3 v1(vertices_xyz[i1 * 3 + 0], vertices_xyz[i1 * 3 + 1], vertices_xyz[i1 * 3 + 2]);
        JPH::Float3 v2(vertices_xyz[i2 * 3 + 0], vertices_xyz[i2 * 3 + 1], vertices_xyz[i2 * 3 + 2]);
        tris.push_back(JPH::Triangle(v0, v1, v2));
    }
    JPH::MeshShapeSettings shape_settings(tris);
    auto result = shape_settings.Create();
    if (!result.IsValid()) return 0;

    JPH::BodyCreationSettings bcs(result.Get(), JPH::RVec3(px, py, pz), JPH::Quat::sIdentity(), JPH::EMotionType::Static, Layers::NON_MOVING);
    JPH::BodyID bid = bi.CreateAndAddBody(bcs, JPH::EActivation::DontActivate);
    world->tracked_bodies.push_back(bid);
    return bid.GetIndexAndSequenceNumber();
}

void voodoo_jolt_apply_impulse(VoodooJoltWorld* world, uint32_t body_id, float ix, float iy, float iz) {
    world->physics.GetBodyInterface().AddImpulse(JPH::BodyID(body_id), JPH::Vec3(ix, iy, iz));
}

void voodoo_jolt_set_motion_type(VoodooJoltWorld* world, uint32_t body_id, uint8_t motion_type) {
    if (!world) return;
    auto& bi = world->physics.GetBodyInterface();
    JPH::BodyID bid(body_id);
    JPH::EMotionType mt = map_motion(motion_type);
    JPH::ObjectLayer layer = motion_type == 0 ? Layers::NON_MOVING : Layers::MOVING;
    bi.SetObjectLayer(bid, layer);
    bi.SetMotionType(bid, mt, mt == JPH::EMotionType::Static ? JPH::EActivation::DontActivate : JPH::EActivation::Activate);
    if (mt == JPH::EMotionType::Kinematic) {
        bi.SetLinearAndAngularVelocity(bid, JPH::Vec3::sZero(), JPH::Vec3::sZero());
    }
}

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
) {
    if (!world) return;
    auto& bi = world->physics.GetBodyInterface();
    JPH::BodyID bid(body_id);
    bi.MoveKinematic(
        bid,
        JPH::RVec3(px, py, pz),
        JPH::Quat(qx, qy, qz, qw).Normalized(),
        dt > 1e-5f ? dt : (1.0f / 60.0f)
    );
}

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
) {
    if (!world) return;
    auto& bi = world->physics.GetBodyInterface();
    JPH::BodyID bid(body_id);
    bi.SetPositionAndRotation(
        bid,
        JPH::RVec3(px, py, pz),
        JPH::Quat(qx, qy, qz, qw).Normalized(),
        JPH::EActivation::Activate
    );
}

void voodoo_jolt_step(VoodooJoltWorld* world, float dt) {
    world->physics.Update(dt, 1, &world->temp_alloc, &world->job_system);
}

uint32_t voodoo_jolt_read_transforms(VoodooJoltWorld* world, VoodooJoltBodyTransform* out_buf, uint32_t max_count) {
    auto& bi = world->physics.GetBodyInterface();
    uint32_t n = static_cast<uint32_t>(world->tracked_bodies.size());
    if (n > max_count) n = max_count;
    for (uint32_t i = 0; i < n; ++i) {
        JPH::BodyID bid = world->tracked_bodies[i];
        JPH::RVec3 p;
        JPH::Quat q;
        bi.GetPositionAndRotation(bid, p, q);
        out_buf[i].body_id = bid.GetIndexAndSequenceNumber();
        out_buf[i].pos[0] = static_cast<float>(p.GetX());
        out_buf[i].pos[1] = static_cast<float>(p.GetY());
        out_buf[i].pos[2] = static_cast<float>(p.GetZ());
        out_buf[i].rot[0] = q.GetX();
        out_buf[i].rot[1] = q.GetY();
        out_buf[i].rot[2] = q.GetZ();
        out_buf[i].rot[3] = q.GetW();
    }
    return n;
}

uint32_t voodoo_jolt_poll_collisions(VoodooJoltWorld* world, VoodooJoltCollisionEvent* out_buf, uint32_t max_count) {
    std::lock_guard<std::mutex> lock(world->contact_listener.mtx);
    uint32_t n = static_cast<uint32_t>(world->contact_listener.events.size());
    if (n > max_count) n = max_count;
    for (uint32_t i = 0; i < n; ++i) {
        out_buf[i] = world->contact_listener.events[i];
    }
    world->contact_listener.events.clear();
    return n;
}
