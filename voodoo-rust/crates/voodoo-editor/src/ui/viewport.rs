use voodoo_render::{CullModeKind, RenderSettings, RenderStats};

pub fn draw_render_debugger(
    ui: &mut egui::Ui,
    settings: &mut RenderSettings,
    stats: &RenderStats,
) {
    ui.heading("GPU-Driven Render Pipeline");
    ui.label(format!("Backend:   {}", stats.backend));
    ui.label(format!("Execution: {}", stats.tier));
    ui.label(format!(
        "Subgroups: {} | MDI: {}",
        stats.subgroups_active, stats.mdi_active
    ));
    ui.label(format!(
        "Instances: {} | Lights: {} | Passes: {}",
        stats.total_instances, stats.light_count, stats.pass_count
    ));
    ui.separator();

    ui.checkbox(&mut settings.enable_hiz_occlusion, "Hi-Z Occlusion Culling");
    ui.checkbox(&mut settings.enable_contact_shadows, "Screen-Space Contact Shadows");
    ui.checkbox(&mut settings.enable_ssr, "Hi-Z Stochastic SSR + Parallax Probes");
    ui.checkbox(&mut settings.enable_planar_water, "Planar Water Reflection");
    ui.checkbox(&mut settings.enable_bloom, "Dual-Kawase Bloom + AgX");

    ui.add(egui::Slider::new(&mut settings.pcss_softness, 0.2..=4.0).text("PCSS Penumbra"));
    ui.add(egui::Slider::new(&mut settings.bloom_strength, 0.0..=1.5).text("Bloom"));
    ui.add(egui::Slider::new(&mut settings.exposure, 0.3..=3.0).text("Exposure"));

    ui.horizontal(|ui| {
        ui.label("Geometry Cull:");
        ui.selectable_value(&mut settings.cull_mode, CullModeKind::LodBuckets, "LOD0..3");
        ui.selectable_value(&mut settings.cull_mode, CullModeKind::Meshlet64, "Meshlet64");
    });
}
