//! Backend-independent visual-script execution scheduling.
//!
//! The editor supplies an `EngineScriptHost` adapter for platform/editor-owned
//! services. This module owns only the order and lifecycle of VM event dispatch.

use std::collections::{HashMap, HashSet};

use voodoo_core::EntityId;
use voodoo_graph::{CompiledProgram, EngineScriptHost, EventKind, ScriptVm};

/// Dispatches the main gameplay script's per-frame events in their established order.
pub fn execute_main_script_frame<H: EngineScriptHost>(
    vm: &mut ScriptVm,
    program: &CompiledProgram,
    on_start_dispatched: &mut bool,
    has_collisions: bool,
    has_net_events: bool,
    host: &mut H,
) {
    if !*on_start_dispatched {
        vm.execute(program, EventKind::OnStart, host);
        *on_start_dispatched = true;
    }

    vm.execute(program, EventKind::OnTick, host);
    if has_collisions {
        vm.execute(program, EventKind::OnCollision, host);
    }
    if has_net_events {
        vm.execute(program, EventKind::OnNetEvent, host);
    }
}

/// Dispatches per-frame events for active entity-attached scripts.
pub fn execute_sub_script_frame<H: EngineScriptHost>(
    programs: &HashMap<EntityId, CompiledProgram>,
    vms: &mut HashMap<EntityId, ScriptVm>,
    loaded: &mut HashSet<EntityId>,
    active_entities: &[EntityId],
    has_collisions: bool,
    has_net_events: bool,
    host: &mut H,
) {
    for &entity in active_entities {
        let Some(program) = programs.get(&entity) else {
            continue;
        };
        let vm = vms.entry(entity).or_insert_with(ScriptVm::new);

        if !loaded.contains(&entity) {
            vm.execute(program, EventKind::LoadedInScene, host);
            vm.execute(program, EventKind::OnStart, host);
            loaded.insert(entity);
        }

        vm.execute(program, EventKind::OnTick, host);
        if has_collisions {
            vm.execute(program, EventKind::OnCollision, host);
        }
        if has_net_events {
            vm.execute(program, EventKind::OnNetEvent, host);
        }
    }
}

/// Dispatches one event to active entity-attached scripts.
pub fn execute_sub_script_event<H: EngineScriptHost>(
    programs: &HashMap<EntityId, CompiledProgram>,
    vms: &mut HashMap<EntityId, ScriptVm>,
    active_entities: &[EntityId],
    event: EventKind,
    host: &mut H,
) {
    for &entity in active_entities {
        let Some(program) = programs.get(&entity) else {
            continue;
        };
        let vm = vms.entry(entity).or_insert_with(ScriptVm::new);
        vm.execute(program, event, host);
    }
}
