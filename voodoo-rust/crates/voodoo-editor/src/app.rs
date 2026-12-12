use crate::assets::{AssetKind, AssetRegistry};
use crate::egui_rhi::EguiRhiRenderer;
use crate::input::{ControllerKind, ControllerRuntime, KeyboardState};
use crate::project::{
    ProjectState, SavedEntity, SavedMaterial, SavedPhysics, SavedPrimitiveKind, SavedProjectFile,
    SavedRenderSettings, SavedMeshMaterial, SubScriptData,
};
use crate::ui::assets_panel::{AssetsPanelAction, AssetsPanelState};
use crate::ui::game_ui::UiCanvasEditorExt;
use voodoo_runtime::ui::{UiCanvas, UiElementKind, UiInteractionEvent};
use crate::ui::gizmo::{GizmoMode, GizmoState};
use crate::ui::hierarchy::{HierarchyUiState, PendingSpawnKind};
use crate::ui::node_canvas::{GraphEditorTab, NodeCanvasState};
use crate::ui::subscript_window::SubScriptWindowState;
use crate::ui::viewport::draw_render_debugger;
use glam::{EulerRot, Mat4, Quat, Vec3};
use voodoo_runtime::{
    core as voodoo_core, gltf as voodoo_gltf, graph as voodoo_graph, net as voodoo_net,
    physics as voodoo_physics, render as voodoo_render, rhi as voodoo_rhi,
    execute_main_script_frame, execute_sub_script_event, execute_sub_script_frame,
};
use voodoo_graph::compile_visual_script;
use voodoo_core::{
    Aabb, EntityId, KinematicCollider, KinematicRole, LightData, LightId, LightKind, MaterialId,
    MeshId, ProbeId, ProjectionMode, ReflectionProbeData, Scene, SplatId, Transform,
    VertexAnimMode, WaterPlaneData,
};
use voodoo_gltf::{
    AnimationClip, BlockingVolumesDocument, GeometryBucket, GltfError, PbrMaterialAsset,
    RgbColorJson, SceneImport, VolumeJson, VolumePhysicsJson, build_blocking_volumes_document,
    build_morph_to_target, create_box, create_capsule, create_cone, create_cylinder,
    create_icosphere, create_named_geometry, create_pbr_sphere, create_plane, create_sprite_quad,
    create_terrain_grid, create_torus, create_torus_knot, export_blocking_volumes_json,
    import_blocking_volumes_json, load_glb_bytes, load_obj_bytes, load_ply_bytes,
    parse_bvh_animation, terrain_entry_to_geometry,
};
use voodoo_graph::{EngineScriptHost, EventKind, ScriptVm};
use voodoo_net::{NetEmitMask, NetTransport, NetworkSession, ReplicationPacket};
use voodoo_physics::{BodyDesc, BodyShape, MotionType, PhysicsWorld};
use voodoo_render::{CullModeKind, VoodooRenderer};
use voodoo_rhi::RhiDevice;
use std::collections::{HashMap, HashSet};
#[cfg(target_os = "emscripten")]
use std::ffi::{c_char, CStr};

#[cfg(not(target_arch = "wasm32"))]
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;
#[cfg(all(unix, not(target_arch = "wasm32")))]
use std::time::Duration;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct PackageConfig {
    android_ndk_path: String,
    android_sdk_path: String,
    jolt_physics_path: String,
    emsdk_path: String,
    desktop_icon_path: String,
    desktop_start_fullscreen: bool,
    android_gradle_project: String,
    android_keystore_path: String,
    android_key_alias: String,
}

impl Default for PackageConfig {
    fn default() -> Self {
        Self {
            android_ndk_path: std::env::var("ANDROID_NDK_HOME")
                .or_else(|_| std::env::var("ANDROID_NDK_ROOT"))
                .unwrap_or_default(),
            android_sdk_path: std::env::var("ANDROID_HOME")
                .or_else(|_| std::env::var("ANDROID_SDK_ROOT"))
                .unwrap_or_default(),
            jolt_physics_path: std::env::var("JOLT_PHYSICS_DIR").unwrap_or_default(),
            emsdk_path: std::env::var("EMSDK").unwrap_or_default(),
            desktop_icon_path: String::new(),
            desktop_start_fullscreen: false,
            android_gradle_project: String::new(),
            android_keystore_path: String::new(),
            android_key_alias: String::new(),
        }
    }
}

impl PackageConfig {
    fn load() -> Self {
        let path = package_workspace_root().join("voodoo.package.config.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|json| serde_json::from_str(&json).ok())
            .unwrap_or_default()
    }

    fn save(&self) -> Result<(), String> {
        let path = package_workspace_root().join("voodoo.package.config.json");
        let json = serde_json::to_string_pretty(self)
            .map_err(|e| format!("Config serialization failed: {e}"))?;
        std::fs::write(&path, json)
            .map_err(|e| format!("Could not save {}: {e}", path.display()))
    }

    fn validate_ndk(&self) -> Result<PathBuf, String> {
        let path = PathBuf::from(self.android_ndk_path.trim());
        if !path.is_absolute() {
            return Err("Enter an absolute NDK path".into());
        }
        if !path.join("source.properties").is_file()
            || !path.join("toolchains/llvm/prebuilt").is_dir()
        {
            return Err("Not a valid Android NDK root (source.properties / LLVM toolchain missing)".into());
        }
        Ok(path)
    }

    fn validate_android_sdk(&self) -> Result<PathBuf, String> {
        let path = PathBuf::from(self.android_sdk_path.trim());
        if !path.is_absolute() {
            return Err("Enter an absolute Android SDK path".into());
        }
        if !path.join("platform-tools").is_dir()
            || !path.join("platforms").is_dir()
            || !path.join("build-tools").is_dir()
        {
            return Err("Not a valid Android SDK root (platform-tools, platforms and build-tools are required)".into());
        }
        Ok(path)
    }

    fn validate_desktop_icon(&self) -> Result<Option<PathBuf>, String> {
        if self.desktop_icon_path.trim().is_empty() {
            return Ok(None);
        }
        let path = PathBuf::from(self.desktop_icon_path.trim());
        if !path.is_absolute() || !path.is_file() {
            return Err("Choose an existing icon file using an absolute path".into());
        }
        let ext = path.extension().and_then(|value| value.to_str()).unwrap_or("").to_ascii_lowercase();
        if !["ico", "png", "icns"].contains(&ext.as_str()) {
            return Err("Icon must be .ico, .png or .icns".into());
        }
        Ok(Some(path))
    }

    fn validate_jolt(&self) -> Result<PathBuf, String> {
        let path = PathBuf::from(self.jolt_physics_path.trim());
        if !path.is_absolute() {
            return Err("Enter an absolute Jolt repository path".into());
        }
        if !path.join("Build/CMakeLists.txt").is_file()
            || !path.join("Jolt/Jolt.h").is_file()
        {
            return Err("Jolt root must contain Build/CMakeLists.txt and Jolt/Jolt.h".into());
        }
        Ok(path)
    }

    fn validate_emsdk(&self) -> Result<PathBuf, String> {
        let configured = self.emsdk_path.trim().trim_matches('"').trim_matches('\'');
        let path = PathBuf::from(configured);
        if !path.is_absolute() {
            return Err("Enter an absolute Emscripten SDK path".into());
        }

        // Accept either the SDK root (…/emsdk) or its Emscripten binary
        // directory (…/emsdk/upstream/emscripten).
        let has_emcc = |dir: &Path| {
            ["emcc", "emcc.bat", "emcc.py"]
                .iter()
                .any(|name| dir.join(name).is_file())
        };
        let (sdk_root, emscripten_bin) = if has_emcc(&path) {
            let root = path
                .parent()
                .and_then(Path::parent)
                .ok_or_else(|| format!("Could not determine the Emscripten SDK root from {}", path.display()))?;
            (root.to_path_buf(), path)
        } else {
            let bin = path.join("upstream").join("emscripten");
            if !has_emcc(&bin) {
                return Err(format!(
                    "Emscripten compiler not found. Checked {} and {} (enter the SDK root or upstream/emscripten folder)",
                    path.display(),
                    bin.display()
                ));
            }
            (path, bin)
        };

        if !emscripten_bin.is_dir() {
            return Err(format!("Emscripten compiler directory is missing: {}", emscripten_bin.display()));
        }
        Ok(sdk_root)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PackageTarget {
    Windows,
    Linux,
    MacOS,
    Android,
    AndroidTv,
    Web,
    SteamDeck,
    RaspberryPi,
}

fn package_command_available(cmd: &str) -> bool {
    Command::new(cmd)
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok()
}

fn linux_package_toolchain_status() -> Result<(), String> {
    // A native Linux host already has the correct linker ABI for this target.
    if cfg!(target_os = "linux") {
        return Ok(());
    }

    const LINUX_LINKER: &str = "x86_64-linux-gnu-gcc";
    const LINUX_RUST_TARGET: &str = "x86_64-unknown-linux-gnu";

    if !package_command_available(LINUX_LINKER) {
        return Err(format!(
            "Missing Linux cross-linker: {LINUX_LINKER}. Install an x86_64 Linux GNU cross-toolchain and add its bin directory to PATH."
        ));
    }

    let linker_target = Command::new(LINUX_LINKER)
        .arg("-dumpmachine")
        .output()
        .map_err(|error| format!("Could not run {LINUX_LINKER}: {error}"))?;
    if !linker_target.status.success() {
        return Err(format!(
            "{LINUX_LINKER} could not report its target architecture. Check the cross-toolchain installation."
        ));
    }
    let linker_triple = String::from_utf8_lossy(&linker_target.stdout)
        .trim()
        .to_owned();
    if !linker_triple.starts_with("x86_64-linux-gnu") {
        return Err(format!(
            "Wrong Linux linker target: {LINUX_LINKER} reports '{linker_triple}', expected x86_64-linux-gnu."
        ));
    }

    let installed_targets = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map_err(|error| format!(
            "Could not run rustup to check the Rust target: {error}. Install rustup and run: rustup target add {LINUX_RUST_TARGET}"
        ))?;
    if !installed_targets.status.success() {
        return Err(format!(
            "rustup target check failed. Run: rustup target add {LINUX_RUST_TARGET}"
        ));
    }
    let targets = String::from_utf8_lossy(&installed_targets.stdout);
    if !targets.lines().any(|target| target.trim() == LINUX_RUST_TARGET) {
        return Err(format!(
            "Missing Rust target: {LINUX_RUST_TARGET}. Install it with: rustup target add {LINUX_RUST_TARGET}"
        ));
    }

    Ok(())
}

impl PackageTarget {
    fn is_supported_on_host(self) -> bool {
        match self {
            Self::Linux => linux_package_toolchain_status().is_ok(),
            Self::MacOS => cfg!(target_os = "macos"),
            _ => true,
        }
    }
}

#[derive(Debug, Clone)]
struct PackageBuildOptions {
    output_dir: String,
    use_jolt: bool,
    android_arm64: bool,
    android_armv7: bool,
    android_x86_64: bool,
    android_signing: bool,
    android_keystore_password: String,
}

pub fn desktop_start_fullscreen() -> bool {
    let packaged_setting = std::env::current_exe().ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("voodoo.desktop.config.json")))
        .and_then(|path| std::fs::read_to_string(path).ok())
        .and_then(|json| serde_json::from_str::<serde_json::Value>(&json).ok())
        .and_then(|value| value.get("desktop_start_fullscreen").and_then(serde_json::Value::as_bool));
    packaged_setting.unwrap_or_else(|| PackageConfig::load().desktop_start_fullscreen)
}

fn package_workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

#[cfg(not(target_arch = "wasm32"))]
const VOODOO_SIGNALING_PORT: u16 = 9090;

#[cfg(not(target_arch = "wasm32"))]
fn prepare_signaling_port(workspace: &Path) -> Result<(), String> {
    let executable = workspace.join("target").join("release").join(if cfg!(windows) {
        "voodoo-signaling.exe"
    } else {
        "voodoo-signaling"
    });
    let target = std::fs::canonicalize(&executable).unwrap_or(executable);
    let target = target.to_string_lossy().into_owned();

    #[cfg(windows)]
    {
        // Do not silently treat a failed port inspection as an unused port.
        // Get-NetTCPConnection is preferred; netstat is a fallback for hosts
        // where the NetTCPIP cmdlet is unavailable or returns no listener rows.
        let target = target.replace('\'', "''");
        let script = format!(
            "$ErrorActionPreference = 'Stop'; \
             $expectedPath = [IO.Path]::GetFullPath('{target}'); \
             $expectedName = [IO.Path]::GetFileName($expectedPath); \
             function Get-VoodooPortPids {{ \
                 $found = @(); \
                 if (Get-Command Get-NetTCPConnection -ErrorAction SilentlyContinue) {{ \
                     try {{ $found = @(Get-NetTCPConnection -LocalPort {VOODOO_SIGNALING_PORT} -State Listen -ErrorAction Stop | Select-Object -ExpandProperty OwningProcess -Unique) }} catch {{ $found = @() }} \
                 }}; \
                 if ($found.Count -eq 0) {{ \
                     $netstat = & \"$env:SystemRoot\\System32\\netstat.exe\" -ano -p tcp; \
                     foreach ($line in $netstat) {{ \
                         if ($line -match '^\\s*TCP\\s+\\S+:{VOODOO_SIGNALING_PORT}\\s+\\S+\\s+LISTENING\\s+(\\d+)\\s*$') {{ $found += [int]$Matches[1] }} \
                     }} \
                 }}; \
                 return @($found | Sort-Object -Unique) \
             }}; \
             $pids = @(Get-VoodooPortPids); \
             if ($pids.Count -eq 0) {{ exit 0 }}; \
             $procs = @(); \
             foreach ($processId in $pids) {{ \
                 $proc = Get-CimInstance Win32_Process -Filter \"ProcessId=$processId\" -ErrorAction Stop; \
                 if (!$proc -or $proc.Name -ine $expectedName) {{ \
                     throw \"Port {VOODOO_SIGNALING_PORT} is occupied by a non-Voodoo or unverifiable process (PID $processId); leaving it untouched.\" \
                 }}; \
                 $verified = $false; \
                 if ($proc.ExecutablePath) {{ \
                     $actualPath = [IO.Path]::GetFullPath($proc.ExecutablePath); \
                     $verified = [IO.Path]::GetFileName($actualPath).Equals($expectedName, [StringComparison]::OrdinalIgnoreCase); \
                     if ($actualPath.Equals($expectedPath, [StringComparison]::OrdinalIgnoreCase)) {{ $verified = $true }} \
                 }} elseif ($proc.CommandLine -and $proc.CommandLine -match '(?i)voodoo-signaling(?:\\.exe)?') {{ \
                     $verified = $true \
                 }}; \
                 if (!$verified) {{ \
                     throw \"Port {VOODOO_SIGNALING_PORT} is occupied by a Voodoo-named but unverified executable (PID $processId); leaving it untouched.\" \
                 }}; \
                 $procs += $proc \
             }}; \
             foreach ($proc in $procs) {{ \
                 & \"$env:SystemRoot\\System32\\taskkill.exe\" /PID $proc.ProcessId /T /F | Out-Null; \
                 if ($LASTEXITCODE -ne 0 -and (Get-Process -Id $proc.ProcessId -ErrorAction SilentlyContinue)) {{ \
                     throw \"taskkill failed for Voodoo signaling process PID $($proc.ProcessId) (exit $LASTEXITCODE).\" \
                 }} \
             }}; \
             $deadline = (Get-Date).AddSeconds(10); \
             do {{ \
                 Start-Sleep -Milliseconds 200; \
                 $remaining = @(Get-VoodooPortPids); \
                 if ($remaining.Count -eq 0) {{ exit 0 }} \
             }} while ((Get-Date) -lt $deadline); \
             throw \"Port {VOODOO_SIGNALING_PORT} is still listening after verified Voodoo signaling process termination (PID(s): $($remaining -join ', ')).\""
        );
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|error| format!("could not inspect signaling port {VOODOO_SIGNALING_PORT}: {error}"))?;
        if !output.status.success() {
            let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(if detail.is_empty() {
                format!("could not prepare signaling port {VOODOO_SIGNALING_PORT} ({})", output.status)
            } else {
                detail
            });
        }
    }

    #[cfg(unix)]
    {
        let listeners = Command::new("lsof")
            .args(["-nP", "-t", &format!("-iTCP:{VOODOO_SIGNALING_PORT}"), "-sTCP:LISTEN"])
            .output()
            .map_err(|error| format!("could not inspect signaling port {VOODOO_SIGNALING_PORT} (install lsof): {error}"))?;
        for pid in String::from_utf8_lossy(&listeners.stdout).lines().filter(|pid| !pid.trim().is_empty()) {
            let executable_info = Command::new("lsof")
                .args(["-a", "-p", pid, "-d", "txt", "-Fn"])
                .output()
                .map_err(|error| format!("could not verify process {pid}: {error}"))?;
            let owns_expected_binary = String::from_utf8_lossy(&executable_info.stdout)
                .lines()
                .filter_map(|line| line.strip_prefix('n'))
                .any(|path| path == target);
            if !owns_expected_binary {
                return Err(format!(
                    "Port {VOODOO_SIGNALING_PORT} is occupied by another or unverifiable process (PID {pid}); leaving it untouched."
                ));
            }
            let status = Command::new("kill")
                .args(["-TERM", pid])
                .status()
                .map_err(|error| format!("could not stop previous signaling server (PID {pid}): {error}"))?;
            if !status.success() {
                return Err(format!("could not stop previous signaling server (PID {pid})"));
            }
        }
        for _ in 0..20 {
            let check = Command::new("lsof")
                .args(["-nP", "-t", &format!("-iTCP:{VOODOO_SIGNALING_PORT}"), "-sTCP:LISTEN"])
                .output()
                .map_err(|error| format!("could not recheck signaling port {VOODOO_SIGNALING_PORT}: {error}"))?;
            if String::from_utf8_lossy(&check.stdout).trim().is_empty() {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        return Err(format!("signaling port {VOODOO_SIGNALING_PORT} is still occupied"));
    }

    #[cfg(windows)]
    Ok(())
}

fn package_path_status(path: &str) -> Result<(), String> {
    if path.trim().is_empty() {
        return Err("Choose an output folder".into());
    }
    let candidate = PathBuf::from(path.trim());
    let mut existing = candidate.as_path();
    while !existing.exists() {
        existing = existing.parent().ok_or_else(|| "Invalid output path".to_string())?;
    }
    if !existing.is_dir() {
        return Err("The output path parent is not a directory".into());
    }
    Ok(())
}

fn copy_package_directory(source: &Path, destination: &Path) -> Result<(), String> {
    std::fs::create_dir_all(destination)
        .map_err(|e| format!("Could not create {}: {e}", destination.display()))?;
    for entry in std::fs::read_dir(source)
        .map_err(|e| format!("Could not read {}: {e}", source.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let src = entry.path();
        let dst = destination.join(entry.file_name());
        if src.is_dir() {
            copy_package_directory(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("Could not copy {}: {e}", src.display()))?;
        }
    }
    Ok(())
}

fn run_package_command(command: &mut Command, label: &str) -> Result<(), String> {
    let output = command.output().map_err(|e| format!("{label}: could not start command: {e}"))?;
    if output.status.success() {
        Ok(())
    } else {
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(format!("{label} failed ({}).\n{}\n{}", output.status, stdout, stderr))
    }
}

fn find_package_artifact(root: &Path, file_name: &str) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().and_then(|name| name.to_str()) == Some(file_name) {
            return Some(path);
        }
        if path.is_dir() {
            if let Some(found) = find_package_artifact(&path, file_name) {
                return Some(found);
            }
        }
    }
    None
}

fn run_platform_package_build(
    target: PackageTarget,
    options: PackageBuildOptions,
    config: PackageConfig,
) -> String {
    let workspace = package_workspace_root();
    let output_dir = {
        let p = PathBuf::from(options.output_dir.trim());
        if p.is_absolute() { p } else { workspace.join(p) }
    };
    if let Err(e) = package_path_status(&output_dir.to_string_lossy()) {
        return format!("Invalid output folder: {e}");
    }
    if let Err(e) = std::fs::create_dir_all(&output_dir) {
        return format!("Could not create output folder: {e}");
    }
    if matches!(
        target,
        PackageTarget::Windows
            | PackageTarget::Linux
            | PackageTarget::MacOS
            | PackageTarget::SteamDeck
            | PackageTarget::RaspberryPi
    ) {
        let desktop_settings = serde_json::json!({
            "desktop_start_fullscreen": config.desktop_start_fullscreen
        });
        if let Ok(json) = serde_json::to_string_pretty(&desktop_settings) {
            if let Err(e) = std::fs::write(output_dir.join("voodoo.desktop.config.json"), json) {
                return format!("Could not write desktop startup settings: {e}");
            }
        }
        match config.validate_desktop_icon() {
            Ok(Some(icon_path)) => {
                let extension = icon_path.extension().and_then(|value| value.to_str()).unwrap_or("ico").to_ascii_lowercase();
                if let Err(e) = std::fs::copy(&icon_path, output_dir.join(format!("desktop-icon.{extension}"))) {
                    return format!("Could not stage desktop icon {}: {e}", icon_path.display());
                }
            }
            Ok(None) => {}
            Err(e) => return format!("Desktop icon validation failed: {e}"),
        }
    }
    let target_name = match target {
        PackageTarget::Windows => "windows",
        PackageTarget::Linux => "linux",
        PackageTarget::MacOS => "macos",
        PackageTarget::Android => "android",
        PackageTarget::AndroidTv => "androidtv",
        PackageTarget::Web => "web",
        PackageTarget::SteamDeck => "steamdeck",
        PackageTarget::RaspberryPi => "raspberry-pi",
    };
    let target_dir = output_dir.join(".voodoo-build").join(target_name);
    let mut command = Command::new("cargo");
    command.current_dir(&workspace);
    command.env("CARGO_TARGET_DIR", &target_dir);

    if options.use_jolt {
        let jolt = match config.validate_jolt() {
            Ok(path) => path,
            Err(e) => return format!("Jolt path validation failed: {e}"),
        };
        command.env("JOLT_PHYSICS_DIR", jolt);
    }

    match target {
        PackageTarget::Windows => {
            if !cfg!(windows) {
                return "Windows packaging currently requires running the editor on Windows (native MSVC build).".into();
            }
            command.args(["build", "-p", "voodoo-editor", "--release"]);
            if options.use_jolt {
                command.args(["--features", "voodoo-physics/jolt-cpp"]);
            }
            if let Err(e) = run_package_command(&mut command, "Windows release build") {
                return e;
            }
            let exe = target_dir.join("release").join(if cfg!(windows) {
                "voodoo-editor-app.exe"
            } else {
                "voodoo-editor-app"
            });
            if !exe.is_file() {
                return format!("Build succeeded, but executable was not found: {}", exe.display());
            }
            let destination = output_dir.join(if cfg!(windows) { "voodoo-editor.exe" } else { "voodoo-editor" });
            if let Err(e) = std::fs::copy(&exe, &destination) {
                return format!("Could not copy executable: {e}");
            }
            #[cfg(windows)]
            {
                let shortcut = output_dir.join("Voodoo Rust.lnk");
                let icon = config.validate_desktop_icon().ok().flatten()
                    .filter(|path| path.extension().and_then(|ext| ext.to_str()).map(|ext| ext.eq_ignore_ascii_case("ico")).unwrap_or(false))
                    .map(|_| output_dir.join("desktop-icon.ico"))
                    .unwrap_or_else(|| destination.clone());
                let quote = |path: &Path| format!("'{}'", path.to_string_lossy().replace('\'', "''"));
                let script = format!(
                    "$s=(New-Object -ComObject WScript.Shell).CreateShortcut({});$s.TargetPath={};$s.WorkingDirectory={};$s.IconLocation={};$s.Save()",
                    quote(&shortcut), quote(&destination), quote(&output_dir), quote(&icon)
                );
                if let Ok(status) = Command::new("powershell").args(["-NoProfile", "-Command", &script]).status() {
                    if !status.success() { log::warn!("Could not create Windows desktop shortcut (exit {status})"); }
                }
            }
            let assets = workspace.join("assets");
            if assets.is_dir() {
                if let Err(e) = copy_package_directory(&assets, &output_dir.join("assets")) {
                    return e;
                }
            }
            format!("Windows build completed: {}", destination.display())
        }
        PackageTarget::Android | PackageTarget::AndroidTv => {
            let ndk = match config.validate_ndk() {
                Ok(path) => path,
                Err(e) => return format!("Android NDK validation failed: {e}"),
            };
            if !options.android_arm64 && !options.android_armv7 && !options.android_x86_64 {
                return "Select at least one Android ABI".into();
            }
            command.env("ANDROID_NDK_HOME", &ndk);
            command.env("ANDROID_NDK_ROOT", &ndk);
            command.env("NDK_HOME", &ndk);
            let mut ndk_command = Command::new("cargo");
            ndk_command.current_dir(&workspace);
            ndk_command.env("CARGO_TARGET_DIR", &target_dir);
            if !config.android_sdk_path.trim().is_empty() {
                let sdk = match config.validate_android_sdk() {
                    Ok(path) => path,
                    Err(e) => return format!("Android SDK validation failed: {e}"),
                };
                ndk_command.env("ANDROID_HOME", &sdk);
                ndk_command.env("ANDROID_SDK_ROOT", &sdk);
            }
            ndk_command.env("ANDROID_NDK_HOME", &ndk);
            ndk_command.env("ANDROID_NDK_ROOT", &ndk);
            ndk_command.env("NDK_HOME", &ndk);
            if options.use_jolt {
                let jolt = match config.validate_jolt() {
                    Ok(path) => path,
                    Err(e) => return format!("Jolt path validation failed: {e}"),
                };
                ndk_command.env("JOLT_PHYSICS_DIR", jolt);
            }
            let mut args: Vec<String> = Vec::new();
            if options.android_arm64 {
                args.extend(["-t".into(), "arm64-v8a".into()]);
            }
            if options.android_armv7 {
                args.extend(["-t".into(), "armeabi-v7a".into()]);
            }
            if target == PackageTarget::AndroidTv && options.android_x86_64 {
                args.extend(["-t".into(), "x86_64".into()]);
            }
            args.extend([
                "-o".into(),
                output_dir.join("jniLibs").to_string_lossy().into_owned(),
                "build".into(),
                "-p".into(),
                "voodoo-editor".into(),
                "--lib".into(),
                "--release".into(),
            ]);
            if options.use_jolt {
                args.extend(["--features".into(), "voodoo-physics/jolt-cpp".into()]);
            }
            ndk_command.args(args);
            if let Err(e) = run_package_command(&mut ndk_command, "Android native library build (cargo-ndk)") {
                return e;
            }

            if !options.android_signing {
                return format!(
                    "Android native libraries built in {}. For a Google Play AAB, configure an Android Gradle project and enable signing.",
                    output_dir.join("jniLibs").display()
                );
            }
            let gradle_root = PathBuf::from(config.android_gradle_project.trim());
            if !gradle_root.is_absolute() || !gradle_root.join("app").is_dir() {
                return "Signing requested, but the Android Gradle project path is invalid (expected an absolute path containing app/).".into();
            }
            if config.android_keystore_path.trim().is_empty()
                || !Path::new(config.android_keystore_path.trim()).is_file()
                || config.android_key_alias.trim().is_empty()
                || options.android_keystore_password.is_empty()
            {
                return "Signing requires an existing keystore file, key alias, and keystore password.".into();
            }
            if let Err(e) = copy_package_directory(
                &output_dir.join("jniLibs"),
                &gradle_root.join("app/src/main/jniLibs"),
            ) {
                return e;
            }
            let gradle = if cfg!(windows) { "gradlew.bat" } else { "gradlew" };
            let mut gradle_cmd = if cfg!(windows) {
                let mut c = Command::new("cmd");
                c.args(["/C", gradle, "bundleRelease"]);
                c
            } else {
                let mut c = Command::new("./gradlew");
                c.arg("bundleRelease");
                c
            };
            gradle_cmd.current_dir(&gradle_root);
            if !config.android_sdk_path.trim().is_empty() {
                let sdk = match config.validate_android_sdk() {
                    Ok(path) => path,
                    Err(e) => return format!("Android SDK validation failed: {e}"),
                };
                gradle_cmd.env("ANDROID_HOME", &sdk);
                gradle_cmd.env("ANDROID_SDK_ROOT", &sdk);
            }
            if let Err(e) = run_package_command(&mut gradle_cmd, "Android Gradle bundleRelease") {
                return e;
            }
            let unsigned_aab = gradle_root.join("app/build/outputs/bundle/release/app-release.aab");
            if !unsigned_aab.is_file() {
                return format!("Gradle completed, but AAB was not found at {}", unsigned_aab.display());
            }
            let signed_aab = output_dir.join("voodoo-release.aab");
            let mut signer = Command::new("jarsigner");
            signer
                .arg("-keystore")
                .arg(config.android_keystore_path.trim())
                .arg("-storepass:env")
                .arg("VOODOO_KEYSTORE_PASSWORD")
                .arg("-keypass:env")
                .arg("VOODOO_KEYSTORE_PASSWORD")
                .arg("-signedjar")
                .arg(&signed_aab)
                .arg(&unsigned_aab)
                .arg(config.android_key_alias.trim())
                .env("VOODOO_KEYSTORE_PASSWORD", &options.android_keystore_password);
            if let Err(e) = run_package_command(&mut signer, "Google Play AAB signing") {
                return e;
            }
            let mut verify = Command::new("jarsigner");
            verify.arg("-verify").arg(&signed_aab);
            if let Err(e) = run_package_command(&mut verify, "AAB signature verification") {
                return e;
            }
            format!("Signed Android App Bundle ready for Play Console: {}", signed_aab.display())
        }
        PackageTarget::Web => {
            let emsdk = match config.validate_emsdk() {
                Ok(path) => path,
                Err(e) => return format!("Emscripten SDK validation failed: {e}"),
            };
            command.env("EMSDK", &emsdk);
            let emscripten_bin = emsdk.join("upstream/emscripten");
            // Emscripten 6.0+ ships native .exe launchers on Windows instead
            // of the older .bat wrappers. Support both SDK layouts.
            let find_compiler = |name: &str| {
                let candidates: &[&str] = if cfg!(windows) {
                    &[".exe", ".bat", ""]
                } else {
                    &[""]
                };
                candidates
                    .iter()
                    .map(|suffix| emscripten_bin.join(format!("{name}{suffix}")))
                    .find(|path| path.is_file())
            };
            let Some(emcc) = find_compiler("emcc") else {
                return format!(
                    "Emscripten C compiler not found in {} (checked emcc.exe, emcc.bat and emcc)",
                    emscripten_bin.display()
                );
            };
            let Some(emxx) = find_compiler("em++") else {
                return format!(
                    "Emscripten C++ compiler not found in {} (checked em++.exe, em++.bat and em++)",
                    emscripten_bin.display()
                );
            };
            let Some(emar) = find_compiler("emar") else {
                return format!(
                    "Emscripten archiver not found in {} (checked emar.exe, emar.bat and emar)",
                    emscripten_bin.display()
                );
            };
            // cc-rs build scripts do not reliably resolve Emscripten tools
            // from PATH on Windows. Pass absolute SDK tool paths explicitly.
            for target in ["wasm32-unknown-emscripten", "wasm32_unknown_emscripten"] {
                command.env(format!("CC_{target}"), &emcc);
                command.env(format!("CXX_{target}"), &emxx);
                command.env(format!("AR_{target}"), &emar);
            }
            command.env("CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER", &emxx);
            let old_path = std::env::var_os("PATH").unwrap_or_default();
            let mut paths = vec![emscripten_bin];
            if let Some(node_bin) = std::fs::read_dir(emsdk.join("node"))
                .ok()
                .and_then(|entries| entries.filter_map(Result::ok).map(|entry| entry.path())
                    .map(|version| version.join("bin")).find(|bin| bin.is_dir()))
            {
                paths.push(node_bin);
            }
            paths.extend(std::env::split_paths(&old_path));
            if let Ok(joined) = std::env::join_paths(paths) {
                command.env("PATH", joined);
            }
            command.args([
                "build",
                "-p",
                "voodoo-editor",
                "--target",
                "wasm32-unknown-emscripten",
                "--profile",
                "wasm-release",
            ]);
            if let Err(e) = run_package_command(&mut command, "WebAssembly release build") {
                return e;
            }
            let artifacts = [
                ("voodoo_editor.js", "voodoo-editor.js"),
                ("voodoo_editor.wasm", "voodoo_editor.wasm"),
                ("voodoo_editor.data", "voodoo_editor.data"),
            ];
            for (source_name, output_name) in artifacts {
                let Some(src) = find_package_artifact(&target_dir, source_name) else {
                    return format!(
                        "Build completed, but required Web artifact '{}' was not found under {}",
                        source_name,
                        target_dir.display()
                    );
                };
                if let Err(e) = std::fs::copy(&src, output_dir.join(output_name)) {
                    return format!("Could not copy {}: {e}", src.display());
                }
            }

            let shell_path = workspace.join("web").join("shell.html");
            let shell = match std::fs::read_to_string(&shell_path) {
                Ok(shell) => shell,
                Err(e) => return format!("Could not read Web shell {}: {e}", shell_path.display()),
            };
            let script_tag = r#"<script src="./voodoo-editor.js"></script>"#;
            if !shell.contains("{{{ SCRIPT }}}") {
                return "Web shell is missing the Emscripten script placeholder.".into();
            }
            let shell = shell.replace("{{{ SCRIPT }}}", script_tag);
            if let Err(e) = std::fs::write(output_dir.join("shell.html"), shell) {
                return format!("Could not write Web shell: {e}");
            }

            format!("Web build completed: shell.html, voodoo-editor.js, voodoo_editor.data and voodoo_editor.wasm copied to {}", output_dir.display())
        }
        PackageTarget::Linux => {
            if let Err(error) = linux_package_toolchain_status() {
                return format!("Linux packaging toolchain validation failed: {error}");
            }
            command.args(["build", "-p", "voodoo-editor", "--release"]);
            if !cfg!(target_os = "linux") {
                command.env("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER", "x86_64-linux-gnu-gcc");
                command.args(["--target", "x86_64-unknown-linux-gnu"]);
            }
            if options.use_jolt {
                command.args(["--features", "voodoo-physics/jolt-cpp"]);
            }
            if let Err(e) = run_package_command(&mut command, "Linux x86_64 release build") {
                return e;
            }
            let exe = target_dir
                .join(if cfg!(target_os = "linux") { "release" } else { "x86_64-unknown-linux-gnu/release" })
                .join("voodoo-editor-app");
            let exe = if exe.is_file() {
                exe
            } else if let Some(found) = find_package_artifact(&target_dir, "voodoo-editor-app") {
                found
            } else {
                return format!("Build completed, but Linux executable was not found under {}", target_dir.display());
            };
            let destination = output_dir.join("voodoo-editor");
            if let Err(e) = std::fs::copy(&exe, &destination) {
                return format!("Could not copy Linux executable: {e}");
            }
            let assets = workspace.join("assets");
            if assets.is_dir() {
                if let Err(e) = copy_package_directory(&assets, &output_dir.join("assets")) {
                    return e;
                }
            }
            format!("Linux package ready: {}", destination.display())
        }
        PackageTarget::MacOS => {
            if !cfg!(target_os = "macos") {
                return "macOS packaging requires running the editor on macOS (Xcode / Apple SDK linker required).".into();
            }
            command.args(["build", "-p", "voodoo-editor", "--release"]);
            if options.use_jolt {
                command.args(["--features", "voodoo-physics/jolt-cpp"]);
            }
            if let Err(e) = run_package_command(&mut command, "macOS release build") {
                return e;
            }
            let exe = target_dir.join("release").join("voodoo-editor-app");
            let exe = if exe.is_file() {
                exe
            } else if let Some(found) = find_package_artifact(&target_dir, "voodoo-editor-app") {
                found
            } else {
                return format!("Build completed, but macOS executable was not found under {}", target_dir.display());
            };
            let app_bundle = output_dir.join("VoodooRust.app");
            let contents_dir = app_bundle.join("Contents");
            let macos_dir = contents_dir.join("MacOS");
            let resources_dir = contents_dir.join("Resources");
            if let Err(e) = std::fs::create_dir_all(&macos_dir) {
                return format!("Could not create macOS app bundle directory: {e}");
            }
            if let Err(e) = std::fs::create_dir_all(&resources_dir) {
                return format!("Could not create macOS Resources directory: {e}");
            }
            let bundle_exe = macos_dir.join("voodoo-editor");
            if let Err(e) = std::fs::copy(&exe, &bundle_exe) {
                return format!("Could not copy macOS executable: {e}");
            }
            let desktop_cfg = output_dir.join("voodoo.desktop.config.json");
            if desktop_cfg.is_file() {
                let _ = std::fs::copy(&desktop_cfg, macos_dir.join("voodoo.desktop.config.json"));
            }
            let info_plist = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleExecutable</key>
    <string>voodoo-editor</string>
    <key>CFBundleIdentifier</key>
    <string>com.voodoorust.editor</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Voodoo Rust</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
"#;
            if let Err(e) = std::fs::write(contents_dir.join("Info.plist"), info_plist) {
                return format!("Could not write macOS Info.plist: {e}");
            }
            let assets = workspace.join("assets");
            if assets.is_dir() {
                if let Err(e) = copy_package_directory(&assets, &resources_dir.join("assets")) {
                    return e;
                }
            }
            format!("macOS app bundle ready: {}", app_bundle.display())
        }
        PackageTarget::SteamDeck => {
            command.args(["build", "-p", "voodoo-editor", "--release"]);
            if !cfg!(target_os = "linux") {
                command.args(["--target", "x86_64-unknown-linux-gnu"]);
            }
            if options.use_jolt {
                command.args(["--features", "voodoo-physics/jolt-cpp"]);
            }
            if let Err(e) = run_package_command(&mut command, "Steam Deck / Linux release build") {
                return e;
            }
            let exe = target_dir
                .join(if cfg!(target_os = "linux") { "release" } else { "x86_64-unknown-linux-gnu/release" })
                .join("voodoo-editor-app");
            let exe = if exe.is_file() {
                exe
            } else if let Some(found) = find_package_artifact(&target_dir, "voodoo-editor-app") {
                found
            } else {
                return format!("Build completed, but Linux executable was not found under {}", target_dir.display());
            };
            let destination = output_dir.join("voodoo-editor");
            if let Err(e) = std::fs::copy(&exe, &destination) {
                return format!("Could not copy executable: {e}");
            }
            let assets = workspace.join("assets");
            if assets.is_dir() {
                if let Err(e) = copy_package_directory(&assets, &output_dir.join("assets")) {
                    return e;
                }
            }
            format!("Steam Deck / Linux package ready: {}", destination.display())
        }
        PackageTarget::RaspberryPi => {
            if !cfg!(target_os = "linux") && !cfg!(target_os = "windows") {
                return "Raspberry Pi packaging requires a Linux or Windows build host.".into();
            }
            let target = "aarch64-unknown-linux-gnu";
            let linker = if cfg!(target_arch = "aarch64") {
                "cc"
            } else {
                "aarch64-linux-gnu-gcc"
            };
            if Command::new(linker).arg("--version").output().is_err() {
                return format!(
                    "Raspberry Pi cross-compiler not found. Install {linker} and the Rust target with: rustup target add {target}"
                );
            }
            command.env("CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER", linker);
            command.args(["build", "-p", "voodoo-editor", "--release", "--target", target]);
            if options.use_jolt {
                command.args(["--features", "voodoo-physics/jolt-cpp"]);
            }
            if let Err(e) = run_package_command(&mut command, "Raspberry Pi ARM64 release build") {
                return e;
            }
            let exe = target_dir.join(target).join("release").join("voodoo-editor-app");
            if !exe.is_file() {
                return format!("Build completed, but Raspberry Pi executable was not found: {}", exe.display());
            }
            let destination = output_dir.join("voodoo-editor");
            if let Err(e) = std::fs::copy(&exe, &destination) {
                return format!("Could not copy Raspberry Pi executable: {e}");
            }
            let assets = workspace.join("assets");
            if assets.is_dir() {
                if let Err(e) = copy_package_directory(&assets, &output_dir.join("assets")) {
                    return e;
                }
            }
            format!("Raspberry Pi 4/5 ARM64 package ready: {}", destination.display())
        }
    }
}

fn decode_model_bytes(asset_path: &str, bytes: &[u8]) -> Result<SceneImport, GltfError> {
    let lower = asset_path.trim().to_ascii_lowercase();
    if lower.ends_with(".obj") {
        load_obj_bytes(bytes)
    } else if lower.ends_with(".ply") {
        load_ply_bytes(bytes)
    } else {
        load_glb_bytes(bytes)
    }
}

struct CachedModelAsset {
    imported: SceneImport,
    mesh_ids: Vec<MeshId>,
    splat_ids: Vec<SplatId>,
    mat_ids: Vec<MaterialId>,
}

struct AppScriptHost<'a> {
    scene: &'a mut Scene,
    physics: &'a mut PhysicsWorld,
    renderer: &'a mut VoodooRenderer,
    rhi: &'a mut dyn RhiDevice,
    imported_animations: &'a mut Vec<(AnimationClip, Vec<EntityId>)>,
    hierarchy_hidden_entities: &'a mut HashSet<EntityId>,
    imported_asset_cache: &'a mut HashMap<String, CachedModelAsset>,
    mesh_hull_points: &'a mut HashMap<MeshId, Vec<[f32; 3]>>,
    mesh_buckets: &'a mut HashMap<MeshId, GeometryBucket>,
    assets: &'a AssetRegistry,
    net: &'a mut NetworkSession,
    http_response: Arc<Mutex<HttpResponseState>>,
    controllers: &'a mut ControllerRuntime,
    ui_canvas: &'a mut UiCanvas,
    last_ui_event_name: &'a str,
    last_ui_event_checked: bool,
    last_ui_event_value: f32,
    last_ui_event_kind: u8,
    pointer_entity_slot: usize,
    pointer_world_position: Vec3,
    pointer_distance: f32,
    pointer_is_enter: bool,
    dt: f32,
}

#[derive(Default)]
struct HttpResponseState {
    status: u16,
    body: String,
    success: bool,
    completed: bool,
}

#[cfg(target_os = "emscripten")]
#[unsafe(no_mangle)]
pub extern "C" fn voodoo_http_complete(
    request_id: usize,
    status: i32,
    body: *const c_char,
    success: i32,
) {
    if request_id == 0 {
        return;
    }

    // SAFETY: the browser bridge receives this pointer from Box::into_raw and
    // calls back exactly once when fetch resolves or rejects.
    let response_state = unsafe {
        Box::from_raw(request_id as *mut Arc<Mutex<HttpResponseState>>)
    };
    let body = if body.is_null() {
        String::new()
    } else {
        // SAFETY: the C bridge passes a live, NUL-terminated UTF-8 string for
        // the duration of this callback.
        unsafe { CStr::from_ptr(body) }.to_string_lossy().into_owned()
    };
    if let Ok(mut response) = response_state.lock() {
        response.status = status.clamp(0, u16::MAX as i32) as u16;
        response.body = body;
        response.success = success != 0;
        response.completed = true;
    }
}

impl<'a> AppScriptHost<'a> {
    #[cfg(target_os = "emscripten")]
    fn complete_http_error(
        response_state: &Arc<Mutex<HttpResponseState>>,
        message: &str,
    ) {
        if let Ok(mut response) = response_state.lock() {
            response.status = 0;
            response.body = message.to_owned();
            response.success = false;
            response.completed = true;
        }
    }

    fn spawn_glb_internal(
        &mut self,
        asset_path: &str,
        name: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
    ) -> usize {
        let cache_key = asset_path.trim().to_ascii_lowercase();
        if !self.imported_asset_cache.contains_key(&cache_key) {
            let Some(bytes) = self.assets.read_bytes(asset_path) else {
                log::warn!("[VisualScript] Asset not found in assets/: {asset_path}");
                return 0;
            };
            let Ok(imported) = decode_model_bytes(asset_path, &bytes) else {
                log::warn!("[VisualScript] Failed to decode model asset: {asset_path}");
                return 0;
            };

            let mat_ids: Vec<_> = imported
                .materials
                .iter()
                .map(|m| self.renderer.push_material(self.rhi, m))
                .collect();
            let mesh_ids: Vec<_> = imported
                .meshes
                .iter()
                .map(|m| {
                    let id = self.renderer.geometry.push_geometry(&m.geometry);
                    let pts: Vec<[f32; 3]> =
                        m.geometry.vertices.iter().map(|v| v.position).collect();
                    self.mesh_hull_points.insert(id, pts);
                    self.mesh_buckets.insert(id, m.geometry.clone());
                    id
                })
                .collect();
            let splat_ids: Vec<_> = imported
                .splats
                .iter()
                .map(|s| self.renderer.splats.push_cloud(&s.splats, s.bounds))
                .collect();
            self.imported_asset_cache.insert(
                cache_key.clone(),
                CachedModelAsset {
                    imported,
                    mesh_ids,
                    splat_ids,
                    mat_ids,
                },
            );
        }
        let Some(cached) = self.imported_asset_cache.get(&cache_key) else {
            return 0;
        };

        let root_rot = Quat::from_euler(
            EulerRot::XYZ,
            rot_deg.x.to_radians(),
            rot_deg.y.to_radians(),
            rot_deg.z.to_radians(),
        );
        let mut node_entities: Vec<Option<EntityId>> = vec![None; cached.imported.nodes.len()];
        let mut root_eid: Option<EntityId> = None;

        for (idx, node) in cached.imported.nodes.iter().enumerate() {
            let parent_eid = node
                .parent
                .and_then(|p| node_entities.get(p).copied().flatten());
            let mut tr = node.transform;
            let entity_name = if parent_eid.is_none() && !name.is_empty() {
                tr.translation += pos;
                tr.rotation = (root_rot * tr.rotation).normalize();
                tr.scale *= scale;
                name.to_string()
            } else {
                node.name.clone()
            };

            let eid = self.scene.spawn_entity(entity_name, tr, parent_eid);
            if root_eid.is_none() {
                root_eid = Some(eid);
            }
            node_entities[idx] = Some(eid);
            for &mi in &node.mesh_indices {
                let mesh_id = cached.mesh_ids[mi];
                let mat_id = cached.mat_ids
                    [cached.imported.meshes[mi].material_index.min(cached.mat_ids.len() - 1)];
                let bounds = cached.imported.meshes[mi].geometry.bounds;
                self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
            }
            for &si in &node.splat_indices {
                let splat_id = cached.splat_ids[si];
                let bounds = cached.imported.splats[si].bounds;
                self.scene.attach_splat(eid, splat_id, bounds);
            }
        }

        for (idx, node) in cached.imported.nodes.iter().enumerate() {
            if node.parent.is_some() {
                if let Some(Some(eid)) = node_entities.get(idx) {
                    self.hierarchy_hidden_entities.insert(*eid);
                }
            }
        }
        let resolved_entities: Vec<EntityId> = node_entities
            .into_iter()
            .map(|e| e.unwrap_or_default())
            .collect();
        for l in &cached.imported.lights {
            self.scene.lights.insert(*l);
        }
        for clip in &cached.imported.animations {
            self.imported_animations
                .push((clip.clone(), resolved_entities.clone()));
        }

        root_eid
            .and_then(|eid| self.scene.transforms.slot_of(eid))
            .unwrap_or(0)
    }
}

impl<'a> EngineScriptHost for AppScriptHost<'a> {
    fn time_sec(&self) -> f32 {
        self.scene.time_sec
    }
    fn delta_time(&self) -> f32 {
        self.dt
    }

    fn get_scene_object(&self, name: &str) -> (usize, bool) {
        let trimmed = name.trim();
        if trimmed.is_empty() || trimmed == "*" {
            return (0, !self.scene.transforms.is_empty());
        }
        if let Some(eid) = self.scene.find_entity_by_name(trimmed) {
            if let Some(slot) = self.scene.transforms.slot_of(eid) {
                return (slot, true);
            }
        }
        (0, false)
    }

    fn get_entity_count(&self) -> usize {
        self.scene.transforms.len()
    }

    fn get_position(&self, slot: usize) -> Vec3 {
        if slot >= self.scene.transforms.len() {
            return Vec3::ZERO;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.scene
            .transforms
            .local(eid)
            .map(|t| t.translation)
            .unwrap_or(Vec3::ZERO)
    }

    fn get_rotation_euler(&self, slot: usize) -> (Vec3, Vec3) {
        if slot >= self.scene.transforms.len() {
            return (Vec3::ZERO, Vec3::ZERO);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(tr) = self.scene.transforms.local(eid) else {
            return (Vec3::ZERO, Vec3::ZERO);
        };
        let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
        let rad = Vec3::new(rx, ry, rz);
        let deg = Vec3::new(rx.to_degrees(), ry.to_degrees(), rz.to_degrees());
        (deg, rad)
    }

    fn get_scale(&self, slot: usize) -> Vec3 {
        if slot >= self.scene.transforms.len() {
            return Vec3::ONE;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.scene
            .transforms
            .local(eid)
            .map(|t| t.scale)
            .unwrap_or(Vec3::ONE)
    }

    fn get_camera_position(&self) -> Vec3 {
        self.scene.camera.position
    }

    fn get_sun_intensity(&self) -> f32 {
        self.scene
            .lights
            .iter()
            .next()
            .map(|(_, l)| l.intensity)
            .unwrap_or(4.5)
    }

    fn get_pointer_hit(&self) -> (usize, Vec3, f32, bool) {
        (
            self.pointer_entity_slot,
            self.pointer_world_position,
            self.pointer_distance,
            self.pointer_is_enter,
        )
    }

    fn set_position(&mut self, slot: usize, pos: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = pos;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn translate_entity(&mut self, slot: usize, delta: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation += delta;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn rotate_entity(&mut self, slot: usize, axis: Vec3, angle_rad: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let n = axis.normalize_or_zero();
            if n.length_squared() > 1e-6 {
                tr.rotation = (Quat::from_axis_angle(n, angle_rad) * tr.rotation).normalize();
                self.scene.transforms.set_local(eid, tr);
            }
        }
    }

    fn set_rotation_euler(&mut self, slot: usize, deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.rotation = Quat::from_euler(
                EulerRot::XYZ,
                deg.x.to_radians(),
                deg.y.to_radians(),
                deg.z.to_radians(),
            );
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn rotate_euler(&mut self, slot: usize, delta_deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let dq = Quat::from_euler(
                EulerRot::XYZ,
                delta_deg.x.to_radians(),
                delta_deg.y.to_radians(),
                delta_deg.z.to_radians(),
            );
            tr.rotation = (dq * tr.rotation).normalize();
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn look_at(&mut self, slot: usize, target: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            let forward = (target - tr.translation).normalize_or_zero();
            if forward.length_squared() > 1e-6 {
                let mat = Mat4::look_to_rh(Vec3::ZERO, forward, Vec3::Y).inverse();
                let (_, rot, _) = mat.to_scale_rotation_translation();
                tr.rotation = rot.normalize();
                self.scene.transforms.set_local(eid, tr);
            }
        }
    }

    fn set_scale(&mut self, slot: usize, scale: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale = scale;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn scale_entity(&mut self, slot: usize, factor: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale *= factor;
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn add_scale(&mut self, slot: usize, delta: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.scale = (tr.scale + delta).max(Vec3::splat(0.01));
            self.scene.transforms.set_local(eid, tr);
        }
    }

    fn despawn_entity(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.physics.remove_entity(eid);
        self.scene.despawn_entity(eid);
    }

    fn add_mesh(
        &mut self,
        name: &str,
        source: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
        color: Vec3,
        metallic: f32,
        roughness: f32,
    ) -> usize {
        let lower = source.trim().to_ascii_lowercase();
        if lower.ends_with(".glb")
            || lower.ends_with(".gltf")
            || lower.ends_with(".obj")
            || lower.ends_with(".ply")
        {
            return self.spawn_glb_internal(source, name, pos, rot_deg, scale);
        }
        if lower.ends_with(".json") {
            return self.add_json_terrain(source, pos, true);
        }

        let bucket = match lower.as_str() {
            "sphere" | "pbr_sphere" => create_pbr_sphere(1.0, 24, 36),
            "plane" | "quad" => create_plane(10.0, 8),
            "sprite_quad" | "sprite" => create_sprite_quad(1.5, 1.5),
            "torus" | "ring" => create_torus(1.15, 0.36, 32, 18),
            "torus_knot" | "knot" => create_torus_knot(3, 5, 0.45, 0.22, 64, 16),
            "cylinder" => create_cylinder(0.65, 0.65, 2.0, 28),
            "cone" => create_cone(0.85, 2.0, 28),
            "capsule" => create_capsule(0.55, 0.85, 14, 24),
            "icosphere" | "ico" => create_icosphere(1.0, 2),
            "terrain" | "terrain_grid" => create_terrain_grid(14.0, 24, 2.5, 1.0),
            _ => create_box(Vec3::splat(0.75)),
        };

        let bounds = bucket.bounds;
        let hull_pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh_id = self.renderer.geometry.push_geometry(&bucket);
        self.mesh_hull_points.insert(mesh_id, hull_pts);
        self.mesh_buckets.insert(mesh_id, bucket);

        let mat_id = self.renderer.push_material(
            self.rhi,
            &PbrMaterialAsset {
                name: format!("{name}_Mat"),
                base_color: [color.x, color.y, color.z, 1.0],
                metallic: metallic.clamp(0.0, 1.0),
                roughness: roughness.clamp(0.04, 1.0),
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let entity_name = if name.trim().is_empty() {
            format!("Mesh_{}", self.scene.entities.len())
        } else {
            name.trim().to_string()
        };
        let tr = Transform {
            translation: pos,
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                rot_deg.x.to_radians(),
                rot_deg.y.to_radians(),
                rot_deg.z.to_radians(),
            ),
            scale,
        };
        let eid = self.scene.spawn_entity(entity_name, tr, None);
        self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
        self.scene.transforms.slot_of(eid).unwrap_or(0)
    }

    fn add_glb(
        &mut self,
        asset_path: &str,
        name: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
    ) -> usize {
        self.spawn_glb_internal(asset_path, name, pos, rot_deg, scale)
    }

    fn add_ply_splat(
        &mut self,
        asset_path: &str,
        name: &str,
        pos: Vec3,
        rot_deg: Vec3,
        scale: Vec3,
        splat_scale: f32,
    ) -> usize {
        let slot = self.spawn_glb_internal(asset_path, name, pos, rot_deg, scale);
        if slot < self.scene.transforms.len() {
            let eid = self.scene.transforms.entity_at_slot(slot);
            for inst in &mut self.scene.splat_instances {
                if inst.entity == eid {
                    inst.splat_scale = splat_scale.max(0.01);
                }
            }
        }
        slot
    }

    fn set_splat_scale(&mut self, slot: usize, splat_scale: f32, opacity_scale: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        for inst in &mut self.scene.splat_instances {
            if inst.entity == eid {
                inst.splat_scale = splat_scale.max(0.01);
                inst.opacity_scale = opacity_scale.clamp(0.0, 2.0);
            }
        }
    }

    fn add_json_terrain(
        &mut self,
        asset_path: &str,
        pos: Vec3,
        convex_hull_collider: bool,
    ) -> usize {
        let Some(json_str) = self.assets.read_text(asset_path) else {
            log::warn!("[VisualScript] Terrain JSON not found in assets/: {asset_path}");
            return 0;
        };
        let Ok(mut doc) = import_blocking_volumes_json(&json_str) else {
            log::warn!("[VisualScript] Invalid blocking-volumes-v1 JSON: {asset_path}");
            return 0;
        };
        for t in &mut doc.terrains {
            t.position[0] += pos.x;
            t.position[1] += pos.y;
            t.position[2] += pos.z;
        }
        for v in &mut doc.volumes {
            v.position[0] += pos.x;
            v.position[1] += pos.y;
            v.position[2] += pos.z;
            if convex_hull_collider {
                v.physics.enabled = true;
            }
        }
        spawn_blocking_volumes_document(
            self.rhi,
            self.renderer,
            self.scene,
            self.physics,
            self.mesh_hull_points,
            &doc,
        )
    }

    fn add_volumetric_light(
        &mut self,
        kind: u32,
        pos: Vec3,
        dir: Vec3,
        color: Vec3,
        intensity: f32,
        range: f32,
        scattering: f32,
        casts_shadows: bool,
    ) {
        let parsed_kind = match kind {
            0 => LightKind::Directional,
            1 => LightKind::Point,
            _ => LightKind::Spot,
        };
        self.scene.lights.insert(LightData {
            kind: parsed_kind,
            position: pos,
            direction: dir.normalize_or_zero(),
            color,
            intensity: intensity.max(0.0),
            range: range.max(0.5),
            inner_cone_cos: 0.92,
            outer_cone_cos: 0.78,
            casts_shadows,
            volumetric_scattering: scattering.max(0.0),
        });
    }

    fn add_reflection_probe(
        &mut self,
        pos: Vec3,
        extents: Vec3,
        intensity: f32,
        parallax_corrected: bool,
    ) {
        self.scene.probes.insert(ReflectionProbeData {
            position: pos,
            box_extents: extents.max(Vec3::splat(1.0)),
            intensity: intensity.max(0.0),
            parallax_corrected,
        });
    }

    fn set_vertex_anim(&mut self, slot: usize, mode: u32, speed: f32, amp: f32, freq: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let parsed = match mode {
            1 => VertexAnimMode::Wave,
            2 => VertexAnimMode::Tornado,
            3 => VertexAnimMode::Pulse,
            4 => VertexAnimMode::FlagFlutter,
            5 => VertexAnimMode::MorphTarget,
            _ => VertexAnimMode::None,
        };
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.mode = parsed;
                inst.vertex_anim.speed = speed;
                inst.vertex_anim.amplitude = amp;
                inst.vertex_anim.frequency = freq;
            }
        }
    }

    fn set_morph_weight(&mut self, slot: usize, weight: f32) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.morph_weight = weight.clamp(0.0, 1.0);
                if inst.vertex_anim.morph_base_vertex >= 0 {
                    inst.vertex_anim.mode = VertexAnimMode::MorphTarget;
                }
            }
        }
    }

    fn apply_impulse(&mut self, slot: usize, impulse: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.physics.apply_impulse(eid, impulse);
    }

    fn add_convex_hull_collider(
        &mut self,
        slot: usize,
        motion: u32,
        mass: f32,
        restitution: f32,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let tr = self.scene.transforms.local(eid).unwrap_or_default();
        let points = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .and_then(|i| self.mesh_hull_points.get(&i.mesh))
            .cloned()
            .unwrap_or_else(|| {
                vec![
                    [-0.5, -0.5, -0.5],
                    [0.5, -0.5, -0.5],
                    [0.5, 0.5, -0.5],
                    [-0.5, 0.5, -0.5],
                    [-0.5, -0.5, 0.5],
                    [0.5, -0.5, 0.5],
                    [0.5, 0.5, 0.5],
                    [-0.5, 0.5, 0.5],
                ]
            });
        let motion_ty = match motion {
            0 => MotionType::Static,
            1 => MotionType::Kinematic,
            _ => MotionType::Dynamic,
        };
        self.physics.add_body(
            eid,
            tr,
            BodyDesc {
                shape: BodyShape::ConvexHull {
                    points,
                    max_convex_radius: 0.05,
                },
                motion: motion_ty,
                mass: mass.max(0.1),
                restitution: restitution.clamp(0.0, 1.0),
            },
        );
    }

    fn physics_switch_to_kinematic(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        self.physics.switch_to_kinematic(eid);
    }

    fn physics_switch_to_rigidbody(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(tr) = self.scene.transforms.local(eid) {
            self.physics
                .set_body_transform(eid, tr.translation, tr.rotation);
        }
        self.physics.switch_to_rigidbody(eid);
    }

    fn physics_switch_to_static(&mut self, slot: usize) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(tr) = self.scene.transforms.local(eid) {
            self.physics
                .set_body_transform(eid, tr.translation, tr.rotation);
        }
        self.physics.switch_to_static(eid);
    }

    fn physics_move_kinematic(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let rot = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = pos;
            tr.rotation = rot;
            self.scene.transforms.set_local(eid, tr);
        }
        self.physics.move_kinematic(eid, pos, rot, self.dt);
    }

    fn physics_get_motion(&self, slot: usize) -> (u32, bool, bool) {
        if slot >= self.scene.transforms.len() {
            return (0, false, false);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        match self.physics.motion_type(eid) {
            Some(MotionType::Kinematic) => (1, true, false),
            Some(MotionType::Dynamic) => (2, false, true),
            _ => (0, false, false),
        }
    }

    fn add_kinematic_box(&mut self, slot: usize, role: u32, half_extents: Vec3) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let tr = self.scene.transforms.local(eid).unwrap_or_default();
        let tag = self
            .scene
            .entities
            .get(eid)
            .map(|m| m.name.clone())
            .unwrap_or_else(|| format!("Kinematic_{slot}"));
        let role_enum = match role {
            1 => KinematicRole::TriggerZone,
            2 => KinematicRole::Mover,
            _ => KinematicRole::StaticBlocker,
        };
        let layer = match role_enum {
            KinematicRole::StaticBlocker => 0x1,
            KinematicRole::Mover => 0x2,
            KinematicRole::TriggerZone => 0x4,
        };
        self.scene.kinematic.remove_by_entity(eid);
        self.scene.kinematic.register(KinematicCollider {
            entity: Some(eid),
            tag,
            center: tr.translation,
            half_extents: half_extents.abs().max(Vec3::splat(0.01)),
            role: role_enum,
            layer,
            mask: u32::MAX,
            enabled: true,
            grounded: false,
            step_height: if role_enum == KinematicRole::Mover {
                0.35
            } else {
                0.0
            },
            last_hit_normal: Vec3::ZERO,
        });
    }

    fn kinematic_move_and_slide(&mut self, slot: usize, delta: Vec3) -> (bool, bool) {
        if slot >= self.scene.transforms.len() {
            return (false, false);
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(kid) = self.scene.kinematic.find_by_entity(eid) else {
            return (false, false);
        };
        let res = self.scene.kinematic.move_and_slide(kid, delta);
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation = res.new_center;
            self.scene.transforms.set_local(eid, tr);
        }
        (res.grounded, res.hit_wall)
    }

    fn kinematic_raycast(&self, origin: Vec3, dir: Vec3, max_dist: f32) -> (bool, f32, Vec3) {
        if let Some(hit) = self
            .scene
            .kinematic
            .raycast_aabb(origin, dir, max_dist, u32::MAX, None)
        {
            (true, hit.distance, hit.point)
        } else {
            (false, max_dist, Vec3::ZERO)
        }
    }

    fn kinematic_overlap_check(
        &self,
        center: Vec3,
        half_extents: Vec3,
        mask: u32,
    ) -> (bool, usize) {
        let query = Aabb::from_center_half_extents(
            center,
            half_extents.abs().max(Vec3::splat(0.01)),
        );
        let effective_mask = if mask == 0 { u32::MAX } else { mask };
        let hits = self.scene.kinematic.overlap_aabb(query, effective_mask, None);
        (!hits.is_empty(), hits.len())
    }

    fn set_material(
        &mut self,
        slot: usize,
        color: Vec3,
        alpha: f32,
        metallic: f32,
        roughness: f32,
        emissive: Vec3,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        if let Some(mat_id) = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .map(|i| i.material)
        {
            self.renderer.update_material(
                self.rhi,
                mat_id,
                [
                    color.x.clamp(0.0, 1.0),
                    color.y.clamp(0.0, 1.0),
                    color.z.clamp(0.0, 1.0),
                    alpha.clamp(0.0, 1.0),
                ],
                metallic,
                roughness,
                [
                    emissive.x.max(0.0),
                    emissive.y.max(0.0),
                    emissive.z.max(0.0),
                ],
            );
        }
    }

    fn attach_morph_target(&mut self, slot: usize, target_shape: &str) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        let Some(mesh_id) = self
            .scene
            .instances
            .iter()
            .find(|i| i.entity == eid)
            .map(|i| i.mesh)
        else {
            return;
        };
        let lower = target_shape.trim().to_ascii_lowercase();
        let target_bucket = match lower.as_str() {
            "sphere" | "pbr_sphere" => create_pbr_sphere(1.0, 24, 36),
            "box" | "cube" => create_box(Vec3::splat(0.85)),
            "torus" | "ring" => create_torus(1.15, 0.36, 32, 18),
            "cylinder" => create_cylinder(0.65, 0.65, 2.0, 28),
            "cone" => create_cone(0.85, 2.0, 28),
            "capsule" => create_capsule(0.55, 0.85, 14, 24),
            "icosphere" | "ico" => create_icosphere(1.0, 2),
            _ => create_torus_knot(3, 5, 0.45, 0.22, 64, 16),
        };
        let fallback_src = create_pbr_sphere(1.0, 20, 28);
        let src = self.mesh_buckets.get(&mesh_id).unwrap_or(&fallback_src);
        let morphed = build_morph_to_target(src, &target_bucket);
        let morph_base = self.renderer.geometry.push_morph_target(&morphed);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.vertex_anim.morph_base_vertex = morph_base;
                inst.vertex_anim.mode = VertexAnimMode::MorphTarget;
            }
        }
    }

    fn set_camera_mode(&mut self, mode: u32, ortho_height: f32) {
        let next = match mode {
            1 => ControllerKind::FirstPerson,
            2 => ControllerKind::Ortho2D,
            3 => ControllerKind::ThirdPerson,
            4 => ControllerKind::FlyMachine,
            5 => ControllerKind::Platformer2D,
            6 => ControllerKind::Cinematic,
            _ => ControllerKind::Orbit,
        };
        if next == ControllerKind::Cinematic {
            self.controllers.cinematic.play();
            if !self.controllers.cinematic.playing {
                return;
            }
        } else {
            self.controllers.cinematic.stop();
        }
        self.controllers.active = next;
        self.controllers.ortho_height = ortho_height.max(1.0);
    }

    fn switch_controller(&mut self, name: &str) {
        let next = ControllerKind::from_name(name);
        if next == ControllerKind::Cinematic {
            self.controllers.cinematic.play();
            if !self.controllers.cinematic.playing {
                return;
            }
        } else {
            self.controllers.cinematic.stop();
        }
        self.controllers.active = next;
    }

    fn set_sprite_anim(
        &mut self,
        slot: usize,
        enabled: bool,
        cols: u32,
        rows: u32,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
        billboard_y: bool,
    ) {
        if slot >= self.scene.transforms.len() {
            return;
        }
        let eid = self.scene.transforms.entity_at_slot(slot);
        for inst in &mut self.scene.instances {
            if inst.entity == eid {
                inst.sprite.enabled = enabled;
                inst.sprite.cols = cols.max(1);
                inst.sprite.rows = rows.max(1);
                inst.sprite.start_frame = start_frame;
                inst.sprite.frame_count = frame_count.max(1);
                inst.sprite.fps = fps.max(0.0);
                inst.sprite.flip_x = flip_x;
                inst.sprite.billboard_y = billboard_y;
            }
        }
    }

    fn set_texture(&mut self, slot: usize, asset_path: &str, cols: u32, rows: u32) {
        let Some(bytes) = self.assets.read_bytes(asset_path) else {
            log::warn!("[VisualScript] Texture not found in assets/: {asset_path}");
            return;
        };
        let Ok(decoded) = image::load_from_memory(&bytes) else {
            log::warn!(
                "[VisualScript] Failed decoding texture assets/{asset_path} (supported: PNG/WebP)"
            );
            return;
        };
        let rgba = decoded.to_rgba8();
        self.renderer
            .upload_sprite_atlas(self.rhi, rgba.width(), rgba.height(), rgba.as_raw());
        if slot < self.scene.transforms.len() {
            let eid = self.scene.transforms.entity_at_slot(slot);
            for inst in &mut self.scene.instances {
                if inst.entity == eid {
                    inst.sprite.enabled = true;
                    inst.sprite.cols = cols.max(1);
                    inst.sprite.rows = rows.max(1);
                }
            }
        }
    }

    fn load_bvh_anim(
        &mut self,
        slot: usize,
        asset_path: &str,
        speed: f32,
        _looping: bool,
    ) -> f32 {
        let Some(bvh_text) = self.assets.read_text(asset_path) else {
            log::warn!("[VisualScript] BVH asset not found in assets/: {asset_path}");
            return 0.0;
        };
        let Some((joint_names, clip)) = parse_bvh_animation(asset_path, &bvh_text, speed) else {
            log::warn!("[VisualScript] Failed decoding BVH animation: {asset_path}");
            return 0.0;
        };
        let duration = clip.duration_sec;
        if slot >= self.scene.transforms.len() {
            return duration;
        }
        let root_eid = self.scene.transforms.entity_at_slot(slot);
        let mut subtree = vec![root_eid];
        let mut cursor = 0;
        while cursor < subtree.len() {
            let parent = subtree[cursor];
            subtree.extend(self.scene.children_of(parent));
            cursor += 1;
        }
        let resolved_entities: Vec<EntityId> = joint_names
            .iter()
            .enumerate()
            .map(|(idx, jname)| {
                let lower = jname.to_ascii_lowercase();
                subtree
                    .iter()
                    .copied()
                    .find(|eid| {
                        self.scene
                            .entities
                            .get(*eid)
                            .map(|meta| meta.name.eq_ignore_ascii_case(&lower))
                            .unwrap_or(false)
                    })
                    .unwrap_or_else(|| if idx == 0 { root_eid } else { EntityId::default() })
            })
            .collect();
        self.imported_animations.push((clip, resolved_entities));
        duration
    }

    fn set_hiz_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_hiz_occlusion = enabled;
    }
    fn set_ssr_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_ssr = enabled;
    }
    fn set_contact_shadows_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_contact_shadows = enabled;
    }
    fn set_bloom_enabled(&mut self, enabled: bool, strength: f32) {
        self.renderer.settings.enable_bloom = enabled;
        self.renderer.settings.bloom_strength = strength.clamp(0.0, 2.0);
    }
    fn set_planar_water(&mut self, enabled: bool, height: f32, speed: f32) {
        self.renderer.settings.enable_planar_water = enabled;
        let eid = self.scene.ensure_water_plane();
        if let Some(meta) = self.scene.entities.get_mut(eid) {
            meta.active = enabled;
        }
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation.y = height;
            self.scene.transforms.set_local(eid, tr);
        }
        if let Some(w) = self.scene.water.as_mut() {
            w.enabled = enabled;
            w.height = height;
            w.wave_speed = speed.max(0.0);
        }
    }
    fn set_cull_meshlet64(&mut self, meshlet64: bool) {
        self.renderer.settings.cull_mode = if meshlet64 {
            CullModeKind::Meshlet64
        } else {
            CullModeKind::LodBuckets
        };
    }

    fn set_sun_intensity(&mut self, intensity: f32) {
        if let Some((_, sun)) = self.scene.lights.iter_mut().next() {
            sun.intensity = intensity;
        }
    }
    fn set_pcss_softness(&mut self, softness: f32) {
        self.renderer.settings.pcss_softness = softness.clamp(0.1, 5.0);
    }
    fn set_water_height(&mut self, height: f32) {
        let eid = self.scene.ensure_water_plane();
        if let Some(mut tr) = self.scene.transforms.local(eid) {
            tr.translation.y = height;
            self.scene.transforms.set_local(eid, tr);
        }
        if let Some(w) = self.scene.water.as_mut() {
            w.height = height;
        }
    }
    fn set_water_wave_speed(&mut self, speed: f32) {
        let _ = self.scene.ensure_water_plane();
        if let Some(w) = self.scene.water.as_mut() {
            w.wave_speed = speed.max(0.0);
        }
    }
    fn set_bloom_strength(&mut self, strength: f32) {
        self.renderer.settings.bloom_strength = strength.clamp(0.0, 2.0);
    }
    fn set_exposure(&mut self, exposure: f32) {
        self.renderer.settings.exposure = exposure.clamp(0.1, 4.0);
    }
    fn set_post_processing_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_postfx = enabled;
    }
    fn set_fxaa_enabled(&mut self, enabled: bool) {
        self.renderer.settings.enable_fxaa = enabled;
    }
    fn set_motion_blur_enabled(&mut self, enabled: bool, strength: f32) {
        self.renderer.settings.enable_motion_blur = enabled;
        self.renderer.settings.motion_blur_strength = strength.clamp(0.0, 2.0);
    }
    fn set_motion_blur_strength(&mut self, strength: f32) {
        self.renderer.settings.motion_blur_strength = strength.clamp(0.0, 2.0);
    }
    fn configure_post_processing(
        &mut self,
        enabled: bool,
        bloom: bool,
        fxaa: bool,
        motion_blur: bool,
    ) {
        self.renderer.settings.enable_postfx = enabled;
        self.renderer.settings.enable_bloom = bloom;
        self.renderer.settings.enable_fxaa = fxaa;
        self.renderer.settings.enable_motion_blur = motion_blur;
    }
    fn set_camera_fov(&mut self, fov_deg: f32) {
        self.scene.camera.fov_y_rad = fov_deg.clamp(25.0, 115.0).to_radians();
    }
    fn send_impulse_rpc(&mut self, slot: usize, impulse: Vec3) {
        self.net.send_packet(&ReplicationPacket::ApplyImpulseRpc {
            entity_slot: slot as u32,
            impulse: impulse.to_array(),
        });
    }

    fn net_connect(&mut self, url: &str, room: &str) {
        self.net.connect(url, room);
    }

    fn fetch_url(&mut self, method: &str, url: &str, body: &str, content_type: &str) {
        let method_name = method.trim().to_ascii_uppercase();
        if method_name.is_empty()
            || !method_name.chars().all(|ch| {
                ch.is_ascii_alphanumeric() || "!#$%&'*+-.^`|~".contains(ch)
            })
        {
            if let Ok(mut response) = self.http_response.lock() {
                response.status = 0;
                response.body = "Invalid HTTP method".into();
                response.success = false;
                response.completed = true;
            }
            return;
        }
        if url.trim().is_empty() {
            if let Ok(mut response) = self.http_response.lock() {
                response.status = 0;
                response.body = "URL cannot be empty".into();
                response.success = false;
                response.completed = true;
            }
            return;
        }
        if let Ok(mut response) = self.http_response.lock() {
            response.status = 0;
            response.body.clear();
            response.success = false;
            response.completed = false;
        }

        let response_state = Arc::clone(&self.http_response);

        #[cfg(not(target_os = "emscripten"))]
        {
            let method = match ehttp::Method::parse(&method_name) {
                Ok(method) => method,
                Err(error) => {
                    if let Ok(mut response) = response_state.lock() {
                        response.status = 0;
                        response.body = format!("Invalid HTTP method: {error}");
                        response.success = false;
                        response.completed = true;
                    }
                    return;
                }
            };
            let include_body = method.contains_body();
            let mut request = ehttp::Request::new(method, url, ehttp::Headers::default())
                .with_timeout(Some(std::time::Duration::from_secs(15)));
            if include_body {
                request = request
                    .with_body(body.as_bytes().to_vec())
                    .with_header("Content-Type", content_type);
            }
            ehttp::fetch(request, move |result| {
                if let Ok(mut response) = response_state.lock() {
                    match result {
                        Ok(result) => {
                            response.status = result.status;
                            response.body = result
                                .text()
                                .map(str::to_owned)
                                .unwrap_or_else(|| String::from_utf8_lossy(&result.bytes).into_owned());
                            response.success = result.ok;
                        }
                        Err(error) => {
                            response.status = 0;
                            response.body = error.to_string();
                            response.success = false;
                        }
                    }
                    response.completed = true;
                }
            });
        }

        #[cfg(target_os = "emscripten")]
        {
            use std::ffi::CString;

            let c_method = match CString::new(method_name) {
                Ok(value) => value,
                Err(_) => {
                    Self::complete_http_error(&response_state, "HTTP method contains a null byte");
                    return;
                }
            };
            let c_url = match CString::new(url) {
                Ok(value) => value,
                Err(_) => {
                    Self::complete_http_error(&response_state, "URL contains a null byte");
                    return;
                }
            };
            let c_body = match CString::new(body) {
                Ok(value) => value,
                Err(_) => {
                    Self::complete_http_error(&response_state, "HTTP body contains a null byte");
                    return;
                }
            };
            let c_content_type = match CString::new(content_type) {
                Ok(value) => value,
                Err(_) => {
                    Self::complete_http_error(&response_state, "Content-Type contains a null byte");
                    return;
                }
            };

            // The callback owns this Arc until the browser fetch settles. It remains
            // valid even if the editor state that initiated the request is dropped.
            let request_id = Box::into_raw(Box::new(response_state)) as usize;
            voodoo_net::emscripten_http_fetch(
                &c_method,
                &c_url,
                &c_body,
                &c_content_type,
                request_id,
                15_000,
            );
        }
    }

    fn get_http_response(&self) -> (u16, String, bool, bool) {
        self.http_response
            .lock()
            .map(|response| {
                (
                    response.status,
                    response.body.clone(),
                    response.success,
                    response.completed,
                )
            })
            .unwrap_or_default()
    }

    fn net_get_peers(&self) -> (usize, bool) {
        (self.net.connected_peers(), self.net.is_connected())
    }

    fn net_activate_full_pos_rot(&mut self, slot: usize, enabled: bool, rate_hz: f32) {
        let mask = if enabled {
            NetEmitMask::POS_AND_ROT
        } else {
            NetEmitMask::NONE
        };
        self.net.set_entity_sync(slot as u32, mask, rate_hz);
    }

    fn net_set_entity_sync(
        &mut self,
        slot: usize,
        pos: bool,
        rot: bool,
        scale: bool,
        anim: bool,
        sprite: bool,
        material: bool,
        rate_hz: f32,
    ) {
        self.net.set_entity_sync_flags(
            slot as u32,
            pos,
            rot,
            scale,
            anim,
            sprite,
            material,
            rate_hz,
        );
    }

    fn net_emit_position(&mut self, slot: usize, pos: Vec3) {
        self.net.emit_position(slot as u32, pos.to_array());
    }

    fn net_emit_rotation(&mut self, slot: usize, euler_deg: Vec3) {
        let q = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        self.net.emit_rotation(slot as u32, q.to_array());
    }

    fn net_emit_scale(&mut self, slot: usize, scale: Vec3) {
        self.net.emit_scale(slot as u32, scale.to_array());
    }

    fn net_emit_transform(&mut self, slot: usize, pos: Vec3, euler_deg: Vec3) {
        let q = Quat::from_euler(
            EulerRot::XYZ,
            euler_deg.x.to_radians(),
            euler_deg.y.to_radians(),
            euler_deg.z.to_radians(),
        );
        self.net
            .emit_transform(slot as u32, pos.to_array(), q.to_array());
    }

    fn net_emit_vertex_anim(
        &mut self,
        slot: usize,
        mode: u32,
        speed: f32,
        amp: f32,
        freq: f32,
        morph_weight: f32,
    ) {
        self.net
            .emit_vertex_anim(slot as u32, mode, speed, amp, freq, morph_weight);
    }

    fn net_emit_sprite_anim(
        &mut self,
        slot: usize,
        enabled: bool,
        start_frame: u32,
        frame_count: u32,
        fps: f32,
        flip_x: bool,
    ) {
        self.net
            .emit_sprite_anim(slot as u32, enabled, start_frame, frame_count, fps, flip_x);
    }

    fn net_emit_material(
        &mut self,
        slot: usize,
        color: Vec3,
        alpha: f32,
        metallic: f32,
        roughness: f32,
        emissive: Vec3,
    ) {
        self.net.emit_material(
            slot as u32,
            [
                color.x.clamp(0.0, 1.0),
                color.y.clamp(0.0, 1.0),
                color.z.clamp(0.0, 1.0),
                alpha.clamp(0.0, 1.0),
            ],
            metallic,
            roughness,
            [
                emissive.x.max(0.0),
                emissive.y.max(0.0),
                emissive.z.max(0.0),
            ],
        );
    }

    fn get_last_ui_event(&self) -> (String, bool) {
        (self.last_ui_event_name.to_string(), self.last_ui_event_checked)
    }

    fn get_last_ui_event_ex(&self) -> (String, bool, f32, u8) {
        (
            self.last_ui_event_name.to_string(),
            self.last_ui_event_checked,
            self.last_ui_event_value,
            self.last_ui_event_kind,
        )
    }

    fn ui_get_text(&self, name: &str) -> String {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| e.text.clone())
            .unwrap_or_default()
    }

    fn ui_set_text(&mut self, name: &str, text: &str) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.text = text.to_string();
        }
    }

    fn ui_get_switch(&self, name: &str) -> bool {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| e.is_on)
            .unwrap_or(false)
    }

    fn ui_set_switch(&mut self, name: &str, val: bool) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.is_on = val;
        }
    }

    fn ui_get_slider(&self, name: &str) -> f32 {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| e.value)
            .unwrap_or(0.0)
    }

    fn ui_set_slider(&mut self, name: &str, val: f32) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.value = val.clamp(elem.min_val, elem.max_val.max(elem.min_val));
        }
    }

    fn ui_get_visible(&self, name: &str) -> bool {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| e.visible)
            .unwrap_or(false)
    }

    fn ui_set_visible(&mut self, name: &str, visible: bool) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.visible = visible;
        }
    }

    fn ui_get_position(&self, name: &str) -> (f32, f32, f32, f32) {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| (e.x, e.y, e.w, e.h))
            .unwrap_or((0.0, 0.0, 100.0, 40.0))
    }

    fn ui_set_position(&mut self, name: &str, x: f32, y: f32, w: f32, h: f32) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.x = x;
            elem.y = y;
            elem.w = w.max(8.0);
            elem.h = h.max(8.0);
        }
    }

    fn ui_get_font(&self, name: &str) -> (f32, Vec3) {
        self.ui_canvas
            .find_by_name(name)
            .map(|e| (e.font_size, Vec3::new(e.text_color[0], e.text_color[1], e.text_color[2])))
            .unwrap_or((14.0, Vec3::ONE))
    }

    fn ui_set_font(&mut self, name: &str, font_size: f32, color: Vec3) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.font_size = font_size.clamp(6.0, 96.0);
            elem.text_color[0] = color.x.clamp(0.0, 1.0);
            elem.text_color[1] = color.y.clamp(0.0, 1.0);
            elem.text_color[2] = color.z.clamp(0.0, 1.0);
        }
    }

    fn ui_set_color(&mut self, name: &str, bg_color: Vec3, border_color: Vec3) {
        if let Some(elem) = self.ui_canvas.find_by_name_mut(name) {
            elem.bg_color[0] = bg_color.x.clamp(0.0, 1.0);
            elem.bg_color[1] = bg_color.y.clamp(0.0, 1.0);
            elem.bg_color[2] = bg_color.z.clamp(0.0, 1.0);
            elem.border_color[0] = border_color.x.clamp(0.0, 1.0);
            elem.border_color[1] = border_color.y.clamp(0.0, 1.0);
            elem.border_color[2] = border_color.z.clamp(0.0, 1.0);
        }
    }

    fn log_message(&mut self, label: &str, val: &str) {
        log::info!("[VisualScript] {label}: {val}");
    }
}

fn pick_scene_mesh(
    scene: &Scene,
    pointer: egui::Pos2,
    screen_rect: egui::Rect,
) -> Option<(EntityId, usize, Vec3, f32)> {
    let width = screen_rect.width();
    let height = screen_rect.height();
    if width <= 0.0 || height <= 0.0 {
        return None;
    }

    let camera = scene.camera;
    let ndc_x = ((pointer.x - screen_rect.left()) / width) * 2.0 - 1.0;
    let ndc_y = 1.0 - ((pointer.y - screen_rect.top()) / height) * 2.0;
    let forward = camera.forward.normalize_or_zero();
    let right = forward.cross(camera.up).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();
    if forward.length_squared() < 1e-6 || right.length_squared() < 1e-6 {
        return None;
    }

    let (origin, direction) = match camera.projection {
        ProjectionMode::Perspective => {
            let tan_half_fov = (camera.fov_y_rad * 0.5).tan();
            let direction = (forward
                + right * (ndc_x * tan_half_fov * camera.aspect.max(0.01))
                + up * (ndc_y * tan_half_fov))
                .normalize_or_zero();
            (camera.position, direction)
        }
        ProjectionMode::Orthographic => {
            let half_height = (camera.ortho_height * 0.5).max(0.1);
            let origin = camera.position
                + right * (ndc_x * half_height * camera.aspect.max(0.01))
                + up * (ndc_y * half_height);
            (origin, forward)
        }
    };
    if direction.length_squared() < 1e-6 {
        return None;
    }

    let mut closest: Option<(EntityId, usize, Vec3, f32)> = None;
    let mut closest_distance = f32::INFINITY;
    for instance in &scene.instances {
        if !instance.visible
            || !scene.entities.get(instance.entity).map(|meta| meta.active).unwrap_or(false)
        {
            continue;
        }
        let Some(slot) = scene.transforms.slot_of(instance.entity) else {
            continue;
        };
        let Some(world) = scene.transforms.world(instance.entity) else {
            continue;
        };
        let sphere = instance.local_bounds.transformed(world);
        let radius = sphere.radius.max(0.001);
        let offset = origin - sphere.center;
        let b = offset.dot(direction);
        let c = offset.length_squared() - radius * radius;
        let discriminant = b * b - c;
        if discriminant < 0.0 {
            continue;
        }
        let root = discriminant.sqrt();
        let mut distance = -b - root;
        if distance < 0.0 {
            distance = -b + root;
        }
        if distance < 0.0 || distance >= closest_distance {
            continue;
        }
        closest_distance = distance;
        closest = Some((
            instance.entity,
            slot,
            origin + direction * distance,
            distance,
        ));
    }
    for splat_inst in &scene.splat_instances {
        if !splat_inst.visible
            || !scene.entities.get(splat_inst.entity).map(|meta| meta.active).unwrap_or(false)
        {
            continue;
        }
        let Some(slot) = scene.transforms.slot_of(splat_inst.entity) else {
            continue;
        };
        let Some(world) = scene.transforms.world(splat_inst.entity) else {
            continue;
        };
        let sphere = splat_inst.local_bounds.transformed(world);
        let radius = sphere.radius.max(0.001);
        let offset = origin - sphere.center;
        let b = offset.dot(direction);
        let c = offset.length_squared() - radius * radius;
        let discriminant = b * b - c;
        if discriminant < 0.0 {
            continue;
        }
        let root = discriminant.sqrt();
        let mut distance = -b - root;
        if distance < 0.0 {
            distance = -b + root;
        }
        if distance < 0.0 || distance >= closest_distance {
            continue;
        }
        closest_distance = distance;
        closest = Some((
            splat_inst.entity,
            slot,
            origin + direction * distance,
            distance,
        ));
    }
    closest
}

fn spawn_blocking_volumes_document(
    rhi: &mut dyn RhiDevice,
    renderer: &mut VoodooRenderer,
    scene: &mut Scene,
    physics: &mut PhysicsWorld,
    mesh_hull_points: &mut HashMap<MeshId, Vec<[f32; 3]>>,
    doc: &BlockingVolumesDocument,
) -> usize {
    let mut first_slot = 0usize;
    let mut first_set = false;

    for t in &doc.terrains {
        if let Some(old_t) = scene.find_entity_by_name(&t.name) {
            physics.remove_entity(old_t);
            scene.despawn_entity(old_t);
        }
        let bucket = terrain_entry_to_geometry(t);
        let bounds = bucket.bounds;
        let pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh = renderer.geometry.push_geometry(&bucket);
        mesh_hull_points.insert(mesh, pts);

        let mat = renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: t.name.clone(),
                base_color: [0.18, 0.24, 0.22, 1.0],
                metallic: 0.08,
                roughness: 0.44,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let tr = Transform {
            translation: Vec3::from_array(t.position),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                t.rotation_rad[0],
                t.rotation_rad[1],
                t.rotation_rad[2],
            ),
            scale: Vec3::ONE,
        };
        let eid = scene.spawn_entity(&t.name, tr, None);
        scene.attach_mesh(eid, mesh, mat, bounds);
        if !first_set {
            first_slot = scene.transforms.slot_of(eid).unwrap_or(0);
            first_set = true;
        }
    }

    for vol in &doc.volumes {
        if let Some(old_v) = scene.find_entity_by_name(&vol.name) {
            physics.remove_entity(old_v);
            scene.despawn_entity(old_v);
        }
        let half = Vec3::from_array(vol.half_extents);
        let is_sphere = vol.physics.mesh_type.eq_ignore_ascii_case("Sphere");
        let bucket = if is_sphere {
            create_pbr_sphere(half.x.max(0.1), 20, 28)
        } else {
            create_box(half)
        };
        let bounds = bucket.bounds;
        let pts: Vec<[f32; 3]> = bucket.vertices.iter().map(|v| v.position).collect();
        let mesh = renderer.geometry.push_geometry(&bucket);
        mesh_hull_points.insert(mesh, pts);

        let alpha = if vol.is_blend { vol.blend_alpha } else { 1.0 };
        let mat = renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: vol.name.clone(),
                base_color: [
                    vol.ambient_color.r,
                    vol.ambient_color.g,
                    vol.ambient_color.b,
                    alpha,
                ],
                metallic: 0.18,
                roughness: 0.35,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: if vol.is_blend { 1.0 - alpha } else { 0.0 },
            },
        );
        let tr = Transform {
            translation: Vec3::from_array(vol.position),
            rotation: Quat::from_euler(
                EulerRot::XYZ,
                vol.rotation_rad[0],
                vol.rotation_rad[1],
                vol.rotation_rad[2],
            ),
            scale: Vec3::from_array(vol.scale),
        };
        let eid = scene.spawn_entity(&vol.name, tr, None);
        scene.attach_mesh(eid, mesh, mat, bounds);

        if vol.physics.enabled {
            let shape = if is_sphere {
                BodyShape::Sphere {
                    radius: half.x.max(0.1),
                }
            } else {
                BodyShape::Box {
                    half_extents: half * Vec3::from_array(vol.scale),
                }
            };
            physics.add_body(
                eid,
                tr,
                BodyDesc {
                    shape,
                    motion: if vol.physics.mass > 0.0 {
                        MotionType::Dynamic
                    } else {
                        MotionType::Static
                    },
                    mass: vol.physics.mass.max(0.1),
                    restitution: 0.35,
                },
            );
        }
    }

    scene.update_transforms(0.0);
    first_slot
}

pub type AppTickHook = Box<dyn FnMut(&mut VoodooEditorApp, f32)>;
pub type AppGpuTickHook = Box<dyn FnMut(&mut VoodooEditorApp, &mut dyn RhiDevice, f32)>;
pub type AppHudHook = Box<dyn FnMut(&mut VoodooEditorApp, &egui::Context)>;

pub struct VoodooEditorApp {
    pub scene: Scene,
    pub physics: PhysicsWorld,
    pub renderer: VoodooRenderer,
    pub egui_ctx: egui::Context,
    pub egui_renderer: EguiRhiRenderer,
    pub script_vm: ScriptVm,
    http_response: Arc<Mutex<HttpResponseState>>,
    pub node_canvas: NodeCanvasState,
    pub hierarchy: HierarchyUiState,
    pub ui_canvas: UiCanvas,
    pub assets_panel: AssetsPanelState,
    pub gizmo: GizmoState,
    pub project: ProjectState,
    pub assets: AssetRegistry,
    pub mesh_hull_points: HashMap<MeshId, Vec<[f32; 3]>>,
    pub mesh_buckets: HashMap<MeshId, GeometryBucket>,
    pub entity_primitives: HashMap<EntityId, SavedPrimitiveKind>,
    pub entity_physics_desc: HashMap<EntityId, BodyDesc>,
    pub net: NetworkSession,
    pub imported_animations: Vec<(AnimationClip, Vec<EntityId>)>,
    pub hierarchy_hidden_entities: HashSet<EntityId>,
    pub keys: KeyboardState,
    pub controllers: ControllerRuntime,
    pub show_panels: bool,
    pub show_hierarchy: bool,
    pub show_render_panel: bool,
    pub show_node_canvas: bool,
    pub show_assets_panel: bool,
    pub show_about_popup: bool,
    pub show_package_popup: bool,
    pub should_exit: bool,
    pub package_output_dir: String,
    pub package_include_assets: bool,
    pub package_status: String,
    pub dedicated_server_status: String,
    dedicated_server: Option<Child>,
    signaling_log: Vec<String>,
    signaling_log_rx: Option<Receiver<String>>,
    package_config: PackageConfig,
    show_package_config_popup: bool,
    package_target_popup: Option<PackageTarget>,
    package_windows_output: String,
    package_linux_output: String,
    package_macos_output: String,
    package_android_output: String,
    package_web_output: String,
    package_steamdeck_output: String,
    package_android_tv_output: String,
    package_raspberry_pi_output: String,
    can_build_linux: bool,
    linux_toolchain_status: String,
    can_build_macos: bool,
    package_icon_textures: HashMap<&'static str, egui::TextureHandle>,
    package_use_jolt: bool,
    package_android_arm64: bool,
    package_android_armv7: bool,
    package_android_x86_64: bool,
    package_android_signing: bool,
    package_android_password: String,
    package_build_running: bool,
    package_build_rx: Option<Receiver<String>>,
    pending_package_build: Option<PackageTarget>,
    undo_stack: Vec<SavedProjectFile>,
    redo_stack: Vec<SavedProjectFile>,
    undo_baseline: Option<SavedProjectFile>,
    has_uncommitted_edit: bool,
    pending_undo: bool,
    pending_redo: bool,
    pending_build_package: bool,
    pending_asset_action: AssetsPanelAction,
    pub on_start_dispatched: bool,
    script_runtime_baseline: Option<Vec<EntityId>>,
    script_runtime_light_baseline: Option<Vec<LightId>>,
    script_runtime_probe_baseline: Option<Vec<ProbeId>>,
    pointer_pos: Option<egui::Pos2>,
    last_hovered: Option<(EntityId, usize, Vec3, f32)>,
    pending_ui_events: Vec<UiInteractionEvent>,
    last_ui_event_name: String,
    last_ui_event_checked: bool,
    last_ui_event_value: f32,
    last_ui_event_kind: u8,
    pub pending_new_project: bool,
    pub pending_save_project: bool,
    pub pending_load_path: Option<String>,
    pending_delete_project: Option<String>,
    pub subscript_window: SubScriptWindowState,
    pub entity_sub_scripts: HashMap<EntityId, SubScriptData>,
    pub entity_compiled_sub_scripts: HashMap<EntityId, voodoo_graph::CompiledProgram>,
    pub entity_sub_script_vms: HashMap<EntityId, ScriptVm>,
    sub_scripts_dispatched_loaded: std::collections::HashSet<EntityId>,
    sub_script_id_scratch: Vec<EntityId>,
    imported_asset_cache: HashMap<String, CachedModelAsset>,
    pub tick_hook: Option<AppTickHook>,
    pub gpu_tick_hook: Option<AppGpuTickHook>,
    pub hud_hook: Option<AppHudHook>,
}

impl Drop for VoodooEditorApp {
    fn drop(&mut self) { self.stop_dedicated_server(); }
}

impl VoodooEditorApp {
    fn despawn_entity_full(&mut self, eid: EntityId) {
        self.physics.remove_entity(eid);
        self.hierarchy_hidden_entities.remove(&eid);
        self.entity_physics_desc.remove(&eid);
        self.entity_primitives.remove(&eid);
        self.entity_sub_scripts.remove(&eid);
        self.entity_compiled_sub_scripts.remove(&eid);
        self.entity_sub_script_vms.remove(&eid);
        self.sub_scripts_dispatched_loaded.remove(&eid);
        if self.subscript_window.active_root_entity == Some(eid) {
            self.subscript_window.active_root_entity = None;
            self.subscript_window.is_open = false;
        }
        self.scene.despawn_entity(eid);
    }

    fn dispatch_pointer_script_event(
        &mut self,
        rhi: &mut dyn RhiDevice,
        dt: f32,
        event: EventKind,
        hit: (EntityId, usize, Vec3, f32),
        is_enter: bool,
    ) {
        if !self.node_canvas.script_running {
            return;
        }
        let mut host = AppScriptHost {
            scene: &mut self.scene,
            physics: &mut self.physics,
            renderer: &mut self.renderer,
            rhi,
            imported_animations: &mut self.imported_animations,
            hierarchy_hidden_entities: &mut self.hierarchy_hidden_entities,
            imported_asset_cache: &mut self.imported_asset_cache,
            mesh_hull_points: &mut self.mesh_hull_points,
            mesh_buckets: &mut self.mesh_buckets,
            assets: &self.assets,
            net: &mut self.net,
            http_response: Arc::clone(&self.http_response),
            controllers: &mut self.controllers,
            ui_canvas: &mut self.ui_canvas,
            last_ui_event_name: &self.last_ui_event_name,
            last_ui_event_checked: self.last_ui_event_checked,
            last_ui_event_value: self.last_ui_event_value,
            last_ui_event_kind: self.last_ui_event_kind,
            pointer_entity_slot: hit.1,
            pointer_world_position: hit.2,
            pointer_distance: hit.3,
            pointer_is_enter: is_enter,
            dt,
        };
        self.script_vm
            .execute(&self.node_canvas.compiled_script, event, &mut host);
    }

    fn dispatch_ui_script_event(
        &mut self,
        rhi: &mut dyn RhiDevice,
        dt: f32,
        name: String,
        checked: bool,
        value: f32,
        kind: u8,
    ) {
        if !self.node_canvas.script_running {
            return;
        }
        self.last_ui_event_name = name;
        self.last_ui_event_checked = checked;
        self.last_ui_event_value = value;
        self.last_ui_event_kind = kind;
        let mut host = AppScriptHost {
            scene: &mut self.scene,
            physics: &mut self.physics,
            renderer: &mut self.renderer,
            rhi,
            imported_animations: &mut self.imported_animations,
            hierarchy_hidden_entities: &mut self.hierarchy_hidden_entities,
            imported_asset_cache: &mut self.imported_asset_cache,
            mesh_hull_points: &mut self.mesh_hull_points,
            mesh_buckets: &mut self.mesh_buckets,
            assets: &self.assets,
            net: &mut self.net,
            http_response: Arc::clone(&self.http_response),
            controllers: &mut self.controllers,
            ui_canvas: &mut self.ui_canvas,
            last_ui_event_name: &self.last_ui_event_name,
            last_ui_event_checked: self.last_ui_event_checked,
            last_ui_event_value: self.last_ui_event_value,
            last_ui_event_kind: self.last_ui_event_kind,
            pointer_entity_slot: 0,
            pointer_world_position: Vec3::ZERO,
            pointer_distance: 0.0,
            pointer_is_enter: false,
            dt,
        };
        self.script_vm
            .execute(&self.node_canvas.compiled_script, EventKind::OnUiClick, &mut host);

        self.sub_script_id_scratch.clear();
        for &eid in self.entity_compiled_sub_scripts.keys() {
            if host.scene.entities.contains_key(eid) {
                self.sub_script_id_scratch.push(eid);
            }
        }
        execute_sub_script_event(
            &self.entity_compiled_sub_scripts,
            &mut self.entity_sub_script_vms,
            &self.sub_script_id_scratch,
            EventKind::OnUiClick,
            &mut host,
        );
    }

    fn package_icon_id(
        &mut self,
        ctx: &egui::Context,
        key: &'static str,
        bytes: &[u8],
    ) -> Option<egui::TextureId> {
        if !self.package_icon_textures.contains_key(key) {
            let decoded = image::load_from_memory(bytes).ok()?;
            let rgba = decoded.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            let texture = ctx.load_texture(
                format!("package-platform-{key}"),
                color_image,
                egui::TextureOptions::LINEAR,
            );
            self.package_icon_textures.insert(key, texture);
        }
        self.package_icon_textures.get(key).map(egui::TextureHandle::id)
    }

    fn start_platform_package_build(&mut self, target: PackageTarget) {
        if self.package_build_running {
            return;
        }
        let options = PackageBuildOptions {
            output_dir: match target {
                PackageTarget::Windows => self.package_windows_output.clone(),
                PackageTarget::Linux => self.package_linux_output.clone(),
                PackageTarget::MacOS => self.package_macos_output.clone(),
                PackageTarget::Android => self.package_android_output.clone(),
                PackageTarget::AndroidTv => self.package_android_tv_output.clone(),
                PackageTarget::Web => self.package_web_output.clone(),
                PackageTarget::SteamDeck => self.package_steamdeck_output.clone(),
                PackageTarget::RaspberryPi => self.package_raspberry_pi_output.clone(),
            },
            use_jolt: self.package_use_jolt,
            android_arm64: self.package_android_arm64,
            android_armv7: self.package_android_armv7,
            android_x86_64: self.package_android_x86_64,
            android_signing: self.package_android_signing,
            android_keystore_password: std::mem::take(&mut self.package_android_password),
        };
        if let Err(e) = package_path_status(&options.output_dir) {
            self.package_status = format!("Output path: {e}");
            return;
        }
        if matches!(target, PackageTarget::Android | PackageTarget::AndroidTv) {
            if let Err(e) = self.package_config.validate_ndk() {
                self.package_status = format!("Android NDK: {e}");
                return;
            }
        }
        if target == PackageTarget::Web {
            if let Err(e) = self.package_config.validate_emsdk() {
                self.package_status = format!("Emscripten SDK: {e}");
                return;
            }
        }
        if options.use_jolt {
            if let Err(e) = self.package_config.validate_jolt() {
                self.package_status = format!("Jolt Physics: {e}");
                return;
            }
        }
        if options.android_signing {
            let gradle_root = Path::new(self.package_config.android_gradle_project.trim());
            let keystore = Path::new(self.package_config.android_keystore_path.trim());
            if !gradle_root.is_absolute() || !gradle_root.join("app").is_dir() {
                self.package_status = "Android signing needs a valid absolute Gradle project path containing app/.".into();
                return;
            }
            if !keystore.is_file()
                || self.package_config.android_key_alias.trim().is_empty()
                || options.android_keystore_password.is_empty()
            {
                self.package_status = "Android signing needs an existing keystore file, key alias and password.".into();
                return;
            }
        }
        let config = self.package_config.clone();
        let (tx, rx) = mpsc::channel();
        self.package_build_running = true;
        self.package_status = format!("Building {:?} package…", target);
        self.package_build_rx = Some(rx);
        std::thread::spawn(move || {
            let result = run_platform_package_build(target, options, config);
            let _ = tx.send(result);
        });
    }

    fn poll_platform_package_build(&mut self) {
        let result = self.package_build_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(message) = result {
            self.package_status = message;
            self.package_build_running = false;
            self.package_build_rx = None;
        }
    }

    fn start_dedicated_server(&mut self) {
        if self.dedicated_server.is_some() { return; }
        #[cfg(target_arch = "wasm32")]
        { self.dedicated_server_status = "WebRTC signaling service requires the desktop editor".into(); return; }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let workspace = package_workspace_root();
            if let Err(error) = prepare_signaling_port(&workspace) {
                self.dedicated_server_status = format!("Could not start dedicated server: {error}");
                return;
            }
            let mut command = Command::new("cargo");
            command.args(["run", "-p", "voodoo-signaling", "--release"])
                .current_dir(&workspace).stdout(Stdio::piped()).stderr(Stdio::piped());
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
                command.creation_flags(CREATE_NEW_PROCESS_GROUP);
            }
            #[cfg(unix)]
            {
                use std::os::unix::process::CommandExt;
                command.process_group(0);
            }
            match command.spawn() {
                Ok(mut child) => {
                    let (tx, rx) = mpsc::channel();
                    if let Some(stdout) = child.stdout.take() {
                        let tx = tx.clone();
                        thread::spawn(move || {
                            for line in BufReader::new(stdout).lines().flatten() { let _ = tx.send(line); }
                        });
                    }
                    if let Some(stderr) = child.stderr.take() {
                        thread::spawn(move || {
                            for line in BufReader::new(stderr).lines().flatten() { let _ = tx.send(format!("[stderr] {line}")); }
                        });
                    }
                    self.signaling_log.clear();
                    self.signaling_log_rx = Some(rx);
                    self.dedicated_server = Some(child);
                    self.dedicated_server_status = format!("Starting WebRTC signaling service on port {VOODOO_SIGNALING_PORT}…");
                }
                Err(e) => self.dedicated_server_status = format!("Could not start dedicated server: {e}"),
            }
        }
    }

    fn stop_dedicated_server(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        let mut cleanup_error: Option<String> = None;
        if let Some(mut child) = self.dedicated_server.take() {
            #[cfg(windows)]
            {
                let _ = Command::new("taskkill")
                    .args(["/PID", &child.id().to_string(), "/T", "/F"])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            #[cfg(unix)]
            {
                let group = format!("-{}", child.id());
                let _ = Command::new("kill")
                    .args(["-TERM", "--", &group])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status();
            }
            let _ = child.kill();
            let _ = child.wait();
            #[cfg(not(target_arch = "wasm32"))]
            if let Err(error) = prepare_signaling_port(&package_workspace_root()) {
                cleanup_error = Some(error);
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.dedicated_server_status = match cleanup_error {
                Some(error) => format!("WebRTC signaling stop incomplete: {error}"),
                None => "WebRTC signaling service stopped".into(),
            };
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.dedicated_server_status = "WebRTC signaling service stopped".into();
        }
        self.signaling_log_rx = None;
    }

    fn poll_dedicated_server(&mut self) {
        let mut new_lines = Vec::new();
        if let Some(rx) = &self.signaling_log_rx {
            while let Ok(line) = rx.try_recv() { new_lines.push(line); }
        }
        self.signaling_log.extend(new_lines);
        if self.signaling_log.len() > 500 {
            let excess = self.signaling_log.len() - 500;
            self.signaling_log.drain(..excess);
        }
        let result = self.dedicated_server.as_mut().map(Child::try_wait);
        match result {
            Some(Ok(Some(status))) => {
                self.dedicated_server = None;
                #[cfg(not(target_arch = "wasm32"))]
                {
                    self.dedicated_server_status = match prepare_signaling_port(&package_workspace_root()) {
                        Ok(()) => format!("WebRTC signaling service exited ({status})"),
                        Err(error) => format!("Server exited ({status}), but port cleanup failed: {error}"),
                    };
                }
                #[cfg(target_arch = "wasm32")]
                {
                    self.dedicated_server_status = format!("WebRTC signaling service exited ({status})");
                }
            }
            Some(Ok(None)) => self.dedicated_server_status = "WebRTC signaling service running · ws://127.0.0.1:9090/ws".into(),
            Some(Err(e)) => self.dedicated_server_status = format!("Server process check failed: {e}"),
            None => {}
        }
    }

    pub fn is_pointer_over_ui(&self) -> bool {
        self.egui_ctx.is_pointer_over_area()
            || self.egui_ctx.wants_pointer_input()
            || self.egui_ctx.is_using_pointer()
            || self.gizmo.is_interacting()
    }

    pub fn window_title(&self) -> String {
        self.project.window_title()
    }

    pub fn new_blank(rhi: &mut dyn RhiDevice) -> Self {
        #[cfg(not(target_arch = "wasm32"))]
        let dedicated_server_status = match prepare_signaling_port(&package_workspace_root()) {
            Ok(()) => "Dedicated server stopped".into(),
            Err(error) => format!("Port {VOODOO_SIGNALING_PORT} cleanup failed: {error}"),
        };
        #[cfg(target_arch = "wasm32")]
        let dedicated_server_status =
            "WebRTC signaling service requires the desktop editor".into();

        let egui_ctx = egui::Context::default();
        let mut visuals = egui::Visuals::dark();
        visuals.window_fill = egui::Color32::from_rgb(24, 27, 35);
        visuals.panel_fill = egui::Color32::from_rgb(21, 24, 31);
        visuals.faint_bg_color = egui::Color32::from_rgb(30, 35, 45);
        visuals.extreme_bg_color = egui::Color32::from_rgb(14, 16, 22);
        visuals.window_stroke = egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(68, 78, 100));
        visuals.widgets.noninteractive.bg_fill = egui::Color32::from_rgb(28, 32, 42);
        visuals.widgets.noninteractive.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(225, 230, 240));
        visuals.widgets.inactive.bg_fill = egui::Color32::from_rgb(36, 42, 54);
        visuals.widgets.inactive.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(225, 230, 240));
        visuals.widgets.hovered.bg_fill = egui::Color32::from_rgb(50, 60, 78);
        visuals.widgets.hovered.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(245, 248, 255));
        visuals.widgets.active.bg_fill = egui::Color32::from_rgb(62, 76, 102);
        visuals.widgets.active.fg_stroke =
            egui::Stroke::new(1.0_f32, egui::Color32::from_rgb(255, 255, 255));
        visuals.override_text_color = Some(egui::Color32::from_rgb(232, 236, 244));
        egui_ctx.set_visuals(visuals);

        Self {
            scene: Scene::new(),
            physics: PhysicsWorld::new(Vec3::new(0.0, -9.81, 0.0)),
            renderer: VoodooRenderer::new(rhi),
            egui_ctx,
            egui_renderer: EguiRhiRenderer::new(rhi),
            script_vm: ScriptVm::new(),
            http_response: Arc::new(Mutex::new(HttpResponseState::default())),
            node_canvas: NodeCanvasState::default(),
            hierarchy: HierarchyUiState::default(),
            ui_canvas: UiCanvas::default(),
            assets_panel: AssetsPanelState::default(),
            gizmo: GizmoState::default(),
            project: ProjectState::default(),
            assets: AssetRegistry::new(),
            mesh_hull_points: HashMap::new(),
            mesh_buckets: HashMap::new(),
            entity_primitives: HashMap::new(),
            entity_physics_desc: HashMap::new(),
            net: NetworkSession::new(),
            imported_animations: Vec::new(),
            hierarchy_hidden_entities: HashSet::new(),
            keys: KeyboardState::default(),
            controllers: ControllerRuntime::default(),
            show_panels: true,
            show_hierarchy: true,
            show_render_panel: true,
            show_node_canvas: true,
            show_assets_panel: true,
            show_about_popup: false,
            show_package_popup: false,
            should_exit: false,
            package_output_dir: "packages".into(),
            package_include_assets: true,
            package_status: String::new(),
            dedicated_server_status,
            dedicated_server: None,
            signaling_log: Vec::new(),
            signaling_log_rx: None,
            package_config: PackageConfig::load(),
            show_package_config_popup: false,
            package_target_popup: None,
            package_windows_output: "packages/windows".into(),
            package_linux_output: "packages/linux".into(),
            package_macos_output: "packages/macos".into(),
            package_android_output: "packages/android".into(),
            package_web_output: "packages/web".into(),
            package_steamdeck_output: "packages/steamdeck".into(),
            package_android_tv_output: "packages/android-tv".into(),
            package_raspberry_pi_output: "packages/raspberry-pi".into(),
            can_build_linux: PackageTarget::Linux.is_supported_on_host(),
            linux_toolchain_status: linux_package_toolchain_status()
                .map(|()| "Linux packaging toolchain ready.".to_owned())
                .unwrap_or_else(|error| error),
            can_build_macos: PackageTarget::MacOS.is_supported_on_host(),
            package_icon_textures: HashMap::new(),
            package_use_jolt: false,
            package_android_arm64: true,
            package_android_armv7: false,
            package_android_x86_64: true,
            package_android_signing: false,
            package_android_password: String::new(),
            package_build_running: false,
            package_build_rx: None,
            pending_package_build: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            undo_baseline: None,
            has_uncommitted_edit: false,
            pending_undo: false,
            pending_redo: false,
            pending_build_package: false,
            pending_asset_action: AssetsPanelAction::None,
            on_start_dispatched: false,
            script_runtime_baseline: None,
            script_runtime_light_baseline: None,
            script_runtime_probe_baseline: None,
            pointer_pos: None,
            last_hovered: None,
            pending_ui_events: Vec::new(),
            last_ui_event_name: String::new(),
            last_ui_event_checked: false,
            last_ui_event_value: 0.0,
            last_ui_event_kind: 0,
            pending_new_project: false,
            pending_save_project: false,
            pending_load_path: None,
            pending_delete_project: None,
            subscript_window: SubScriptWindowState::default(),
            entity_sub_scripts: HashMap::new(),
            entity_compiled_sub_scripts: HashMap::new(),
            entity_sub_script_vms: HashMap::new(),
            sub_scripts_dispatched_loaded: std::collections::HashSet::new(),
            sub_script_id_scratch: Vec::with_capacity(16),
            imported_asset_cache: HashMap::new(),
            tick_hook: None,
            gpu_tick_hook: None,
            hud_hook: None,
        }
    }

    pub fn new(rhi: &mut dyn RhiDevice) -> Self {
        let mut app = Self::new_blank(rhi);

        let sphere_b = create_pbr_sphere(1.25, 32, 48);
        let box_b = create_box(Vec3::splat(0.75));
        let floor_b = create_plane(28.0, 16);

        let sphere_mesh = app.renderer.geometry.push_geometry(&sphere_b);
        let box_mesh = app.renderer.geometry.push_geometry(&box_b);
        let floor_mesh = app.renderer.geometry.push_geometry(&floor_b);

        app.mesh_hull_points.insert(
            sphere_mesh,
            sphere_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_hull_points.insert(
            box_mesh,
            box_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_hull_points.insert(
            floor_mesh,
            floor_b.vertices.iter().map(|v| v.position).collect(),
        );
        app.mesh_buckets.insert(sphere_mesh, sphere_b.clone());
        app.mesh_buckets.insert(box_mesh, box_b.clone());
        app.mesh_buckets.insert(floor_mesh, floor_b.clone());

        let chrome_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "PolishedChrome".into(),
                base_color: [0.88, 0.92, 0.98, 1.0],
                metallic: 0.95,
                roughness: 0.12,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let gold_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "BrushedGold".into(),
                base_color: [0.96, 0.76, 0.34, 1.0],
                metallic: 0.9,
                roughness: 0.24,
                emissive: [0.05, 0.02, 0.0],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let stone_mat = app.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DarkBasalt".into(),
                base_color: [0.16, 0.18, 0.22, 1.0],
                metallic: 0.08,
                roughness: 0.42,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );

        let hero_tr = Transform::from_position(Vec3::new(0.0, 3.2, 0.0));
        let hero = app.scene.spawn_entity("HeroSphere", hero_tr, None);
        app.scene
            .attach_mesh(hero, sphere_mesh, chrome_mat, sphere_b.bounds);
        let hero_body = BodyDesc {
            shape: BodyShape::Sphere { radius: 1.25 },
            motion: MotionType::Dynamic,
            mass: 5.0,
            restitution: 0.65,
        };
        app.physics.add_body(hero, hero_tr, hero_body.clone());
        app.entity_primitives.insert(hero, SavedPrimitiveKind::Sphere);
        app.entity_physics_desc.insert(hero, hero_body);

        for i in 0..4 {
            let angle = i as f32 * std::f32::consts::FRAC_PI_2;
            let tr = Transform::from_position(Vec3::new(
                angle.cos() * 4.5,
                2.5 + i as f32,
                angle.sin() * 4.5,
            ));
            let cube = app.scene.spawn_entity(format!("Monolith_{i}"), tr, None);
            app.scene
                .attach_mesh(cube, box_mesh, gold_mat, box_b.bounds);
            let cube_body = BodyDesc {
                shape: BodyShape::Box {
                    half_extents: Vec3::splat(0.75),
                },
                motion: MotionType::Dynamic,
                mass: 2.0,
                restitution: 0.45,
            };
            app.physics.add_body(cube, tr, cube_body.clone());
            app.entity_primitives.insert(cube, SavedPrimitiveKind::Box);
            app.entity_physics_desc.insert(cube, cube_body);
        }

        let ground_tr = Transform::from_position(Vec3::new(0.0, -0.2, 0.0));
        let ground = app.scene.spawn_entity("GroundStage", ground_tr, None);
        app.scene
            .attach_mesh(ground, floor_mesh, stone_mat, floor_b.bounds);
        app.entity_primitives.insert(ground, SavedPrimitiveKind::Plane);

        let water_eid = app.scene.spawn_water_plane(WaterPlaneData::default());
        app.entity_primitives
            .insert(water_eid, SavedPrimitiveKind::PlanarWater);

        app.scene.lights.clear();
        let sun_eid = app.scene.spawn_light("SunLight", LightData::default());
        app.entity_primitives
            .insert(sun_eid, SavedPrimitiveKind::Light);

        app.hierarchy.selected_entity = Some(hero);
        app.undo_baseline = Some(app.capture_snapshot());

        #[cfg(not(target_arch = "wasm32"))]
        {
            let default_project = package_workspace_root()
                .join("projects")
                .join("voodoo_example_1.voodoo.json");
            if default_project.is_file() {
                if let Some(path) = default_project.to_str() {
                    app.load_project_from_path(rhi, path);
                }
            }
        }

        app
    }

    pub fn import_glb(&mut self, rhi: &mut dyn RhiDevice, bytes: &[u8]) {
        let Ok(imported) = load_glb_bytes(bytes) else {
            return;
        };
        self.import_scene_import(rhi, imported);
    }

    pub fn import_obj(&mut self, rhi: &mut dyn RhiDevice, bytes: &[u8]) {
        let Ok(imported) = load_obj_bytes(bytes) else {
            return;
        };
        self.import_scene_import(rhi, imported);
    }

    pub fn import_ply(&mut self, rhi: &mut dyn RhiDevice, bytes: &[u8]) {
        let Ok(imported) = load_ply_bytes(bytes) else {
            return;
        };
        self.import_scene_import(rhi, imported);
    }

    pub fn import_scene_import(&mut self, rhi: &mut dyn RhiDevice, imported: SceneImport) {
        let mat_ids: Vec<_> = imported
            .materials
            .iter()
            .map(|m| self.renderer.push_material(rhi, m))
            .collect();
        let mesh_ids: Vec<_> = imported
            .meshes
            .iter()
            .map(|m| {
                let id = self.renderer.geometry.push_geometry(&m.geometry);
                self.mesh_hull_points.insert(
                    id,
                    m.geometry.vertices.iter().map(|v| v.position).collect(),
                );
                self.mesh_buckets.insert(id, m.geometry.clone());
                id
            })
            .collect();
        let splat_ids: Vec<_> = imported
            .splats
            .iter()
            .map(|s| self.renderer.splats.push_cloud(&s.splats, s.bounds))
            .collect();

        let mut node_entities: Vec<Option<EntityId>> = vec![None; imported.nodes.len()];
        for (idx, node) in imported.nodes.iter().enumerate() {
            let parent_eid = node
                .parent
                .and_then(|p| node_entities.get(p).copied().flatten());
            let eid = self.scene.spawn_entity(&node.name, node.transform, parent_eid);
            node_entities[idx] = Some(eid);
            for &mi in &node.mesh_indices {
                let mesh_id = mesh_ids[mi];
                let mat_id = mat_ids[imported.meshes[mi].material_index.min(mat_ids.len() - 1)];
                let bounds = imported.meshes[mi].geometry.bounds;
                self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
            }
            for &si in &node.splat_indices {
                let splat_id = splat_ids[si];
                let bounds = imported.splats[si].bounds;
                self.scene.attach_splat(eid, splat_id, bounds);
            }
        }
        for (idx, node) in imported.nodes.iter().enumerate() {
            if node.parent.is_some() {
                if let Some(Some(eid)) = node_entities.get(idx) {
                    self.hierarchy_hidden_entities.insert(*eid);
                }
            }
        }
        let resolved_entities: Vec<EntityId> = node_entities
            .into_iter()
            .map(|e| e.unwrap_or_default())
            .collect();
        for (idx, l) in imported.lights.into_iter().enumerate() {
            let eid = self.scene.spawn_light(format!("Light_{idx}"), l);
            self.entity_primitives
                .insert(eid, SavedPrimitiveKind::Light);
        }
        for clip in imported.animations {
            self.imported_animations
                .push((clip, resolved_entities.clone()));
        }
    }

    pub fn update_and_render(
        &mut self,
        rhi: &mut dyn RhiDevice,
        dt: f32,
        raw_input: egui::RawInput,
    ) -> egui::PlatformOutput {
        let mut primary_clicked = false;
        for event in &raw_input.events {
            match event {
                egui::Event::PointerMoved(pos) => self.pointer_pos = Some(*pos),
                egui::Event::PointerGone => self.pointer_pos = None,
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    ..
                } => {
                    self.pointer_pos = Some(*pos);
                    primary_clicked = true;
                }
                _ => {}
            }
        }
        self.scene.time_sec += dt.max(0.0);
        self.poll_platform_package_build();
        self.poll_dedicated_server();
        if let Some(mut hook) = self.tick_hook.take() {
            hook(self, dt);
            self.tick_hook = Some(hook);
        }
        if let Some(mut ghook) = self.gpu_tick_hook.take() {
            ghook(self, rhi, dt);
            self.gpu_tick_hook = Some(ghook);
        }

        // Advance any imported .glb animation clips
        for (clip, node_entities) in &self.imported_animations {
            clip.sample(self.scene.time_sec, &mut self.scene.transforms, node_entities);
        }

        // 1. Physics & Visual Scripting VM tick
        let collisions = self.physics.step_and_sync(dt, &mut self.scene.transforms);
        let incoming_net = self.net.poll_packets();
        {
            let (scene, physics, renderer) =
                (&mut self.scene, &mut self.physics, &mut self.renderer);
            voodoo_runtime::apply_replication_packets(
                scene,
                physics,
                &incoming_net,
                |material_id, base_color, metallic, roughness, emissive| {
                    renderer.update_material(
                        rhi,
                        material_id,
                        base_color,
                        metallic,
                        roughness,
                        emissive,
                    );
                },
            );
        }

        if self.node_canvas.script_running {
            let mut host = AppScriptHost {
                scene: &mut self.scene,
                physics: &mut self.physics,
                renderer: &mut self.renderer,
                rhi,
                imported_animations: &mut self.imported_animations,
                hierarchy_hidden_entities: &mut self.hierarchy_hidden_entities,
                imported_asset_cache: &mut self.imported_asset_cache,
                mesh_hull_points: &mut self.mesh_hull_points,
                mesh_buckets: &mut self.mesh_buckets,
                assets: &self.assets,
                net: &mut self.net,
                http_response: Arc::clone(&self.http_response),
                controllers: &mut self.controllers,
                ui_canvas: &mut self.ui_canvas,
                last_ui_event_name: &self.last_ui_event_name,
                last_ui_event_checked: self.last_ui_event_checked,
                last_ui_event_value: self.last_ui_event_value,
                last_ui_event_kind: self.last_ui_event_kind,
                pointer_entity_slot: 0,
                pointer_world_position: Vec3::ZERO,
                pointer_distance: 0.0,
                pointer_is_enter: false,
                dt,
            };
            execute_main_script_frame(
                &mut self.script_vm,
                &self.node_canvas.compiled_script,
                &mut self.on_start_dispatched,
                !collisions.is_empty(),
                !incoming_net.is_empty(),
                &mut host,
            );

            // Keep entity filtering in the editor adapter because it owns the live Scene.
            // Collect after main-script events so entities spawned this frame are included.
            self.sub_script_id_scratch.clear();
            for &eid in self.entity_compiled_sub_scripts.keys() {
                if host.scene.entities.contains_key(eid) {
                    self.sub_script_id_scratch.push(eid);
                }
            }
            execute_sub_script_frame(
                &self.entity_compiled_sub_scripts,
                &mut self.entity_sub_script_vms,
                &mut self.sub_scripts_dispatched_loaded,
                &self.sub_script_id_scratch,
                !collisions.is_empty(),
                !incoming_net.is_empty(),
                &mut host,
            );
        }
        self.scene.update_transforms(dt);

        // 1b. Emit dirty per-channel deltas for synced network entities
        for (slot_u32, _) in self.net.tracked_slots() {
            let slot = slot_u32 as usize;
            if slot >= self.scene.transforms.len() {
                continue;
            }
            let eid = self.scene.transforms.entity_at_slot(slot);
            let Some(tr) = self.scene.transforms.local(eid) else {
                continue;
            };
            let inst_opt = self.scene.instances.iter().find(|i| i.entity == eid);
            let anim = inst_opt.map(|i| {
                (
                    i.vertex_anim.mode as u32,
                    i.vertex_anim.speed,
                    i.vertex_anim.amplitude,
                    i.vertex_anim.frequency,
                    i.vertex_anim.morph_weight,
                )
            });
            let sprite = inst_opt.map(|i| {
                (
                    i.sprite.enabled,
                    i.sprite.start_frame,
                    i.sprite.frame_count,
                    i.sprite.fps,
                    i.sprite.flip_x,
                )
            });
            let material = inst_opt.and_then(|i| self.renderer.material_snapshot(i.material));
            self.net.emit_tracked_deltas(
                slot_u32,
                dt,
                tr.translation.to_array(),
                tr.rotation.to_array(),
                tr.scale.to_array(),
                anim,
                sprite,
                material,
            );
        }

        // 2. Camera mode update (Orbit, FPS, third-person, fly and pseudo-2D)
        let (w, h) = rhi.surface_size();
        self.scene.camera.aspect = w as f32 / h.max(1) as f32;
        match self.controllers.active {
            ControllerKind::Orbit => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                let dir = Vec3::new(self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.sin(), self.controllers.orbit.pitch.sin(),
                    self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.cos()).normalize();
                self.scene.camera.position = self.controllers.orbit.target - dir * self.controllers.orbit.distance;
                self.scene.camera.forward = dir;
            }
            ControllerKind::FirstPerson => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                self.controllers.fps.step(dt, self.controllers.orbit.yaw, &self.keys);
                let dir = Vec3::new(self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.sin(), self.controllers.orbit.pitch.sin(),
                    self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.cos()).normalize();
                self.scene.camera.position = self.controllers.fps.eye_position();
                self.scene.camera.forward = dir;
            }
            ControllerKind::ThirdPerson => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                let controller_eid = self
                    .entity_sub_scripts
                    .iter()
                    .find(|(_, ss)| ss.is_controller)
                    .map(|(eid, _)| *eid)
                    .or(self.hierarchy.selected_entity);
                let target = controller_eid
                    .and_then(|eid| {
                        self.scene
                            .transforms
                            .world(eid)
                            .map(|m| m.transform_point3(Vec3::ZERO))
                    })
                    .unwrap_or(self.controllers.orbit.target)
                    + Vec3::Y * 1.35;
                self.controllers.orbit.target = target;
                let dir = Vec3::new(self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.sin(), self.controllers.orbit.pitch.sin(),
                    self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.cos()).normalize();
                self.scene.camera.position = target - dir * self.controllers.orbit.distance.max(3.0);
                self.scene.camera.forward = dir;
            }
            ControllerKind::FlyMachine => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                let forward = Vec3::new(self.controllers.orbit.yaw.sin(), 0.0, self.controllers.orbit.yaw.cos()).normalize_or_zero();
                let right = forward.cross(Vec3::Y).normalize_or_zero();
                let vertical = (if self.keys.space { 1.0 } else { 0.0 }) - (if self.keys.shift { 1.0 } else { 0.0 });
                let movement = (forward * self.keys.move_z() + right * self.keys.move_x() + Vec3::Y * vertical).normalize_or_zero();
                self.controllers.fps.feet_pos += movement * (self.controllers.fps.walk_speed * 1.8 * dt);
                let dir = Vec3::new(self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.sin(), self.controllers.orbit.pitch.sin(),
                    self.controllers.orbit.pitch.cos() * self.controllers.orbit.yaw.cos()).normalize();
                self.scene.camera.position = self.controllers.fps.feet_pos;
                self.scene.camera.forward = dir;
            }
            ControllerKind::Cinematic => {
                self.scene.camera.projection = ProjectionMode::Perspective;
                if let Some((position, forward, fov_deg)) =
                    self.controllers.cinematic.sample_step(dt)
                {
                    self.scene.camera.position = position;
                    self.scene.camera.forward = forward;
                    self.scene.camera.fov_y_rad = fov_deg.to_radians();
                    self.scene.camera.up = Vec3::Y;
                }
            }
            ControllerKind::Platformer2D | ControllerKind::Ortho2D => {
                self.scene.camera.projection = ProjectionMode::Orthographic;
                self.scene.camera.ortho_height = self.controllers.ortho_height;
                self.scene.camera.position = self.controllers.orbit.target + Vec3::new(0.0, 0.0, self.controllers.orbit.distance.max(18.0));
                self.scene.camera.forward = Vec3::NEG_Z;
                self.scene.camera.up = Vec3::Y;
            }
        }

        if self.undo_baseline.is_none() {
            self.undo_baseline = Some(self.capture_snapshot());
        }

        // 3. Build pure-Rust egui UI
        let mut hud_hook = self.hud_hook.take();
        let mut viewport_rect_out = None;
        let mut screen_rect_out = None;
        let full_output = self.egui_ctx.clone().run(raw_input, |ctx| {
            if !ctx.wants_keyboard_input() {
                let (cmd_z, cmd_y, cmd_shift_z) = ctx.input(|i| {
                    (
                        i.modifiers.command && !i.modifiers.shift && i.key_pressed(egui::Key::Z),
                        i.modifiers.command && i.key_pressed(egui::Key::Y),
                        i.modifiers.command && i.modifiers.shift && i.key_pressed(egui::Key::Z),
                    )
                });
                if cmd_z {
                    self.pending_undo = true;
                } else if cmd_y || cmd_shift_z {
                    self.pending_redo = true;
                }
            }

            egui::TopBottomPanel::top("top_bar").show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.strong("VOODOO RUST");
                    ui.separator();

                    ui.menu_button("File", |ui| {
                        if ui.button("New Project").clicked() {
                            self.pending_new_project = true;
                            ui.close_menu();
                        }
                        ui.menu_button("Load", |ui| {
                            if ui.button("Rescan projects/").clicked() {
                                self.project.rescan_projects();
                            }
                            ui.separator();
                            if self.project.available_projects.is_empty() {
                                ui.label("No saved projects in projects/");
                            } else {
                                let paths = self.project.available_projects.clone();
                                for p in &paths {
                                    let label = p
                                        .strip_prefix("projects/")
                                        .and_then(|s| s.strip_suffix(".voodoo.json"))
                                        .unwrap_or(p);
                                    if ui.button(label).clicked() {
                                        self.pending_load_path = Some(p.clone());
                                        ui.close_menu();
                                    }
                                }
                            }
                        });
                        ui.menu_button("Remove Project", |ui| {
                            if self.project.available_projects.is_empty() {
                                ui.label("No saved projects in projects/");
                            } else {
                                let paths = self.project.available_projects.clone();
                                for path in paths {
                                    let label = path
                                        .strip_prefix("projects/")
                                        .and_then(|s| s.strip_suffix(".voodoo.json"))
                                        .unwrap_or(&path);
                                    if ui.button(format!("Remove {label}…")).clicked() {
                                        self.pending_delete_project = Some(path);
                                        ui.close_menu();
                                    }
                                }
                            }
                        });
                        if ui.button("Save Project").clicked() {
                            self.pending_save_project = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Export Project Bundle...").clicked() {
                            self.show_package_popup = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Save & Exit").clicked() {
                            self.pending_save_project = true;
                            self.should_exit = true;
                            ui.close_menu();
                        }
                        if ui.button("Exit").clicked() {
                            self.should_exit = true;
                            ui.close_menu();
                        }
                    });


                    ui.menu_button("Add", |ui| {
                        ui.menu_button("Materials", |ui| {
                            if ui.button("PBR Material Asset").clicked() {
                                match self.assets.create_pbr_material("NewPBR") {
                                    Ok(path) => {
                                        self.project.dirty = true;
                                        self.project.status_message = format!("Created material asset: {path}");
                                    }
                                    Err(error) => log::warn!("Could not create PBR material: {error}"),
                                }
                                ui.close_menu();
                            }
                        });
                        ui.menu_button("Geometry", |ui| {
                            for name in ["halfPipe","quad","cube","sphere","pyramid","star","circle","circle2",
                                "diamond","meteor","rock","thunder","shard","circlePlane","ring","icosahedron",
                                "dodecahedron","torusKnot","mobius","crystal","starPrism","crescent","pyramidFractal"] {
                                if ui.button(name).clicked() {
                                    self.hierarchy.pending_spawn_geometry=Some(name.to_string());
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.label("Destruction vertex animations");
                            for name in ["shatter","crumble","splinter","implode","scatter"] {
                                ui.add_enabled(false, egui::Button::new(name));
                            }
                        });
                        ui.menu_button("Lights", |ui| {
                            for (kind,label) in [(LightKind::Point,"Point Light"),(LightKind::Spot,"Spot Light")] {
                                if ui.button(label).clicked() {
                                    let index=self.scene.lights.len();
                                    let light=LightData{kind,position:Vec3::new(0.0,4.0,0.0),
                                        intensity:8.0,range:28.0,casts_shadows:false,..Default::default()};
                                    let eid=self.scene.spawn_light(format!("{label}_{index}"),light);
                                    self.hierarchy.selected_entity=Some(eid);
                                    self.project.dirty=true; self.has_uncommitted_edit=true; ui.close_menu();
                                }
                            }
                            ui.add_enabled(false,egui::Button::new("Area Light · pending renderer support"));
                        });
                        ui.menu_button("Terrain", |ui| {
                            ui.label("Terrain JSON · blocking-volumes-v1");
                            ui.add(egui::TextEdit::multiline(&mut self.hierarchy.terrain_json)
                                .desired_rows(6).desired_width(280.0));
                            ui.horizontal(|ui| {
                                if ui.button("Import JSON Terrain").clicked() {
                                    if self.hierarchy.terrain_json.trim().is_empty() {
                                        self.hierarchy.terrain_status="Paste a blocking-volumes-v1 JSON document first.".into();
                                    } else {
                                        match import_blocking_volumes_json(&self.hierarchy.terrain_json) {
                                            Ok(doc)=>{
                                                if let Some(t)=doc.terrains.first(){self.hierarchy.terrain_height_scale=t.height_scale;}
                                                self.hierarchy.terrain_status=format!("Loaded {} volumes, {} terrains",doc.volumes.len(),doc.terrains.len());
                                                self.hierarchy.pending_terrain_spawn=Some(doc);
                                                self.hierarchy.scene_modified=true; ui.close_menu();
                                            }
                                            Err(e)=>self.hierarchy.terrain_status=format!("Parse Error: {e}"),
                                        }
                                    }
                                }
                                if ui.button("Export JSON").clicked(){self.hierarchy.pending_terrain_export=true;ui.close_menu();}
                            });
                            ui.add(egui::DragValue::new(&mut self.hierarchy.terrain_height_scale).speed(0.1).prefix("Height scale: "));
                            if !self.hierarchy.terrain_status.is_empty(){ui.small(&self.hierarchy.terrain_status);}
                        });
                        ui.menu_button("Physics", |ui| {
                            ui.label("Jolt collider presets");
                            let mut add_collider = |ui: &mut egui::Ui, name: &str, shape: BodyShape| {
                                if ui.button(name).clicked() {
                                    let index = self.scene.entities.len();
                                    let transform = Transform::from_position(Vec3::new(0.0, 1.5, 0.0));
                                    let eid = self.scene.spawn_entity(
                                        format!("Physics_{name}_{index}"), transform, None,
                                    );
                                    let desc = BodyDesc {
                                        shape,
                                        motion: MotionType::Static,
                                        mass: 1.0,
                                        restitution: 0.15,
                                    };
                                    self.physics.add_body(eid, transform, desc.clone());
                                    self.entity_physics_desc.insert(eid, desc);
                                    self.hierarchy.selected_entity = Some(eid);
                                    self.project.dirty = true;
                                    self.has_uncommitted_edit = true;
                                    ui.close_menu();
                                }
                            };
                            add_collider(ui, "Box", BodyShape::Box {
                                half_extents: Vec3::splat(0.75),
                            });
                            add_collider(ui, "Sphere", BodyShape::Sphere { radius: 0.75 });
                            add_collider(ui, "Pyramid (convex)", BodyShape::ConvexHull {
                                points: vec![
                                    [-0.75, -0.5, -0.75], [0.75, -0.5, -0.75],
                                    [0.75, -0.5, 0.75], [-0.75, -0.5, 0.75],
                                    [0.0, 0.85, 0.0],
                                ],
                                max_convex_radius: 0.04,
                            });
                            add_collider(ui, "Wedge (convex)", BodyShape::ConvexHull {
                                points: vec![
                                    [-1.0, -0.5, -0.8], [1.0, -0.5, -0.8],
                                    [1.0, -0.5, 0.8], [-1.0, -0.5, 0.8],
                                    [-1.0, 0.5, -0.8], [1.0, 0.5, -0.8],
                                ],
                                max_convex_radius: 0.04,
                            });
                            add_collider(ui, "Race Jumper Ramp (mesh)", BodyShape::TriangleMesh {
                                vertices: vec![
                                    [-2.5, -0.5, -1.5], [2.5, -0.5, -1.5],
                                    [2.5, -0.5, 1.5], [-2.5, -0.5, 1.5],
                                    [-2.5, 0.9, 1.5], [2.5, 0.9, 1.5],
                                ],
                                indices: vec![
                                    0, 2, 1, 0, 3, 2,
                                    0, 1, 5, 0, 5, 4,
                                    0, 4, 3, 1, 2, 5,
                                    3, 4, 5, 3, 5, 2,
                                ],
                            });
                            ui.separator();
                            ui.label("Softbody / cloth");
                            ui.weak("XPBD cloth and softbody simulation are available through SoftBodyMesh examples; editor authoring controls are still being integrated.");
                            ui.separator();
                            ui.label("Force fields");
                            ui.add_enabled(false, egui::Button::new("Force Field Area · not yet wired to Jolt"));
                        });
                        ui.separator();
                        ui.menu_button("UI Elements (Game HUD)", |ui| {
                            let parent_panel = self.hierarchy.selected_ui_element.filter(|&id| {
                                self.ui_canvas.find_by_id(id).map_or(false, |e| e.kind == UiElementKind::Panel)
                            });
                            if ui.button("🖼️ Panel Container").clicked() {
                                let id = self.ui_canvas.add_panel("Panel", 24.0, 24.0, 260.0, 180.0);
                                self.hierarchy.selected_ui_element = Some(id);
                                self.hierarchy.selected_entity = None;
                                self.project.dirty = true;
                                self.has_uncommitted_edit = true;
                                ui.close_menu();
                            }
                            if ui.button("🔘 Button").clicked() {
                                let id = self.ui_canvas.add_button("Button", parent_panel, 20.0, 40.0, 140.0, 40.0, "Click Me");
                                self.hierarchy.selected_ui_element = Some(id);
                                self.hierarchy.selected_entity = None;
                                self.project.dirty = true;
                                self.has_uncommitted_edit = true;
                                ui.close_menu();
                            }
                            if ui.button("🔲 Toggle Switch").clicked() {
                                let id = self.ui_canvas.add_switch("Switch", parent_panel, 20.0, 90.0, 150.0, 32.0, "Option", true);
                                self.hierarchy.selected_ui_element = Some(id);
                                self.hierarchy.selected_entity = None;
                                self.project.dirty = true;
                                self.has_uncommitted_edit = true;
                                ui.close_menu();
                            }
                            if ui.button("🔤 Text Label").clicked() {
                                let id = self.ui_canvas.add_label("Label", parent_panel, 20.0, 130.0, 160.0, 28.0, "Score: 0", 16.0);
                                self.hierarchy.selected_ui_element = Some(id);
                                self.hierarchy.selected_entity = None;
                                self.project.dirty = true;
                                self.has_uncommitted_edit = true;
                                ui.close_menu();
                            }
                            if ui.button("🎚️ Slider").clicked() {
                                let id = self.ui_canvas.add_slider("Slider", parent_panel, 20.0, 170.0, 180.0, 36.0, 0.5, 0.0, 1.0);
                                self.hierarchy.selected_ui_element = Some(id);
                                self.hierarchy.selected_entity = None;
                                self.project.dirty = true;
                                self.has_uncommitted_edit = true;
                                ui.close_menu();
                            }
                        });
                    });

                    ui.menu_button("Edit", |ui| {
                        let can_undo = !self.undo_stack.is_empty() || self.has_uncommitted_edit;
                        let undo_label = format!("Undo ({})   Ctrl+Z", self.undo_stack.len());
                        if ui
                            .add_enabled(can_undo, egui::Button::new(undo_label))
                            .clicked()
                        {
                            self.pending_undo = true;
                            ui.close_menu();
                        }
                        let can_redo = !self.redo_stack.is_empty();
                        let redo_label = format!("Redo ({})   Ctrl+Y", self.redo_stack.len());
                        if ui
                            .add_enabled(can_redo, egui::Button::new(redo_label))
                            .clicked()
                        {
                            self.pending_redo = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        if ui.button("Rescan assets/").clicked() {
                            self.assets.rescan();
                            self.assets_panel.invalidate_cache();
                            ui.close_menu();
                        }
                        if ui
                            .add_enabled(
                                !self.undo_stack.is_empty() || !self.redo_stack.is_empty(),
                                egui::Button::new("Clear Undo History"),
                            )
                            .clicked()
                        {
                            self.undo_stack.clear();
                            self.redo_stack.clear();
                            self.undo_baseline = Some(self.capture_snapshot());
                            self.has_uncommitted_edit = false;
                            ui.close_menu();
                        }
                    });

                    ui.menu_button("Gameplay", |ui| {
                        ui.menu_button("Server", |ui| {
                            if ui.add_enabled(self.dedicated_server.is_none(), egui::Button::new("▶ Run WebRTC Signaling Service")).clicked() {
                                self.start_dedicated_server();
                                ui.close_menu();
                            }
                            if ui.add_enabled(self.dedicated_server.is_some(), egui::Button::new("■ Stop WebRTC Signaling Service")).clicked() {
                                self.stop_dedicated_server();
                                ui.close_menu();
                            }
                            ui.separator();
                            ui.label(&self.dedicated_server_status);
                        });
                        ui.menu_button("Controllers", |ui| {
                            for (mode, label) in [
                                (ControllerKind::FirstPerson, "FirstPerson"),
                                (ControllerKind::ThirdPerson, "ThirdPerson"),
                                (ControllerKind::FlyMachine, "FlyMachine"),
                                (ControllerKind::Platformer2D, "Platformer (pseudo 2D)"),
                                (ControllerKind::Cinematic, "Cinematic Camera"),
                            ] {
                                if ui.selectable_label(self.controllers.active == mode, label).clicked() {
                                    if mode == ControllerKind::FirstPerson || mode == ControllerKind::FlyMachine {
                                        self.controllers.fps.feet_pos = self.scene.camera.position - Vec3::Y * self.controllers.fps.eye_height;
                                        self.controllers.fps.vel = Vec3::ZERO;
                                    }
                                    if mode == ControllerKind::Cinematic {
                                        self.controllers.cinematic.play();
                                        if !self.controllers.cinematic.playing {
                                            ui.label("Add at least two keyframes first.");
                                            continue;
                                        }
                                    } else {
                                        self.controllers.cinematic.stop();
                                    }
                                    self.controllers.active = mode;
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                            ui.label("Cinematic Camera Path");
                            if ui.add(egui::Slider::new(
                                &mut self.controllers.cinematic.path.duration_sec,
                                0.5..=60.0,
                            ).text("Duration (sec)")).changed() {
                                self.project.dirty = true;
                            }
                            ui.horizontal(|ui| {
                                ui.label("Interpolation");
                                egui::ComboBox::from_id_salt("cinematic_interpolation")
                                    .selected_text(match self.controllers.cinematic.path.interpolation {
                                        crate::input::CameraPathInterpolation::Linear => "Linear",
                                        crate::input::CameraPathInterpolation::CatmullRom => "Catmull-Rom",
                                    })
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_value(&mut self.controllers.cinematic.path.interpolation, crate::input::CameraPathInterpolation::CatmullRom, "Catmull-Rom").changed() {
                                            self.project.dirty = true;
                                        }
                                        if ui.selectable_value(&mut self.controllers.cinematic.path.interpolation, crate::input::CameraPathInterpolation::Linear, "Linear").changed() {
                                            self.project.dirty = true;
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                ui.label("Playback");
                                egui::ComboBox::from_id_salt("cinematic_loop_mode")
                                    .selected_text(match self.controllers.cinematic.path.loop_mode {
                                        crate::input::CameraPathLoopMode::Once => "Once",
                                        crate::input::CameraPathLoopMode::Loop => "Loop",
                                        crate::input::CameraPathLoopMode::PingPong => "Ping-Pong",
                                    })
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_value(&mut self.controllers.cinematic.path.loop_mode, crate::input::CameraPathLoopMode::Once, "Once").changed() {
                                            self.project.dirty = true;
                                        }
                                        if ui.selectable_value(&mut self.controllers.cinematic.path.loop_mode, crate::input::CameraPathLoopMode::Loop, "Loop").changed() {
                                            self.project.dirty = true;
                                        }
                                        if ui.selectable_value(&mut self.controllers.cinematic.path.loop_mode, crate::input::CameraPathLoopMode::PingPong, "Ping-Pong").changed() {
                                            self.project.dirty = true;
                                        }
                                    });
                            });
                            ui.horizontal(|ui| {
                                if ui.button("Add Current Camera Pose").clicked() {
                                    self.controllers.cinematic.add_current_pose(
                                        self.scene.camera.position,
                                        self.scene.camera.forward,
                                        self.scene.camera.fov_y_rad,
                                    );
                                    self.project.dirty = true;
                                }
                                if ui.button("Clear Path").clicked() {
                                    self.controllers.cinematic.path.keyframes.clear();
                                    self.controllers.cinematic.stop();
                                    self.project.dirty = true;
                                }
                            });
                            let mut remove_keyframe = None;
                            for (index, keyframe) in self.controllers.cinematic.path.keyframes.iter_mut().enumerate() {
                                ui.collapsing(format!("Keyframe {}", index + 1), |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("Position");
                                        for axis in 0..3 {
                                            if ui.add(egui::DragValue::new(&mut keyframe.position[axis]).speed(0.05)).changed() {
                                                self.project.dirty = true;
                                            }
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Look At");
                                        for axis in 0..3 {
                                            if ui.add(egui::DragValue::new(&mut keyframe.look_at[axis]).speed(0.05)).changed() {
                                                self.project.dirty = true;
                                            }
                                        }
                                    });
                                    if ui.add(egui::Slider::new(&mut keyframe.fov_deg, 10.0..=120.0).text("FOV")).changed() {
                                        self.project.dirty = true;
                                    }
                                    if ui.small_button("Remove Keyframe").clicked() {
                                        remove_keyframe = Some(index);
                                    }
                                });
                            }
                            if let Some(index) = remove_keyframe {
                                self.controllers.cinematic.path.keyframes.remove(index);
                                self.project.dirty = true;
                            }
                            ui.label(format!("{} keyframes", self.controllers.cinematic.path.keyframes.len()));
                            ui.horizontal(|ui| {
                                if ui.button("Play Path").clicked() {
                                    self.controllers.cinematic.play();
                                    if self.controllers.cinematic.playing {
                                        self.controllers.active = ControllerKind::Cinematic;
                                    }
                                }
                                if ui.button("Stop Path").clicked() {
                                    self.controllers.cinematic.stop();
                                    if self.controllers.active == ControllerKind::Cinematic {
                                        self.controllers.active = ControllerKind::Orbit;
                                    }
                                }
                            });
                            ui.separator();
                            let ctrl_entry = self
                                .entity_sub_scripts
                                .iter()
                                .find(|(_, ss)| ss.is_controller)
                                .map(|(eid, ss)| (*eid, ss.clone()));
                            if let Some((ctrl_eid, ctrl_ss)) = ctrl_entry {
                                let c_name = self
                                    .scene
                                    .entities
                                    .get(ctrl_eid)
                                    .map(|m| m.name.clone())
                                    .unwrap_or_else(|| "Controller".into());
                                ui.colored_label(
                                    egui::Color32::from_rgb(80, 220, 120),
                                    format!("🎮 Controller: {c_name}"),
                                );
                                if ui.button("Open Controller Sub-Script").clicked() {
                                    self.subscript_window.open_for_entity(ctrl_eid, &ctrl_ss);
                                    ui.close_menu();
                                }
                            } else {
                                ui.label("No entity marked as Controller.");
                                ui.small("Select an entity & click 'Create My Own Sub-Script' -> 'Mark as Controller'.");
                            }
                        });
                    });

                    ui.menu_button("Packages", |ui| {
                        if ui.button("Config…").clicked() {
                            self.show_package_config_popup = true;
                            ui.close_menu();
                        }
                        ui.separator();
                        let windows_icon = self.package_icon_id(
                            ui.ctx(),
                            "windows",
                            include_bytes!("../../../assets/icons/windows.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = windows_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Windows…").clicked() {
                                self.package_target_popup = Some(PackageTarget::Windows);
                                ui.close_menu();
                            }
                        });
                        let linux_icon = self.package_icon_id(
                            ui.ctx(),
                            "linux",
                            include_bytes!("../../../assets/icons/linux.webp"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = linux_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Linux…").clicked() {
                                self.package_target_popup = Some(PackageTarget::Linux);
                                ui.close_menu();
                            }
                            if !self.can_build_linux {
                                ui.small("Toolchain missing — open to inspect and validate.");
                            }
                        });
                        let macos_icon = self.package_icon_id(
                            ui.ctx(),
                            "macos",
                            include_bytes!("../../../assets/icons/macos.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = macos_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            let resp = ui
                                .add_enabled(self.can_build_macos, egui::Button::new("Build macOS…"))
                                .on_disabled_hover_text(
                                    "macOS builds require running the editor on macOS with Xcode SDK tools.",
                                );
                            if resp.clicked() {
                                self.package_target_popup = Some(PackageTarget::MacOS);
                                ui.close_menu();
                            }
                        });
                        let android_icon = self.package_icon_id(
                            ui.ctx(),
                            "android",
                            include_bytes!("../../../assets/icons/android.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = android_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Android…").clicked() {
                                self.package_target_popup = Some(PackageTarget::Android);
                                ui.close_menu();
                            }
                        });
                        ui.horizontal(|ui| {
                            if let Some(icon) = android_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Android TV…").clicked() {
                                self.package_target_popup = Some(PackageTarget::AndroidTv);
                                ui.close_menu();
                            }
                        });
                        let web_icon = self.package_icon_id(
                            ui.ctx(),
                            "html5",
                            include_bytes!("../../../assets/icons/html5.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = web_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Web / HTML5…").clicked() {
                                self.package_target_popup = Some(PackageTarget::Web);
                                ui.close_menu();
                            }
                        });
                        let steamdeck_icon = self.package_icon_id(
                            ui.ctx(),
                            "steamdeck",
                            include_bytes!("../../../assets/icons/steamdeck.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = steamdeck_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Steam Deck…").clicked() {
                                self.package_target_popup = Some(PackageTarget::SteamDeck);
                                ui.close_menu();
                            }
                        });
                        let rpi_icon = self.package_icon_id(
                            ui.ctx(),
                            "raspberrypi",
                            include_bytes!("../../../assets/icons/raspberrypi.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = rpi_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            if ui.button("Build Raspberry Pi 4/5…").clicked() {
                                self.package_target_popup = Some(PackageTarget::RaspberryPi);
                                ui.close_menu();
                            }
                        });
                        let ios_icon = self.package_icon_id(
                            ui.ctx(),
                            "ios",
                            include_bytes!("../../../assets/icons/ios.png"),
                        );
                        ui.horizontal(|ui| {
                            if let Some(icon) = ios_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(22.0, 22.0))));
                            }
                            ui.add_enabled(false, egui::Button::new("iOS (experimental)"));
                        });
                    });

                    ui.menu_button("View", |ui| {
                        ui.checkbox(&mut self.show_panels, "Master Editor Panels");
                        ui.separator();
                        ui.checkbox(
                            &mut self.subscript_window.is_open,
                            "Isolated Sub-Script Window",
                        );
                        ui.separator();
                        if ui
                            .checkbox(&mut self.show_hierarchy, "Scene Hierarchy")
                            .changed()
                            && self.show_hierarchy
                        {
                            self.show_panels = true;
                        }
                        if ui
                            .checkbox(&mut self.show_render_panel, "Render Pipeline")
                            .changed()
                            && self.show_render_panel
                        {
                            self.show_panels = true;
                        }
                        if ui
                            .checkbox(&mut self.show_node_canvas, "Visual Scripting & Shaders")
                            .changed()
                            && self.show_node_canvas
                        {
                            self.show_panels = true;
                        }
                        if ui
                            .checkbox(&mut self.show_assets_panel, "Assets Preview")
                            .changed()
                            && self.show_assets_panel
                        {
                            self.show_panels = true;
                        }
                        ui.separator();
                        if ui.button("Show All Panels").clicked() {
                            self.show_panels = true;
                            self.show_hierarchy = true;
                            self.show_render_panel = true;
                            self.show_node_canvas = true;
                            self.show_assets_panel = true;
                            ui.close_menu();
                        }
                        if ui.button("Hide All Panels").clicked() {
                            self.show_hierarchy = false;
                            self.show_render_panel = false;
                            self.show_node_canvas = false;
                            self.show_assets_panel = false;
                            ui.close_menu();
                        }
                    });

                    if ui.button("About").clicked() {
                        self.show_about_popup = !self.show_about_popup;
                    }

                    ui.separator();

                    ui.label("Project:");
                    if ui
                        .add(
                            egui::TextEdit::singleline(&mut self.project.name)
                                .desired_width(115.0),
                        )
                        .changed()
                    {
                        self.project.dirty = true;
                    }
                    let status_col = if self.project.file_path.is_none() || self.project.dirty {
                        egui::Color32::from_rgb(245, 195, 85)
                    } else {
                        egui::Color32::from_rgb(95, 220, 145)
                    };
                    let status_text = if self.project.file_path.is_none() {
                        if self.project.dirty {
                            "Unsaved*"
                        } else {
                            "Unsaved"
                        }
                    } else if self.project.dirty {
                        "Modified*"
                    } else {
                        "Saved"
                    };
                    ui.colored_label(status_col, status_text);
                    if !self.project.status_message.is_empty() {
                        ui.small(&self.project.status_message);
                    }

                    ui.separator();
                    ui.label("Gizmo:");
                    ui.selectable_value(&mut self.gizmo.mode, GizmoMode::Translate, "Move");
                    ui.selectable_value(&mut self.gizmo.mode, GizmoMode::Rotate, "Rotate");
                    ui.selectable_value(&mut self.gizmo.mode, GizmoMode::Scale, "Scale");

                    ui.separator();
                    ui.label("Controller:");
                    if ui
                        .selectable_label(self.controllers.active == ControllerKind::Orbit, "Orbit")
                        .clicked()
                    {
                        self.controllers.active = ControllerKind::Orbit;
                        self.controllers.cinematic.stop();
                    }
                    if ui
                        .selectable_label(self.controllers.active == ControllerKind::FirstPerson, "FPS")
                        .clicked()
                    {
                        self.controllers.active = ControllerKind::FirstPerson;
                        self.controllers.cinematic.stop();
                    }
                    if ui
                        .selectable_label(self.controllers.active == ControllerKind::Ortho2D, "Ortho2D")
                        .clicked()
                    {
                        self.controllers.active = ControllerKind::Ortho2D;
                        self.controllers.cinematic.stop();
                    }
                    ui.separator();
                    ui.label(format!("FPS: {:.0}", 1.0 / dt.max(0.001)));
                });
            });

            if self.show_panels {
                if self.show_hierarchy {
                    egui::SidePanel::left("hierarchy_panel")
                        .default_width(360.0)
                        .width_range(300.0..=520.0)
                        .resizable(true)
                        .show(ctx, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("hierarchy_panel_outer_scroll")
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    // Keep nested panel scrollbars clear of the outer panel scrollbar.
                                    ui.set_width((ui.available_width() - 30.0).max(0.0));
                                    self.hierarchy.draw(
                                        ui,
                                        &mut self.scene,
                                        &mut self.physics,
                                        &mut self.net,
                                        &mut self.renderer,
                                        &self.assets,
                                        rhi,
                                        &mut self.ui_canvas,
                                        &self.entity_sub_scripts,
                                        &self.hierarchy_hidden_entities,
                                        &self.imported_animations,
                                        &self.dedicated_server_status,
                                        &self.signaling_log,
                                    );

                                    let pending = std::mem::take(&mut self.hierarchy.pending_material_assignments);
                                    for (entity, previous_id, asset_path) in pending {
                                        if asset_path.is_empty() {
                                            let Some((base_color, metallic, roughness, emissive)) = self.renderer.material_snapshot(previous_id) else {
                                                continue;
                                            };
                                            let textures = self.hierarchy.material_textures.get(&previous_id).cloned().unwrap_or_default();
                                            let detached_id = self.renderer.push_material(
                                                rhi,
                                                &PbrMaterialAsset {
                                                    name: "DetachedMaterial".into(),
                                                    base_color,
                                                    metallic,
                                                    roughness,
                                                    emissive,
                                                    ior: 1.5,
                                                    transmission: 0.0,
                                                },
                                            );
                                            for instance in self.scene.instances.iter_mut()
                                                .filter(|instance| instance.entity == entity && instance.material == previous_id)
                                            {
                                                instance.material = detached_id;
                                            }
                                            self.hierarchy.material_assets.remove(&(entity, previous_id));
                                            self.hierarchy.material_textures.insert(detached_id, textures);
                                            self.project.dirty = true;
                                            self.hierarchy.scene_modified = true;
                                            continue;
                                        }
                                        let cached_id = self.hierarchy.material_assets.iter()
                                            .find_map(|((_, material_id), path)| (path == &asset_path).then_some(*material_id));
                                        let material_id = if let Some(cached_id) = cached_id {
                                            cached_id
                                        } else {
                                            match self.assets.load_material_document(&asset_path) {
                                                Ok(Some(document)) => {
                                                    let material_id = self.renderer.push_material(
                                                        rhi,
                                                        &PbrMaterialAsset {
                                                            name: document.name.clone(),
                                                            base_color: document.base_color_factor,
                                                            metallic: document.metallic_factor,
                                                            roughness: document.roughness_factor,
                                                            emissive: document.emissive_factor,
                                                            ior: 1.5,
                                                            transmission: 0.0,
                                                        },
                                                    );
                                                    self.hierarchy.material_textures.insert(material_id, document.textures);
                                                    material_id
                                                }
                                                Ok(None) => {
                                                    self.project.status_message = format!("Material asset not found: {asset_path}");
                                                    continue;
                                                }
                                                Err(error) => {
                                                    self.project.status_message = error;
                                                    continue;
                                                }
                                            }
                                        };
                                        let mut assigned = false;
                                        for instance in self.scene.instances.iter_mut()
                                            .filter(|instance| instance.entity == entity && instance.material == previous_id)
                                        {
                                            instance.material = material_id;
                                            assigned = true;
                                        }
                                        if assigned {
                                            self.hierarchy.material_assets.remove(&(entity, previous_id));
                                            self.hierarchy.material_assets.insert((entity, material_id), asset_path);
                                            self.project.dirty = true;
                                            self.hierarchy.scene_modified = true;
                                        }
                                    }
                                    let edited_materials = std::mem::take(&mut self.hierarchy.pending_material_edits);
                                    for material_id in edited_materials {
                                        let Some(asset_path) = self.hierarchy.material_assets.iter()
                                            .find_map(|((_, id), path)| (*id == material_id).then(|| path.clone()))
                                        else {
                                            continue;
                                        };
                                        let Some((base_color, metallic, roughness, emissive)) = self.renderer.material_snapshot(material_id) else {
                                            continue;
                                        };
                                        if let Ok(Some(mut document)) = self.assets.load_material_document(&asset_path) {
                                            document.base_color_factor = base_color;
                                            document.metallic_factor = metallic;
                                            document.roughness_factor = roughness;
                                            document.emissive_factor = emissive;
                                            document.textures = self.hierarchy.material_textures.get(&material_id).cloned().unwrap_or_default();
                                            if let Err(error) = self.assets.save_material_document(&asset_path, &document) {
                                                self.project.status_message = error;
                                            } else {
                                                self.project.status_message = format!("Updated shared material: {asset_path}");
                                            }
                                        }
                                    }
                                    crate::ui::hierarchy::sync_material_texture_atlas(
                                        &mut self.renderer,
                                        rhi,
                                        &self.hierarchy.material_textures,
                                        &self.assets,
                                    );
                                });
                        });
                }

                if self.show_render_panel || self.show_assets_panel {
                    egui::SidePanel::right("right_inspector_panel")
                        .default_width(290.0)
                        .show(ctx, |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("right_panel_scroll")
                                .show(ui, |ui| {
                                    if self.show_render_panel {
                                        let before_render = (
                                            self.renderer.settings.enable_hiz_occlusion,
                                            self.renderer.settings.enable_ssr,
                                            self.renderer.settings.enable_contact_shadows,
                                            self.renderer.settings.enable_postfx,
                                            self.renderer.settings.enable_bloom,
                                            self.renderer.settings.enable_fxaa,
                                            self.renderer.settings.enable_motion_blur,
                                            self.renderer.settings.pcss_softness.to_bits(),
                                            self.renderer.settings.bloom_strength.to_bits(),
                                            self.renderer.settings.motion_blur_strength.to_bits(),
                                            self.renderer.settings.exposure.to_bits(),
                                            self.renderer.settings.cull_mode,
                                        );
                                        draw_render_debugger(
                                            ui,
                                            &mut self.renderer.settings,
                                            &self.renderer.stats,
                                        );
                                        let after_render = (
                                            self.renderer.settings.enable_hiz_occlusion,
                                            self.renderer.settings.enable_ssr,
                                            self.renderer.settings.enable_contact_shadows,
                                            self.renderer.settings.enable_postfx,
                                            self.renderer.settings.enable_bloom,
                                            self.renderer.settings.enable_fxaa,
                                            self.renderer.settings.enable_motion_blur,
                                            self.renderer.settings.pcss_softness.to_bits(),
                                            self.renderer.settings.bloom_strength.to_bits(),
                                            self.renderer.settings.motion_blur_strength.to_bits(),
                                            self.renderer.settings.exposure.to_bits(),
                                            self.renderer.settings.cull_mode,
                                        );
                                        if before_render != after_render {
                                            self.project.dirty = true;
                                            self.has_uncommitted_edit = true;
                                        }
                                        if self.show_assets_panel {
                                            ui.separator();
                                        }
                                    }
                                    if self.show_assets_panel {
                                        let act = self.assets_panel.draw(ui, &mut self.assets);
                                        if !matches!(act, AssetsPanelAction::None) {
                                            self.pending_asset_action = act;
                                        }
                                    }
                                });
                        });
                }

                if self.show_node_canvas {
                    egui::TopBottomPanel::bottom("node_graph_panel")
                        .default_height(285.0)
                        .resizable(true)
                        .show(ctx, |ui| {
                            self.node_canvas.draw(ui, &mut self.assets);
                        });
                }
            }

            if self.show_package_config_popup {
                let mut open = self.show_package_config_popup;
                let mut close_clicked = false;
                egui::Window::new("Package Toolchain Configuration")
                    .open(&mut open)
                    .resizable(true)
                    .default_width(560.0)
                    .frame(egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(16.0)))
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.label("Set up the external toolchains used by platform packaging.");
                        ui.separator();
                        ui.collapsing("Windows / Desktop", |ui| {
                            ui.label("Desktop icon file (.ico, .png or .icns; optional)");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.desktop_icon_path)
                                .desired_width(f32::INFINITY));
                            match self.package_config.validate_desktop_icon() {
                                Ok(Some(_)) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Icon file validated; copied into desktop package output"); }
                                Ok(None) => { ui.colored_label(egui::Color32::GRAY, "No custom icon selected"); }
                                Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                            }
                            ui.checkbox(&mut self.package_config.desktop_start_fullscreen, "Start desktop app in fullscreen");
                            ui.small("Fullscreen startup is applied by the desktop window backend on supported platforms.");
                        });
                        ui.separator();
                        ui.collapsing("Android", |ui| {
                            ui.label("Android SDK root");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.android_sdk_path)
                                .desired_width(f32::INFINITY));
                            match self.package_config.validate_android_sdk() {
                                Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Valid Android SDK"); }
                                Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                            }
                            ui.separator();
                            ui.label("Android NDK root");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.android_ndk_path)
                                .desired_width(f32::INFINITY));
                            match self.package_config.validate_ndk() {
                                Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Valid Android NDK"); }
                                Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                            }
                            ui.separator();
                            ui.label("Android Gradle project (optional; needed for signed AAB)");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.android_gradle_project)
                                .desired_width(f32::INFINITY));
                            let gradle_path = Path::new(self.package_config.android_gradle_project.trim());
                            if self.package_config.android_gradle_project.trim().is_empty() {
                                ui.colored_label(egui::Color32::GRAY, "Not configured — Android native .so builds remain available");
                            } else if gradle_path.is_absolute() && gradle_path.join("app").is_dir() {
                                ui.colored_label(egui::Color32::LIGHT_GREEN, "Android Gradle app folder found");
                            } else {
                                ui.colored_label(egui::Color32::YELLOW, "Expected an absolute path containing app/");
                            }
                            ui.separator();
                            ui.label("Google Play upload keystore");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.android_keystore_path)
                                .desired_width(f32::INFINITY));
                            ui.horizontal(|ui| {
                                ui.label("Key alias");
                                ui.add(egui::TextEdit::singleline(&mut self.package_config.android_key_alias)
                                    .desired_width(220.0));
                            });
                            ui.small("Keystore passwords are entered in the Android build popup and are never saved in this config.");
                        });
                        ui.separator();
                        ui.collapsing("Web / Emscripten", |ui| {
                            ui.label("Emscripten SDK root");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.emsdk_path)
                                .desired_width(f32::INFINITY));
                            match self.package_config.validate_emsdk() {
                                Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Valid Emscripten SDK"); }
                                Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                            }
                        });
                        ui.separator();
                        ui.collapsing("Jolt Physics (shared)", |ui| {
                            ui.label("Jolt Physics repository (absolute path)");
                            ui.add(egui::TextEdit::singleline(&mut self.package_config.jolt_physics_path)
                                .desired_width(f32::INFINITY));
                            match self.package_config.validate_jolt() {
                                Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Valid Jolt source tree"); }
                                Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                            }
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Save Configuration").clicked() {
                                match self.package_config.save() {
                                    Ok(()) => self.package_status = "Package configuration saved.".into(),
                                    Err(e) => self.package_status = e,
                                }
                            }
                            if ui.button("Close").clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                self.show_package_config_popup = open && !close_clicked;
            }

            if self.show_package_popup {
                let mut open = self.show_package_popup;
                let mut close_clicked = false;
                egui::Window::new("Export Project Bundle")
                    .open(&mut open)
                    .resizable(true)
                    .default_width(410.0)
                    .frame(egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(16.0)))
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.label("Export a standalone project bundle (.voodoo.json + manifest + assets).");
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label("Project Name:");
                            if ui
                                .add(
                                    egui::TextEdit::singleline(&mut self.project.name)
                                        .desired_width(180.0),
                                )
                                .changed()
                            {
                                self.project.dirty = true;
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label("Output Folder:");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.package_output_dir)
                                    .desired_width(180.0),
                            );
                        });
                        ui.checkbox(&mut self.package_include_assets, "Copy assets/ into package");
                        ui.separator();
                        ui.label(format!(
                            "Bundle Summary: {} entities | {} lights | {} shader nodes | {} script nodes | {} assets",
                            self.scene.entities.len(),
                            self.scene.lights.len(),
                            self.node_canvas.shader_graph.nodes.len(),
                            self.node_canvas.script_graph.nodes.len(),
                            self.assets.entries.len()
                        ));
                        if !self.package_status.is_empty() {
                            ui.colored_label(
                                egui::Color32::from_rgb(120, 225, 155),
                                &self.package_status,
                            );
                        }
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.button("Build Package").clicked() {
                                self.pending_build_package = true;
                            }
                            if ui.button("Close").clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                self.show_package_popup = open && !close_clicked;
            }

            if let Some(path) = self.pending_delete_project.clone() {
                let is_open_project = self.project.file_path.as_deref() == Some(path.as_str());
                let mut confirm_remove = false;
                let mut cancel_remove = false;
                egui::Window::new("Remove Saved Project?")
                    .collapsible(false)
                    .resizable(false)
                    .show(ctx, |ui| {
                        ui.label(format!("Permanently remove {path}?"));
                        if is_open_project {
                            ui.colored_label(
                                egui::Color32::YELLOW,
                                "This project is open. Removing its file will not close it; saving later will recreate the file.",
                            );
                        }
                        ui.horizontal(|ui| {
                            if ui
                                .add(
                                    egui::Button::new(egui::RichText::new("Remove").color(egui::Color32::WHITE))
                                        .fill(egui::Color32::from_rgb(190, 35, 35)),
                                )
                                .clicked()
                            {
                                confirm_remove = true;
                            }
                            if ui.button("Cancel").clicked() {
                                cancel_remove = true;
                            }
                        });
                    });
                if confirm_remove {
                    match self.project.remove_saved_project(&path) {
                        Ok(()) => {}
                        Err(error) => self.project.status_message = error,
                    }
                    self.pending_delete_project = None;
                } else if cancel_remove {
                    self.pending_delete_project = None;
                }
            }

            if let Some(target) = self.package_target_popup {
                let mut open = true;
                let mut close_clicked = false;
                let title = match target {
                    PackageTarget::Windows => "Build Windows Package",
                    PackageTarget::Linux => "Build Linux Package",
                    PackageTarget::MacOS => "Build macOS Package",
                    PackageTarget::Android => "Build Android Package",
                    PackageTarget::AndroidTv => "Build Android TV Package",
                    PackageTarget::Web => "Build Web Package",
                    PackageTarget::SteamDeck => "Build Steam Deck Package",
                    PackageTarget::RaspberryPi => "Build Raspberry Pi Package",
                };
                egui::Window::new(title)
                    .open(&mut open)
                    .resizable(true)
                    .default_width(490.0)
                    .frame(egui::Frame::window(&ctx.style()).inner_margin(egui::Margin::same(16.0)))
                    .show(ctx, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let (icon_key, icon_bytes, platform_label): (&str, &[u8], &str) = match target {
                            PackageTarget::Windows => (
                                "windows",
                                include_bytes!("../../../assets/icons/windows.png"),
                                "Windows Desktop",
                            ),
                            PackageTarget::Linux => (
                                "linux",
                                include_bytes!("../../../assets/icons/linux.webp"),
                                "Linux Desktop (x86_64)",
                            ),
                            PackageTarget::MacOS => (
                                "macos",
                                include_bytes!("../../../assets/icons/macos.png"),
                                "macOS App Bundle",
                            ),
                            PackageTarget::Android => (
                                "android",
                                include_bytes!("../../../assets/icons/android.png"),
                                "Android",
                            ),
                            PackageTarget::AndroidTv => (
                                "android",
                                include_bytes!("../../../assets/icons/android.png"),
                                "Android TV",
                            ),
                            PackageTarget::Web => (
                                "html5",
                                include_bytes!("../../../assets/icons/html5.png"),
                                "HTML5 / Web",
                            ),
                            PackageTarget::SteamDeck => (
                                "steamdeck",
                                include_bytes!("../../../assets/icons/steamdeck.png"),
                                "Steam Deck / SteamOS",
                            ),
                            PackageTarget::RaspberryPi => (
                                "raspberrypi",
                                include_bytes!("../../../assets/icons/raspberrypi.png"),
                                "Raspberry Pi 4/5 · Linux ARM64",
                            ),
                        };
                        let platform_icon = self.package_icon_id(ui.ctx(), icon_key, icon_bytes);
                        ui.horizontal(|ui| {
                            if let Some(icon) = platform_icon {
                                ui.add(egui::Image::new((icon, egui::vec2(30.0, 30.0))));
                            }
                            ui.heading(platform_label);
                        });
                        ui.separator();
                        let output = match target {
                            PackageTarget::Windows => &mut self.package_windows_output,
                            PackageTarget::Linux => &mut self.package_linux_output,
                            PackageTarget::MacOS => &mut self.package_macos_output,
                            PackageTarget::Android => &mut self.package_android_output,
                            PackageTarget::AndroidTv => &mut self.package_android_tv_output,
                            PackageTarget::Web => &mut self.package_web_output,
                            PackageTarget::SteamDeck => &mut self.package_steamdeck_output,
                            PackageTarget::RaspberryPi => &mut self.package_raspberry_pi_output,
                        };
                        ui.label("Output folder");
                        ui.add(egui::TextEdit::singleline(output).desired_width(f32::INFINITY));
                        ui.small("Relative paths are resolved from the Voodoo Rust workspace root.");
                        if let Err(e) = package_path_status(output) {
                            ui.colored_label(egui::Color32::YELLOW, e);
                        } else {
                            ui.colored_label(egui::Color32::LIGHT_GREEN, "Output path looks valid (folder will be created)");
                        }
                        ui.separator();
                        match target {
                            PackageTarget::Windows => {
                                ui.label("Windows x64 · Cargo release profile");
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                if self.package_use_jolt {
                                    if let Err(e) = self.package_config.validate_jolt() {
                                        ui.colored_label(egui::Color32::YELLOW, e);
                                    } else {
                                        ui.colored_label(egui::Color32::LIGHT_GREEN, "Jolt path valid");
                                    }
                                }
                            }
                            PackageTarget::Linux => {
                                ui.label("Linux x86_64 · Cargo release profile");
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                ui.horizontal(|ui| {
                                    if ui.button("Validate toolchain").clicked() {
                                        match linux_package_toolchain_status() {
                                            Ok(()) => {
                                                self.can_build_linux = true;
                                                self.linux_toolchain_status = "Linux packaging toolchain ready.".into();
                                            }
                                            Err(error) => {
                                                self.can_build_linux = false;
                                                self.linux_toolchain_status = error;
                                            }
                                        }
                                    }
                                    if self.can_build_linux {
                                        ui.colored_label(egui::Color32::LIGHT_GREEN, "Ready");
                                    } else {
                                        ui.colored_label(egui::Color32::YELLOW, "Not ready");
                                    }
                                });
                                if self.can_build_linux {
                                    ui.label(self.linux_toolchain_status.as_str());
                                } else {
                                    ui.colored_label(egui::Color32::YELLOW, self.linux_toolchain_status.as_str());
                                }
                                ui.small("Windows cross-build requires x86_64-linux-gnu-gcc and the Rust x86_64-unknown-linux-gnu target.");
                                ui.small("Builds a standalone Linux binary and copies assets/ into the package folder.");
                            }
                            PackageTarget::MacOS => {
                                ui.label("macOS · Cargo release profile + .app bundle");
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                if !self.can_build_macos {
                                    ui.colored_label(egui::Color32::YELLOW, "Requires running the editor on macOS with Xcode SDK tools.");
                                }
                                ui.small("Creates VoodooRust.app with Info.plist and bundled assets/.");
                            }
                            PackageTarget::Android | PackageTarget::AndroidTv => {
                                ui.label(if target == PackageTarget::AndroidTv {
                                    "Android TV native libraries · cargo-ndk"
                                } else {
                                    "Android native libraries · cargo-ndk"
                                });
                                match self.package_config.validate_ndk() {
                                    Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Android NDK ready"); }
                                    Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                                }
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut self.package_android_arm64, "arm64-v8a");
                                    if target == PackageTarget::AndroidTv {
                                        ui.checkbox(&mut self.package_android_x86_64, "x86_64");
                                    } else {
                                        ui.checkbox(&mut self.package_android_armv7, "armeabi-v7a");
                                    }
                                });
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                ui.separator();
                                ui.checkbox(&mut self.package_android_signing, "Create and sign Google Play AAB");
                                if self.package_android_signing {
                                    ui.label(format!("Gradle project: {}", self.package_config.android_gradle_project));
                                    ui.label(format!("Keystore: {}", self.package_config.android_keystore_path));
                                    ui.label(format!("Alias: {}", self.package_config.android_key_alias));
                                    ui.horizontal(|ui| {
                                        ui.label("Keystore password");
                                        ui.add(egui::TextEdit::singleline(&mut self.package_android_password)
                                            .password(true)
                                            .desired_width(190.0));
                                    });
                                    ui.small("Builds app:bundleRelease and signs the resulting .aab for Google Play.");
                                } else {
                                    ui.small("Builds Android .so libraries. Configure a Gradle project and enable signing for a Play Store .aab.");
                                }
                            }
                            PackageTarget::Web => {
                                ui.label("WebAssembly · wasm32-unknown-emscripten · wasm-release");
                                match self.package_config.validate_emsdk() {
                                    Ok(_) => { ui.colored_label(egui::Color32::LIGHT_GREEN, "Emscripten SDK ready"); }
                                    Err(e) => { ui.colored_label(egui::Color32::YELLOW, e); }
                                }
                            }
                            PackageTarget::SteamDeck => {
                                ui.label("Steam Deck / Linux x86_64 · Cargo release profile");
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                ui.small("Builds a Linux x86_64 executable and copies assets/ into the package folder.");
                            }
                            PackageTarget::RaspberryPi => {
                                ui.label("Raspberry Pi 4/5 · aarch64-unknown-linux-gnu");
                                ui.checkbox(&mut self.package_use_jolt, "Compile with Jolt Physics (jolt-cpp)");
                                ui.small("Requires the aarch64-linux-gnu-gcc cross-compiler and the Rust aarch64-unknown-linux-gnu target.");
                                ui.small("Builds a 64-bit Linux executable and copies assets/ into the package folder.");
                            }
                        }
                        if !self.package_status.is_empty() {
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("Build output");
                                if ui.button("Copy output").clicked() {
                                    ui.ctx().copy_text(self.package_status.clone());
                                }
                            });
                            egui::ScrollArea::vertical()
                                .max_height(280.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(
                                            egui::RichText::new(&self.package_status).monospace(),
                                        )
                                        .selectable(true),
                                    );
                                });
                        }
                        ui.separator();
                        let target_supported = match target {
                            PackageTarget::Linux => self.can_build_linux,
                            PackageTarget::MacOS => self.can_build_macos,
                            _ => true,
                        };
                        ui.horizontal(|ui| {
                            if ui.add_enabled(!self.package_build_running && target_supported, egui::Button::new("Build")).clicked() {
                                self.pending_package_build = Some(target);
                            }
                            if self.package_build_running {
                                ui.spinner();
                                ui.label("Build running…");
                            }
                            if ui.button("Close").clicked() {
                                close_clicked = true;
                            }
                        });
                    });
                if !open || close_clicked {
                    self.package_target_popup = None;
                }
            }

            if self.show_about_popup {
                let mut open = self.show_about_popup;
                let mut close_clicked = false;
                let about_emblem = self.package_icon_id(
                    ctx,
                    "about-skull-emblem",
                    include_bytes!("../../../assets/Voodoo Rust Skull Emblem.png"),
                );
                egui::Window::new("About Voodoo Rust")
                    .open(&mut open)
                    .resizable(false)
                    .default_width(400.0)
                    .show(ctx, |ui| {
                        if let Some(texture) = about_emblem {
                            ui.vertical_centered(|ui| {
                                ui.add(egui::Image::new((texture, egui::vec2(360.0, 360.0))));
                            });
                        }
                        ui.heading("Voodoo Rust");
                        ui.label(format!("Author: {}", env!("CARGO_PKG_AUTHORS")));
                        ui.label("Version 0.1.0 — Rust + WebGPU / Emdawn 3D Engine & Editor");
                        ui.separator();
                        ui.label("Architecture:");
                        ui.small("• Flat SoA ECS Scene, Lights & Planar Water entities");
                        ui.small("• RHI GPU-Driven Forward/Deferred Pipeline (Hi-Z, PCSS, SSR, Bloom)");
                        ui.small("• Visual Scripting Bytecode VM & WGSL Node Graph (naga)");
                        ui.small("• Custom Kinematic AABB Solver & Rigid-Body Physics");
                        ui.separator();
                        ui.label("Controls:");
                        ui.small("• Right-Drag: Orbit Camera | Scroll: Zoom");
                        ui.small("• Gizmo: Select entity in Scene Hierarchy, drag X/Y/Z handles");
                        ui.small("• Undo / Redo: Ctrl+Z / Ctrl+Y (or Edit menu)");
                        ui.separator();
                        ui.label("Licenses & Asset Attribution:");
                        ui.small("• Engine Source: Apache-2.0 License");
                        ui.small("• Mixamo (mixamo.com): Character models & animation clips in assets/ are royalty-free assets provided by Adobe Mixamo under the Adobe General Terms of Use / Mixamo License (attribution: mixamo.com). Do not redistribute raw Mixamo source files as standalone stock assets.");
                        ui.separator();
                        if ui.button("Close").clicked() {
                            close_clicked = true;
                        }
                    });
                self.show_about_popup = open && !close_clicked;
            }

            self.subscript_window.draw(
                ctx,
                &mut self.scene,
                &mut self.entity_sub_scripts,
                &self.assets,
                &mut self.physics,
                &mut self.entity_physics_desc,
                &self.mesh_buckets,
            );

            let viewport_rect = ctx.available_rect();
            let screen_rect = ctx.screen_rect();
            viewport_rect_out = Some(viewport_rect);
            screen_rect_out = Some(screen_rect);
            if !self.subscript_window.is_open && self.gizmo.draw_and_interact(
                ctx,
                viewport_rect,
                screen_rect,
                self.hierarchy.selected_entity,
                &mut self.scene,
                &mut self.physics,
            ) {
                self.project.dirty = true;
                self.has_uncommitted_edit = true;
            }

            if !self.subscript_window.is_open && self.ui_canvas.enabled && !self.ui_canvas.elements.is_empty() {
                egui::Area::new(egui::Id::new("game_ui_overlay_area"))
                    .order(egui::Order::Middle)
                    .fixed_pos(viewport_rect.min)
                    .show(ctx, |ui| {
                        ui.set_clip_rect(viewport_rect);
                        let (ui_event, clicked_ui_id) = self.ui_canvas.draw_overlay(
                            ui,
                            viewport_rect,
                            self.node_canvas.script_running,
                            self.hierarchy.selected_ui_element,
                        );
                        if let Some(id) = clicked_ui_id {
                            self.hierarchy.selected_ui_element = Some(id);
                            self.hierarchy.selected_entity = None;
                        }
                        if let Some(ev) = ui_event {
                            self.pending_ui_events.push(ev);
                        }
                    });
            }

            if let Some(ref mut h) = hud_hook {
                h(self, ctx);
            }
        });
        self.hud_hook = hud_hook;

        if !self.pending_ui_events.is_empty() {
            let ui_events = std::mem::take(&mut self.pending_ui_events);
            for ev in ui_events {
                match ev {
                    UiInteractionEvent::Clicked { name, .. } => {
                        self.dispatch_ui_script_event(rhi, dt, name, true, 1.0, 1);
                    }
                    UiInteractionEvent::Toggled { name, is_on, .. } => {
                        self.dispatch_ui_script_event(
                            rhi,
                            dt,
                            name,
                            is_on,
                            if is_on { 1.0 } else { 0.0 },
                            2,
                        );
                    }
                    UiInteractionEvent::SliderChanged { name, value, .. } => {
                        self.dispatch_ui_script_event(rhi, dt, name, value > 0.5, value, 3);
                    }
                }
            }
        }

        if self.node_canvas.play_requested {
            self.node_canvas.play_requested = false;
            self.script_runtime_baseline = Some(self.scene.entities.keys().collect());
            self.script_runtime_light_baseline = Some(self.scene.lights.keys().collect());
            self.script_runtime_probe_baseline = Some(self.scene.probes.keys().collect());
            self.script_vm = ScriptVm::new();
            self.on_start_dispatched = false;
            self.node_canvas.script_running = true;
            self.node_canvas.script_status = "VM running".into();
        }
        if self.node_canvas.stop_requested {
            self.node_canvas.stop_requested = false;
            self.node_canvas.script_running = false;
            self.script_vm = ScriptVm::new();
            self.on_start_dispatched = false;
            if let Some(baseline) = self.script_runtime_baseline.take() {
                let baseline: std::collections::HashSet<EntityId> = baseline.into_iter().collect();
                let spawned: Vec<EntityId> = self.scene.entities.keys()
                    .filter(|entity| !baseline.contains(entity))
                    .collect();
                for entity in spawned {
                    self.despawn_entity_full(entity);
                }
                self.imported_animations.retain(|(_, entities)| {
                    entities.iter().any(|entity| self.scene.entities.contains_key(*entity))
                });
            }
            if let Some(baseline) = self.script_runtime_light_baseline.take() {
                let baseline: std::collections::HashSet<LightId> = baseline.into_iter().collect();
                let spawned: Vec<LightId> = self.scene.lights.keys()
                    .filter(|light| !baseline.contains(light))
                    .collect();
                for light in spawned { self.scene.lights.remove(light); }
            }
            if let Some(baseline) = self.script_runtime_probe_baseline.take() {
                let baseline: std::collections::HashSet<ProbeId> = baseline.into_iter().collect();
                let spawned: Vec<ProbeId> = self.scene.probes.keys()
                    .filter(|probe| !baseline.contains(probe))
                    .collect();
                for probe in spawned { self.scene.probes.remove(probe); }
            }
            self.scene.update_transforms(0.0);
            self.node_canvas.script_status = "VM stopped — runtime objects removed".into();
        }

        let fallback_rect = self.egui_ctx.screen_rect();
        let viewport_rect = viewport_rect_out.unwrap_or(fallback_rect);
        let screen_rect = screen_rect_out.unwrap_or(fallback_rect);
        let pointer_in_viewport = self.pointer_pos.map_or(false, |pos| {
            viewport_rect.contains(pos)
                && !self.egui_ctx.wants_pointer_input()
                && !self.gizmo.is_interacting()
        });
        let current_hit = if pointer_in_viewport {
            self.pointer_pos
                .and_then(|pos| pick_scene_mesh(&self.scene, pos, screen_rect))
        } else {
            None
        };

        if primary_clicked && pointer_in_viewport {
            if let Some(hit) = current_hit {
                self.dispatch_pointer_script_event(rhi, dt, EventKind::OnRayHit, hit, false);
            }
        }

        let previous_hit = self.last_hovered;
        if previous_hit.map(|hit| hit.0) != current_hit.map(|hit| hit.0) {
            if let Some(hit) = previous_hit {
                self.dispatch_pointer_script_event(rhi, dt, EventKind::OnHover, hit, false);
            }
            if let Some(hit) = current_hit {
                self.dispatch_pointer_script_event(rhi, dt, EventKind::OnHover, hit, true);
            }
        }
        self.last_hovered = current_hit;

        self.keys.clear_just_pressed();

        if self.hierarchy.scene_modified {
            self.hierarchy.scene_modified = false;
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }
        if self.node_canvas.modified {
            self.node_canvas.modified = false;
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if let Some(kind) = self.hierarchy.pending_spawn_object.take() {
            self.spawn_editor_primitive(rhi, kind);
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if let Some(name) = self.hierarchy.pending_spawn_geometry.take() {
            self.spawn_editor_geometry(rhi, &name);
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if let Some(eid) = self.hierarchy.pending_create_subscript.take() {
            let root_name = self
                .scene
                .entities
                .get(eid)
                .map(|m| m.name.clone())
                .unwrap_or_else(|| "Object".into());
            let ss = SubScriptData::new(&root_name, false);
            if let Ok(prog) = compile_visual_script(&ss.graph) {
                self.entity_compiled_sub_scripts.insert(eid, prog);
                self.entity_sub_script_vms.insert(eid, ScriptVm::new());
            }
            self.entity_sub_scripts.insert(eid, ss.clone());
            self.subscript_window.open_for_entity(eid, &ss);
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if let Some(eid) = self.hierarchy.pending_open_subscript.take() {
            if let Some(ss) = self.entity_sub_scripts.get(&eid).cloned() {
                self.subscript_window.open_for_entity(eid, &ss);
            }
        }

        if let Some(eid) = self.hierarchy.pending_delete_entity.take() {
            self.despawn_entity_full(eid);
            self.hierarchy.selected_entity = self.scene.entities.keys().next();
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if let Some(kind) = self.subscript_window.pending_add_child.take() {
            if let Some(root_eid) = self.subscript_window.active_root_entity {
                let root_name = self
                    .scene
                    .entities
                    .get(root_eid)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Root".into());
                let child_count = self.scene.children_of(root_eid).len() + 1;
                let offset = Vec3::new((child_count as f32 * 1.5) - 1.5, 1.25, 0.0);
                let tr = Transform::from_position(offset);

                match kind {
                    PendingSpawnKind::Cube => {
                        let name = format!("{root_name}_ChildCube_{child_count}");
                        let eid = self.scene.spawn_entity(&name, tr, Some(root_eid));
                        self.entity_primitives.insert(eid, SavedPrimitiveKind::Box);
                        let b = create_box(Vec3::splat(0.75));
                        let mesh = self.renderer.geometry.push_geometry(&b);
                        self.mesh_hull_points
                            .insert(mesh, b.vertices.iter().map(|v| v.position).collect());
                        self.mesh_buckets.insert(mesh, b.clone());
                let mat = self.renderer.push_material(
                            rhi,
                            &PbrMaterialAsset {
                                name: format!("{name}_Mat"),
                                base_color: [0.35, 0.75, 0.95, 1.0],
                                metallic: 0.2,
                                roughness: 0.4,
                                emissive: [0.0; 3],
                                ior: 1.5,
                                transmission: 0.0,
                            },
                        );
                        self.scene.attach_mesh(eid, mesh, mat, b.bounds);
                        let desc = BodyDesc {
                            shape: BodyShape::Box {
                                half_extents: Vec3::splat(0.75),
                            },
                            motion: MotionType::Kinematic,
                            mass: 2.0,
                            restitution: 0.3,
                        };
                        self.physics.add_body(eid, tr, desc.clone());
                        self.entity_physics_desc.insert(eid, desc);
                        self.subscript_window.selected_child = Some(eid);
                    }
                    PendingSpawnKind::Sphere => {
                        let name = format!("{root_name}_ChildSphere_{child_count}");
                        let eid = self.scene.spawn_entity(&name, tr, Some(root_eid));
                        self.entity_primitives
                            .insert(eid, SavedPrimitiveKind::Sphere);
                        let b = create_pbr_sphere(0.85, 24, 32);
                        let mesh = self.renderer.geometry.push_geometry(&b);
                        self.mesh_hull_points
                            .insert(mesh, b.vertices.iter().map(|v| v.position).collect());
                        self.mesh_buckets.insert(mesh, b.clone());
                        let mat = self.renderer.push_material(
                            rhi,
                            &PbrMaterialAsset {
                                name: format!("{name}_Mat"),
                                base_color: [0.95, 0.45, 0.35, 1.0],
                                metallic: 0.3,
                                roughness: 0.3,
                                emissive: [0.0; 3],
                                ior: 1.5,
                                transmission: 0.0,
                            },
                        );
                        self.scene.attach_mesh(eid, mesh, mat, b.bounds);
                        let desc = BodyDesc {
                            shape: BodyShape::Sphere { radius: 0.85 },
                            motion: MotionType::Kinematic,
                            mass: 2.0,
                            restitution: 0.4,
                        };
                        self.physics.add_body(eid, tr, desc.clone());
                        self.entity_physics_desc.insert(eid, desc);
                        self.subscript_window.selected_child = Some(eid);
                    }
                    PendingSpawnKind::PlanarWater => {
                        let name = format!("{root_name}_ChildWater_{child_count}");
                        let eid = self.scene.spawn_entity(&name, tr, Some(root_eid));
                        self.entity_primitives
                            .insert(eid, SavedPrimitiveKind::PlanarWater);
                        self.subscript_window.selected_child = Some(eid);
                    }
                }
                self.scene.transforms.propagate();
                self.project.dirty = true;
                self.has_uncommitted_edit = true;
            }
        }

        if self.subscript_window.pending_add_child_light {
            self.subscript_window.pending_add_child_light = false;
            if let Some(root_eid) = self.subscript_window.active_root_entity {
                let root_name = self
                    .scene
                    .entities
                    .get(root_eid)
                    .map(|m| m.name.clone())
                    .unwrap_or_else(|| "Root".into());
                let child_count = self.scene.children_of(root_eid).len() + 1;
                let light = LightData {
                    kind: LightKind::Point,
                    position: Vec3::new(0.0, 2.5, 0.0),
                    color: Vec3::new(1.0, 0.85, 0.5),
                    intensity: 7.5,
                    range: 22.0,
                    casts_shadows: false,
                    ..Default::default()
                };
                let eid = self
                    .scene
                    .spawn_light(format!("{root_name}_ChildLight_{child_count}"), light);
                self.scene.set_parent(eid, Some(root_eid));
                self.scene
                    .transforms
                    .set_local(eid, Transform::from_position(Vec3::new(0.0, 2.5, 0.0)));
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::Light);
                self.subscript_window.selected_child = Some(eid);
                self.scene.transforms.propagate();
                self.project.dirty = true;
                self.has_uncommitted_edit = true;
            }
        }

        if let Some(child_eid) = self.subscript_window.pending_delete_child.take() {
            self.despawn_entity_full(child_eid);
            self.subscript_window.selected_child = self.subscript_window.active_root_entity;
            self.project.dirty = true;
            self.has_uncommitted_edit = true;
        }

        if self.subscript_window.pending_close {
            self.subscript_window.pending_close = false;
            self.subscript_window.is_open = false;
            if let Some(root_eid) = self.subscript_window.active_root_entity.take() {
                if let Some(ss) = self.entity_sub_scripts.get_mut(&root_eid) {
                    ss.graph = self.subscript_window.node_canvas.script_graph.clone();
                    if let Ok(prog) = compile_visual_script(&ss.graph) {
                        self.entity_compiled_sub_scripts.insert(root_eid, prog);
                    }
                }
            }
        }

        match std::mem::replace(&mut self.pending_asset_action, AssetsPanelAction::None) {
            AssetsPanelAction::None => {}
            AssetsPanelAction::SpawnAsset(rel_path) => {
                self.spawn_asset_into_scene(rhi, &rel_path);
                self.project.dirty = true;
                self.has_uncommitted_edit = true;
            }
            AssetsPanelAction::AddScriptNode(rel_path, kind) => {
                let offset = self.node_canvas.script_graph.nodes.len() as f32 * 26.0;
                let pos = [240.0 + (offset % 300.0), 80.0 + (offset % 160.0)];
                let (sk, path_pin_idx) = match kind {
                    AssetKind::TerrainJson => (voodoo_graph::ScriptNodeKind::AddJsonTerrain, 1usize),
                    AssetKind::Texture => (voodoo_graph::ScriptNodeKind::SetTexture, 2usize),
                    AssetKind::AnimBvh => (voodoo_graph::ScriptNodeKind::LoadBvhAnim, 2usize),
                    AssetKind::ModelPly => (voodoo_graph::ScriptNodeKind::AddPlySplat, 1usize),
                    _ => (voodoo_graph::ScriptNodeKind::AddGlb, 1usize),
                };
                let nid = voodoo_graph::add_script_node(&mut self.node_canvas.script_graph, sk, pos);
                if let Some(n) = self.node_canvas.script_graph.node_mut(nid) {
                    if let Some(pin) = n.inputs.get_mut(path_pin_idx) {
                        pin.default_value = voodoo_graph::PinDefault::String(rel_path);
                    }
                }
                self.node_canvas.active_tab = GraphEditorTab::VisualScript;
                self.node_canvas.recompile_script();
                self.node_canvas.modified = true;
                self.show_panels = true;
                self.show_node_canvas = true;
                self.project.dirty = true;
                self.has_uncommitted_edit = true;
            }
        }

        if self.has_uncommitted_edit && !self.gizmo.is_dragging() && !self.egui_ctx.is_using_pointer()
        {
            self.commit_undo_step();
        }

        if self.pending_undo {
            self.pending_undo = false;
            self.perform_undo(rhi);
        }
        if self.pending_redo {
            self.pending_redo = false;
            self.perform_redo(rhi);
        }
        if self.pending_new_project {
            self.pending_new_project = false;
            self.reset_to_new_project(rhi);
        }
        if self.pending_save_project {
            self.pending_save_project = false;
            self.save_current_project();
        }
        if self.pending_build_package {
            self.pending_build_package = false;
            self.build_package_bundle();
        }
        if let Some(target) = self.pending_package_build.take() {
            self.start_platform_package_build(target);
        }
        if let Some(path) = self.pending_load_path.take() {
            self.load_project_from_path(rhi, &path);
        }

        if self.hierarchy.pending_terrain_export {
            self.hierarchy.pending_terrain_export = false;
            let mut doc = build_blocking_volumes_document(
                self.hierarchy.terrain_preset,
                self.hierarchy.terrain_height_scale,
            );
            for (idx, inst) in self.scene.instances.iter().enumerate() {
                let Some(meta) = self.scene.entities.get(inst.entity) else {
                    continue;
                };
                if meta.name.contains("Terrain") || meta.name.contains("Ground") || meta.name == "Floor" {
                    continue;
                }
                let tr = self.scene.transforms.local(inst.entity).unwrap_or_default();
                let (rx, ry, rz) = tr.rotation.to_euler(EulerRot::XYZ);
                let r = inst.local_bounds.radius.max(0.5);
                doc.volumes.push(VolumeJson {
                    id: format!("vol_voodoo_{idx}"),
                    name: meta.name.clone(),
                    category: "solid".into(),
                    position: tr.translation.to_array(),
                    rotation_deg: [rx.to_degrees(), ry.to_degrees(), rz.to_degrees()],
                    rotation_rad: [rx, ry, rz],
                    scale: tr.scale.to_array(),
                    half_extents: [r, r, r],
                    local_min: [-r, -r, -r],
                    local_max: [r, r, r],
                    ambient_color: RgbColorJson::default(),
                    is_blend: false,
                    blend_alpha: 0.5,
                    physics: VolumePhysicsJson::default(),
                });
            }
            doc.count = doc.volumes.len();
            match export_blocking_volumes_json(&doc) {
                Ok(json) => {
                    self.hierarchy.terrain_json = json;
                    self.hierarchy.terrain_status =
                        format!("Exported {} vols, {} terrains", doc.count, doc.terrain_count);
                }
                Err(e) => self.hierarchy.terrain_status = format!("Error: {e}"),
            }
        }

        if let Some(doc) = self.hierarchy.pending_terrain_spawn.take() {
            spawn_blocking_volumes_document(
                rhi,
                &mut self.renderer,
                &mut self.scene,
                &mut self.physics,
                &mut self.mesh_hull_points,
                &doc,
            );
        }

        // 4. Render 3D scene + egui overlay on single GPU command encoder
        let Ok(surface_view) = rhi.acquire_surface_view() else {
            return egui::PlatformOutput::default();
        };
        let mut encoder = rhi.create_command_encoder("VoodooFrame");
        self.renderer
            .render_frame(rhi, &self.scene, surface_view, encoder.as_mut());

        self.egui_renderer
            .update_textures(rhi, &full_output.textures_delta);
        let primitives = self
            .egui_ctx
            .tessellate(full_output.shapes, full_output.pixels_per_point);
        self.egui_renderer.render(
            rhi,
            encoder.as_mut(),
            surface_view,
            &primitives,
            [w, h],
            full_output.pixels_per_point,
        );

        rhi.submit_and_present(encoder, surface_view);
        full_output.platform_output
    }


    fn spawn_editor_geometry(&mut self,rhi:&mut dyn RhiDevice,name:&str) {
        let bucket=create_named_geometry(name);
        let mesh=self.renderer.geometry.push_geometry(&bucket);
        self.mesh_hull_points.insert(mesh,bucket.vertices.iter().map(|v|v.position).collect());
        self.mesh_buckets.insert(mesh,bucket.clone());
        let material=self.renderer.push_material(rhi,&PbrMaterialAsset{
            name:format!("{name}_Material"),base_color:[0.72,0.80,0.94,1.0],
            metallic:0.18,roughness:0.38,emissive:[0.0;3],ior:1.5,transmission:0.0,
        });
        let index=self.scene.entities.len();
        let transform=Transform::from_position(Vec3::new(0.0,2.5,0.0));
        let entity=self.scene.spawn_entity(format!("{name}_{index}"),transform,None);
        self.scene.attach_mesh(entity,mesh,material,bucket.bounds);
        self.hierarchy.selected_entity=Some(entity);
    }

    fn spawn_editor_primitive(&mut self, rhi: &mut dyn RhiDevice, kind: PendingSpawnKind) {
        match kind {
            PendingSpawnKind::PlanarWater => {
                let eid = self.scene.spawn_water_plane(WaterPlaneData::default());
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::PlanarWater);
                self.hierarchy.selected_entity = Some(eid);
            }
            PendingSpawnKind::Cube => {
                let b = create_box(Vec3::splat(0.75));
                let mesh = self.renderer.geometry.push_geometry(&b);
                self.mesh_hull_points
                    .insert(mesh, b.vertices.iter().map(|v| v.position).collect());
                self.mesh_buckets.insert(mesh, b.clone());
                let mat = self.renderer.push_material(
                    rhi,
                    &PbrMaterialAsset {
                        name: "CubeMat".into(),
                        base_color: [0.82, 0.85, 0.90, 1.0],
                        metallic: 0.25,
                        roughness: 0.35,
                        emissive: [0.0; 3],
                        ior: 1.5,
                        transmission: 0.0,
                    },
                );
                let idx = self.scene.entities.len();
                let tr = Transform::from_position(Vec3::new(0.0, 2.5, 0.0));
                let eid = self.scene.spawn_entity(format!("Cube_{idx}"), tr, None);
                self.scene.attach_mesh(eid, mesh, mat, b.bounds);
                self.entity_primitives.insert(eid, SavedPrimitiveKind::Box);
                self.hierarchy.selected_entity = Some(eid);
            }
            PendingSpawnKind::Sphere => {
                let b = create_pbr_sphere(1.0, 24, 36);
                let mesh = self.renderer.geometry.push_geometry(&b);
                self.mesh_hull_points
                    .insert(mesh, b.vertices.iter().map(|v| v.position).collect());
                self.mesh_buckets.insert(mesh, b.clone());
                let mat = self.renderer.push_material(
                    rhi,
                    &PbrMaterialAsset {
                        name: "SphereMat".into(),
                        base_color: [0.75, 0.85, 0.96, 1.0],
                        metallic: 0.65,
                        roughness: 0.22,
                        emissive: [0.0; 3],
                        ior: 1.5,
                        transmission: 0.0,
                    },
                );
                let idx = self.scene.entities.len();
                let tr = Transform::from_position(Vec3::new(0.0, 2.5, 0.0));
                let eid = self.scene.spawn_entity(format!("Sphere_{idx}"), tr, None);
                self.scene.attach_mesh(eid, mesh, mat, b.bounds);
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::Sphere);
                self.hierarchy.selected_entity = Some(eid);
            }
        }
    }

    fn reset_to_new_project(&mut self, rhi: &mut dyn RhiDevice) {
        self.scene = Scene::new();
        self.physics.clear();
        self.imported_animations.clear();
        self.hierarchy_hidden_entities.clear();
        self.entity_primitives.clear();
        self.entity_physics_desc.clear();
        self.entity_sub_scripts.clear();
        self.entity_compiled_sub_scripts.clear();
        self.entity_sub_script_vms.clear();
        self.sub_scripts_dispatched_loaded.clear();
        self.node_canvas.set_shader_graph(voodoo_graph::demo_shader_graph());
        self.node_canvas.set_script_graph(voodoo_graph::NodeGraph::new());
        self.node_canvas.modified = false;
        self.on_start_dispatched = false;

        let floor_b = create_plane(28.0, 16);
        let floor_mesh = self.renderer.geometry.push_geometry(&floor_b);
        self.mesh_hull_points.insert(
            floor_mesh,
            floor_b.vertices.iter().map(|v| v.position).collect(),
        );
        self.mesh_buckets.insert(floor_mesh, floor_b.clone());
        let stone_mat = self.renderer.push_material(
            rhi,
            &PbrMaterialAsset {
                name: "DarkBasalt".into(),
                base_color: [0.16, 0.18, 0.22, 1.0],
                metallic: 0.08,
                roughness: 0.42,
                emissive: [0.0; 3],
                ior: 1.5,
                transmission: 0.0,
            },
        );
        let ground_tr = Transform::from_position(Vec3::new(0.0, -0.2, 0.0));
        let ground = self.scene.spawn_entity("GroundStage", ground_tr, None);
        self.scene
            .attach_mesh(ground, floor_mesh, stone_mat, floor_b.bounds);
        self.entity_primitives
            .insert(ground, SavedPrimitiveKind::Plane);

        self.scene.lights.clear();
        let sun_eid = self.scene.spawn_light("SunLight", LightData::default());
        self.entity_primitives
            .insert(sun_eid, SavedPrimitiveKind::Light);

        self.hierarchy.selected_entity = Some(ground);
        self.project.name = "Untitled".into();
        self.project.file_path = None;
        self.project.dirty = false;
        self.project.status_message = "New unsaved project".into();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_baseline = Some(self.capture_snapshot());
        self.has_uncommitted_edit = false;
    }

    fn spawn_asset_into_scene(&mut self, rhi: &mut dyn RhiDevice, rel_path: &str) {
        let lower = rel_path.to_ascii_lowercase();
        if lower.ends_with(".json") {
            let Some(json_str) = self.assets.read_text(rel_path) else {
                self.project.status_message = format!("Failed reading assets/{rel_path}");
                return;
            };
            let Ok(doc) = import_blocking_volumes_json(&json_str) else {
                self.project.status_message = format!("Invalid terrain JSON: {rel_path}");
                return;
            };
            let slot = spawn_blocking_volumes_document(
                rhi,
                &mut self.renderer,
                &mut self.scene,
                &mut self.physics,
                &mut self.mesh_hull_points,
                &doc,
            );
            if slot < self.scene.transforms.len() {
                self.hierarchy.selected_entity = Some(self.scene.transforms.entity_at_slot(slot));
            }
            self.project.status_message = format!("Spawned {rel_path}");
            return;
        }

        let cache_key = rel_path.trim().to_ascii_lowercase();
        if !self.imported_asset_cache.contains_key(&cache_key) {
            let Some(bytes) = self.assets.read_bytes(rel_path) else {
                self.project.status_message = format!("Failed reading assets/{rel_path}");
                return;
            };
            let Ok(imported) = decode_model_bytes(rel_path, &bytes) else {
                self.project.status_message = format!("Failed decoding assets/{rel_path}");
                return;
            };
            let mat_ids: Vec<_> = imported
                .materials
                .iter()
                .map(|m| self.renderer.push_material(rhi, m))
                .collect();
            let mesh_ids: Vec<_> = imported
                .meshes
                .iter()
                .map(|m| {
                    let id = self.renderer.geometry.push_geometry(&m.geometry);
                    self.mesh_hull_points.insert(
                        id,
                        m.geometry.vertices.iter().map(|v| v.position).collect(),
                    );
                    self.mesh_buckets.insert(id, m.geometry.clone());
                    id
                })
                .collect();
            let splat_ids: Vec<_> = imported
                .splats
                .iter()
                .map(|s| self.renderer.splats.push_cloud(&s.splats, s.bounds))
                .collect();
            self.imported_asset_cache.insert(
                cache_key.clone(),
                CachedModelAsset {
                    imported,
                    mesh_ids,
                    splat_ids,
                    mat_ids,
                },
            );
        }
        if let Some(cached) = self.imported_asset_cache.get(&cache_key) {
            let mut node_entities: Vec<Option<EntityId>> =
                vec![None; cached.imported.nodes.len()];
            for (idx, node) in cached.imported.nodes.iter().enumerate() {
                let parent_eid = node
                    .parent
                    .and_then(|p| node_entities.get(p).copied().flatten());
                let eid = self.scene.spawn_entity(&node.name, node.transform, parent_eid);
                node_entities[idx] = Some(eid);
                for &mi in &node.mesh_indices {
                    let mesh_id = cached.mesh_ids[mi];
                    let mat_id = cached.mat_ids
                        [cached.imported.meshes[mi].material_index.min(cached.mat_ids.len() - 1)];
                    let bounds = cached.imported.meshes[mi].geometry.bounds;
                    self.scene.attach_mesh(eid, mesh_id, mat_id, bounds);
                }
                for &si in &node.splat_indices {
                    let splat_id = cached.splat_ids[si];
                    let bounds = cached.imported.splats[si].bounds;
                    self.scene.attach_splat(eid, splat_id, bounds);
                }
            }
            for (idx, node) in cached.imported.nodes.iter().enumerate() {
                if node.parent.is_some() {
                    if let Some(Some(eid)) = node_entities.get(idx) {
                        self.hierarchy_hidden_entities.insert(*eid);
                    }
                }
            }
            let resolved_entities: Vec<EntityId> = node_entities
                .into_iter()
                .map(|e| e.unwrap_or_default())
                .collect();
            for (idx, l) in cached.imported.lights.iter().enumerate() {
                let eid = self.scene.spawn_light(format!("Light_{idx}"), *l);
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::Light);
            }
            for clip in &cached.imported.animations {
                self.imported_animations
                    .push((clip.clone(), resolved_entities.clone()));
            }
        }
        if let Some((last_id, _)) = self
            .scene
            .entities
            .iter()
            .filter(|(id, _)| !self.hierarchy_hidden_entities.contains(id))
            .last()
        {
            self.hierarchy.selected_entity = Some(last_id);
        }
        self.project.status_message = format!("Spawned {rel_path}");
    }

    fn commit_undo_step(&mut self) {
        let current = self.capture_snapshot();
        if let Some(prev) = self.undo_baseline.replace(current) {
            self.undo_stack.push(prev);
            if self.undo_stack.len() > 40 {
                self.undo_stack.remove(0);
            }
            self.redo_stack.clear();
        }
        self.has_uncommitted_edit = false;
    }

    fn perform_undo(&mut self, rhi: &mut dyn RhiDevice) {
        if self.has_uncommitted_edit {
            self.commit_undo_step();
        }
        let Some(prev) = self.undo_stack.pop() else {
            return;
        };
        let current = self.capture_snapshot();
        self.redo_stack.push(current);
        self.restore_snapshot(rhi, &prev, true);
        self.undo_baseline = Some(prev);
        self.has_uncommitted_edit = false;
        self.project.status_message = format!("Undo ({} left)", self.undo_stack.len());
    }

    fn perform_redo(&mut self, rhi: &mut dyn RhiDevice) {
        let Some(next) = self.redo_stack.pop() else {
            return;
        };
        let current = self.capture_snapshot();
        self.undo_stack.push(current);
        self.restore_snapshot(rhi, &next, true);
        self.undo_baseline = Some(next);
        self.has_uncommitted_edit = false;
        self.project.status_message = format!("Redo ({} left)", self.redo_stack.len());
    }

    fn build_package_bundle(&mut self) {
        let doc = self.capture_snapshot();
        let safe_name = ProjectState::sanitize_name(&doc.project_name);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let base = if self.package_output_dir.trim().is_empty() {
                "packages"
            } else {
                self.package_output_dir.trim()
            };
            let pkg_dir = std::path::PathBuf::from(base).join(&safe_name);
            if let Err(e) = std::fs::create_dir_all(&pkg_dir) {
                self.package_status = format!("Failed creating {}: {e}", pkg_dir.display());
                return;
            }
            let proj_file = pkg_dir.join(format!("{safe_name}.voodoo.json"));
            match serde_json::to_string_pretty(&doc) {
                Ok(json) => {
                    if let Err(e) = std::fs::write(&proj_file, json) {
                        self.package_status = format!("Failed writing {}: {e}", proj_file.display());
                        return;
                    }
                }
                Err(e) => {
                    self.package_status = format!("Serialize error: {e}");
                    return;
                }
            }
            let mut copied_assets = 0usize;
            let mut asset_list = Vec::new();
            if self.package_include_assets {
                let assets_root = pkg_dir.join("assets");
                for entry in &self.assets.entries {
                    if let Some(bytes) = self.assets.read_bytes(&entry.rel_path) {
                        let dst = assets_root.join(&entry.rel_path);
                        if let Some(parent) = dst.parent() {
                            let _ = std::fs::create_dir_all(parent);
                        }
                        if std::fs::write(&dst, bytes).is_ok() {
                            copied_assets += 1;
                            asset_list.push(entry.rel_path.clone());
                        }
                    }
                }
            }
            let manifest = serde_json::json!({
                "engine": "voodoo-rust",
                "version": env!("CARGO_PKG_VERSION"),
                "project_name": safe_name,
                "project_file": format!("{safe_name}.voodoo.json"),
                "entity_count": doc.entities.len(),
                "light_count": doc.lights.len(),
                "bundled_assets": asset_list,
            });
            if let Ok(m_json) = serde_json::to_string_pretty(&manifest) {
                let _ = std::fs::write(pkg_dir.join("package.manifest.json"), m_json);
            }
            self.package_status = format!(
                "Packaged '{}' ({} assets) to {}",
                safe_name,
                copied_assets,
                pkg_dir.display()
            );
            self.project.status_message = format!("Packaged to {}", pkg_dir.display());
        }
        #[cfg(target_arch = "wasm32")]
        {
            let _ = safe_name;
            self.package_status = "Desktop build required to write package files to disk.".into();
        }
    }

    pub fn capture_snapshot(&self) -> SavedProjectFile {
        let mut saved_entities = Vec::new();
        let mut linked_lights = Vec::new();
        for (eid, meta) in &self.scene.entities {
            let transform = self.scene.transforms.local(eid).unwrap_or_default();
            let inst_opt = self.scene.instances.iter().find(|i| i.entity == eid);
            let light_data = self.scene.light_of_entity(eid).and_then(|lid| {
                linked_lights.push(lid);
                self.scene.lights.get(lid).copied()
            });
            let primitive = if self.scene.water_entity == Some(eid) {
                SavedPrimitiveKind::PlanarWater
            } else if light_data.is_some() {
                SavedPrimitiveKind::Light
            } else {
                self.entity_primitives
                    .get(&eid)
                    .copied()
                    .unwrap_or(SavedPrimitiveKind::Empty)
            };
            let water = if self.scene.water_entity == Some(eid) {
                self.scene.water
            } else {
                None
            };
            let material_slots: Vec<SavedMeshMaterial> = self.scene.instances.iter()
                .filter(|instance| instance.entity == eid)
                .enumerate()
                .map(|(slot_index, instance)| {
                    let material = self.renderer.material_snapshot(instance.material)
                        .map(|(base_color, metallic, roughness, emissive)| SavedMaterial {
                            textures: self.hierarchy.material_textures.get(&instance.material).cloned().unwrap_or_default(),
                            base_color,
                            metallic,
                            roughness,
                            emissive,
                        });
                    SavedMeshMaterial {
                        slot_index,
                        material,
                        material_asset: self.hierarchy.material_assets.get(&(eid, instance.material)).cloned(),
                    }
                })
                .collect();
            // Keep the original single-material fields populated for older readers and projects.
            let material = material_slots.first().and_then(|slot| slot.material.clone());
            let material_asset = material_slots.first().and_then(|slot| slot.material_asset.clone());
            let physics = self.entity_physics_desc.get(&eid).map(|desc| {
                let (shape_kind, half_extents, radius) = match desc.shape {
                    BodyShape::Sphere { radius } => (1, [radius; 3], radius),
                    BodyShape::Box { half_extents } => (0, half_extents.to_array(), 0.75),
                    _ => (0, [0.75; 3], 0.75),
                };
                let motion = match self.physics.motion_type(eid).unwrap_or(desc.motion) {
                    MotionType::Static => 0,
                    MotionType::Kinematic => 1,
                    MotionType::Dynamic => 2,
                };
                SavedPhysics {
                    shape_kind,
                    half_extents,
                    radius,
                    motion,
                    mass: desc.mass,
                    restitution: desc.restitution,
                }
            });
            let parent_name = self
                .scene
                .parent(eid)
                .and_then(|pid| self.scene.entities.get(pid).map(|m| m.name.clone()));
            let sub_script = self.entity_sub_scripts.get(&eid).cloned();
            saved_entities.push(SavedEntity {
                name: meta.name.clone(),
                active: meta.active,
                transform,
                primitive,
                water,
                light: light_data,
                material,
                material_asset,
                material_slots,
                physics,
                vertex_anim: inst_opt.map(|i| i.vertex_anim),
                sprite: inst_opt.map(|i| i.sprite),
                parent_name,
                sub_script,
            });
        }

        let unlinked_lights: Vec<LightData> = self
            .scene
            .lights
            .iter()
            .filter(|(lid, _)| !linked_lights.contains(lid))
            .map(|(_, l)| *l)
            .collect();

        SavedProjectFile {
            version: 1,
            project_name: self.project.name.clone(),
            camera_mode: match self.controllers.active {
                ControllerKind::Orbit => 0,
                ControllerKind::FirstPerson => 1,
                ControllerKind::Ortho2D => 2,
                ControllerKind::ThirdPerson => 3,
                ControllerKind::FlyMachine => 4,
                ControllerKind::Platformer2D => 5,
                ControllerKind::Cinematic => 6,
            },
            cinematic_path: self.controllers.cinematic.path.clone(),
            camera_yaw: self.controllers.orbit.yaw,
            camera_pitch: self.controllers.orbit.pitch,
            camera_dist: self.controllers.orbit.distance,
            camera_target: self.controllers.orbit.target.to_array(),
            ortho_height: self.controllers.ortho_height,
            render: SavedRenderSettings {
                enable_hiz_occlusion: self.renderer.settings.enable_hiz_occlusion,
                enable_ssr: self.renderer.settings.enable_ssr,
                enable_contact_shadows: self.renderer.settings.enable_contact_shadows,
                enable_planar_water: self.renderer.settings.enable_planar_water,
                enable_postfx: self.renderer.settings.enable_postfx,
                enable_bloom: self.renderer.settings.enable_bloom,
                enable_fxaa: self.renderer.settings.enable_fxaa,
                enable_motion_blur: self.renderer.settings.enable_motion_blur,
                pcss_softness: self.renderer.settings.pcss_softness,
                bloom_strength: self.renderer.settings.bloom_strength,
                motion_blur_strength: self.renderer.settings.motion_blur_strength,
                exposure: self.renderer.settings.exposure,
                cull_meshlet64: self.renderer.settings.cull_mode == CullModeKind::Meshlet64,
            },
            entities: saved_entities,
            lights: unlinked_lights,
            probes: self.scene.probes.values().copied().collect(),
            shader_graph: self.node_canvas.shader_graph.clone(),
            script_graph: self.node_canvas.script_graph.clone(),
            ui_canvas: Some(self.ui_canvas.clone()),
        }
    }

    fn save_current_project(&mut self) {
        let doc = self.capture_snapshot();
        match serde_json::to_string_pretty(&doc) {
            Ok(json) => {
                if let Err(err) = self.project.save_json(&json) {
                    self.project.status_message = err;
                }
            }
            Err(err) => {
                self.project.status_message = format!("Serialize error: {err}");
            }
        }
    }

    fn restore_snapshot(
        &mut self,
        rhi: &mut dyn RhiDevice,
        doc: &SavedProjectFile,
        preserve_project_meta: bool,
    ) {
        self.scene = Scene::new();
        self.hierarchy.material_textures.clear();
        self.hierarchy.material_assets.clear();
        self.hierarchy.pending_material_assignments.clear();
        self.hierarchy.pending_material_edits.clear();
        self.scene.lights.clear();
        self.scene.probes.clear();
        self.physics.clear();
        self.imported_animations.clear();
        self.hierarchy_hidden_entities.clear();
        self.entity_primitives.clear();
        self.entity_physics_desc.clear();
        self.entity_sub_scripts.clear();
        self.entity_compiled_sub_scripts.clear();
        self.entity_sub_script_vms.clear();
        self.sub_scripts_dispatched_loaded.clear();

        for (idx, l) in doc.lights.iter().enumerate() {
            let eid = self.scene.spawn_light(format!("Light_{idx}"), *l);
            self.entity_primitives
                .insert(eid, SavedPrimitiveKind::Light);
        }
        for p in &doc.probes {
            self.scene.probes.insert(*p);
        }
        if self.scene.probes.is_empty() {
            self.scene.probes.insert(ReflectionProbeData::default());
        }

        let mut restored_material_ids: HashMap<String, MaterialId> = HashMap::new();
        let mut name_to_eid = HashMap::new();
        let mut first_entity = None;
        for se in &doc.entities {
            if se.primitive == SavedPrimitiveKind::PlanarWater {
                let mut w = se.water.unwrap_or_default();
                w.height = se.transform.translation.y;
                w.enabled = se.active;
                let eid = self.scene.spawn_water_plane(w);
                if let Some(meta) = self.scene.entities.get_mut(eid) {
                    meta.name = se.name.clone();
                    meta.active = se.active;
                }
                self.scene.transforms.set_local(eid, se.transform);
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::PlanarWater);
                name_to_eid.insert(se.name.clone(), eid);
                if let Some(ss) = &se.sub_script {
                    self.entity_sub_scripts.insert(eid, ss.clone());
                    if let Ok(prog) = compile_visual_script(&ss.graph) {
                        self.entity_compiled_sub_scripts.insert(eid, prog);
                        self.entity_sub_script_vms.insert(eid, ScriptVm::new());
                    }
                }
                if first_entity.is_none() {
                    first_entity = Some(eid);
                }
                continue;
            }
            if se.primitive == SavedPrimitiveKind::Light {
                let l = se.light.unwrap_or_default();
                let eid = self.scene.spawn_light(&se.name, l);
                if let Some(meta) = self.scene.entities.get_mut(eid) {
                    meta.active = se.active;
                }
                self.scene.transforms.set_local(eid, se.transform);
                self.entity_primitives
                    .insert(eid, SavedPrimitiveKind::Light);
                name_to_eid.insert(se.name.clone(), eid);
                if let Some(ss) = &se.sub_script {
                    self.entity_sub_scripts.insert(eid, ss.clone());
                    if let Ok(prog) = compile_visual_script(&ss.graph) {
                        self.entity_compiled_sub_scripts.insert(eid, prog);
                        self.entity_sub_script_vms.insert(eid, ScriptVm::new());
                    }
                }
                if first_entity.is_none() {
                    first_entity = Some(eid);
                }
                continue;
            }

            let eid = self.scene.spawn_entity(&se.name, se.transform, None);
            if let Some(meta) = self.scene.entities.get_mut(eid) {
                meta.active = se.active;
            }
            if first_entity.is_none() {
                first_entity = Some(eid);
            }
            self.entity_primitives.insert(eid, se.primitive);
            name_to_eid.insert(se.name.clone(), eid);
            if let Some(ss) = &se.sub_script {
                self.entity_sub_scripts.insert(eid, ss.clone());
                if let Ok(prog) = compile_visual_script(&ss.graph) {
                    self.entity_compiled_sub_scripts.insert(eid, prog);
                    self.entity_sub_script_vms.insert(eid, ScriptVm::new());
                }
            }

            let geom = match se.primitive {
                SavedPrimitiveKind::Sphere => Some(create_pbr_sphere(1.25, 32, 48)),
                SavedPrimitiveKind::Box => Some(create_box(Vec3::splat(0.75))),
                SavedPrimitiveKind::Plane => Some(create_plane(28.0, 16)),
                SavedPrimitiveKind::Empty
                | SavedPrimitiveKind::PlanarWater
                | SavedPrimitiveKind::Light => None,
            };
            if let Some(b) = geom {
                let mesh = self.renderer.geometry.push_geometry(&b);
                self.mesh_hull_points
                    .insert(mesh, b.vertices.iter().map(|v| v.position).collect());
                self.mesh_buckets.insert(mesh, b.clone());
                // The reconstructed primitive currently has one mesh slot. Prefer its
                // indexed record, while retaining the legacy single-material fallback.
                let primary_slot = se.material_slots.iter().find(|slot| slot.slot_index == 0);
                let asset_path = primary_slot.and_then(|slot| slot.material_asset.as_deref())
                    .or(se.material_asset.as_deref());
                let asset_material = asset_path.and_then(|path| {
                    self.assets.load_material_document(path).ok().flatten()
                        .map(|document| (path.to_string(), document))
                });
                let saved_material = primary_slot.and_then(|slot| slot.material.clone())
                    .or_else(|| se.material.clone());
                let m = saved_material.unwrap_or(SavedMaterial {
                    textures: Default::default(),
                    base_color: [0.8, 0.84, 0.9, 1.0],
                    metallic: 0.3,
                    roughness: 0.35,
                    emissive: [0.0; 3],
                });
                let material_textures = asset_material.as_ref()
                    .map(|(_, document)| document.textures.clone())
                    .unwrap_or_else(|| m.textures.clone());
                let mat = if let Some((asset_path, document)) = asset_material.as_ref() {
                    if let Some(existing) = restored_material_ids.get(asset_path) {
                        *existing
                    } else {
                        let material_id = self.renderer.push_material(
                            rhi,
                            &PbrMaterialAsset {
                                name: document.name.clone(),
                                base_color: document.base_color_factor,
                                metallic: document.metallic_factor,
                                roughness: document.roughness_factor,
                                emissive: document.emissive_factor,
                                ior: 1.5,
                                transmission: 0.0,
                            },
                        );
                        restored_material_ids.insert(asset_path.clone(), material_id);
                        material_id
                    }
                } else {
                    self.renderer.push_material(
                        rhi,
                        &PbrMaterialAsset {
                            name: format!("{}_Mat", se.name),
                            base_color: m.base_color,
                            metallic: m.metallic,
                            roughness: m.roughness,
                            emissive: m.emissive,
                            ior: 1.5,
                            transmission: 0.0,
                        },
                    )
                };
                self.scene.attach_mesh(eid, mesh, mat, b.bounds);
                self.hierarchy.material_textures.entry(mat).or_insert(material_textures);
                if let Some((asset_path, _)) = asset_material {
                    self.hierarchy.material_assets.insert((eid, mat), asset_path);
                }
                if let Some(inst) = self.scene.instances.iter_mut().find(|i| i.entity == eid) {
                    if let Some(va) = se.vertex_anim {
                        inst.vertex_anim = va;
                    }
                    if let Some(sp) = se.sprite {
                        inst.sprite = sp;
                    }
                }
            }

            if let Some(sp) = se.physics {
                let shape = if sp.shape_kind == 1 {
                    BodyShape::Sphere { radius: sp.radius }
                } else {
                    BodyShape::Box {
                        half_extents: Vec3::from_array(sp.half_extents),
                    }
                };
                let motion = match sp.motion {
                    0 => MotionType::Static,
                    1 => MotionType::Kinematic,
                    _ => MotionType::Dynamic,
                };
                let desc = BodyDesc {
                    shape,
                    motion,
                    mass: sp.mass,
                    restitution: sp.restitution,
                };
                self.physics.add_body(eid, se.transform, desc.clone());
                self.entity_physics_desc.insert(eid, desc);
            }
        }

        // Link parent-child entity hierarchy from parent_name
        for se in &doc.entities {
            if let Some(ref pname) = se.parent_name {
                if let (Some(&child_eid), Some(&parent_eid)) =
                    (name_to_eid.get(&se.name), name_to_eid.get(pname))
                {
                    self.scene.set_parent(child_eid, Some(parent_eid));
                }
            }
        }
        self.scene.transforms.propagate();
        crate::ui::hierarchy::sync_material_texture_atlas(
            &mut self.renderer,
            rhi,
            &self.hierarchy.material_textures,
            &self.assets,
        );

        self.controllers.active = match doc.camera_mode {
            1 => ControllerKind::FirstPerson,
            2 => ControllerKind::Ortho2D,
            3 => ControllerKind::ThirdPerson,
            4 => ControllerKind::FlyMachine,
            5 => ControllerKind::Platformer2D,
            6 => ControllerKind::Cinematic,
            _ => ControllerKind::Orbit,
        };
        self.controllers.cinematic.path = doc.cinematic_path.clone();
        self.controllers.cinematic.stop();
        self.controllers.orbit.yaw = doc.camera_yaw;
        self.controllers.orbit.pitch = doc.camera_pitch;
        self.controllers.orbit.distance = doc.camera_dist;
        self.controllers.orbit.target = Vec3::from_array(doc.camera_target);
        self.controllers.ortho_height = doc.ortho_height;

        self.renderer.settings.enable_hiz_occlusion = doc.render.enable_hiz_occlusion;
        self.renderer.settings.enable_ssr = doc.render.enable_ssr;
        self.renderer.settings.enable_contact_shadows = doc.render.enable_contact_shadows;
        self.renderer.settings.enable_planar_water = doc.render.enable_planar_water;
        self.renderer.settings.enable_postfx = doc.render.enable_postfx;
        self.renderer.settings.enable_bloom = doc.render.enable_bloom;
        self.renderer.settings.enable_fxaa = doc.render.enable_fxaa;
        self.renderer.settings.enable_motion_blur = doc.render.enable_motion_blur;
        self.renderer.settings.pcss_softness = doc.render.pcss_softness;
        self.renderer.settings.bloom_strength = doc.render.bloom_strength;
        self.renderer.settings.motion_blur_strength = doc.render.motion_blur_strength;
        self.renderer.settings.exposure = doc.render.exposure;
        self.renderer.settings.cull_mode = if doc.render.cull_meshlet64 {
            CullModeKind::Meshlet64
        } else {
            CullModeKind::LodBuckets
        };

        self.node_canvas.set_shader_graph(doc.shader_graph.clone());
        self.node_canvas.set_script_graph(doc.script_graph.clone());
        self.node_canvas.modified = false;
        self.ui_canvas = doc.ui_canvas.clone().unwrap_or_default();
        self.pending_ui_events.clear();
        self.on_start_dispatched = false;
        self.hierarchy.selected_entity = first_entity;
        self.hierarchy.selected_ui_element = None;

        if preserve_project_meta {
            self.project.name = doc.project_name.clone();
            self.project.dirty = true;
        }
    }

    fn load_project_from_path(&mut self, rhi: &mut dyn RhiDevice, path: &str) {
        let json = match self.project.load_json_from_path(path) {
            Ok(s) => s,
            Err(e) => {
                self.project.status_message = e;
                return;
            }
        };
        let doc: SavedProjectFile = match serde_json::from_str(&json) {
            Ok(d) => d,
            Err(e) => {
                self.project.status_message = format!("Parse error: {e}");
                return;
            }
        };

        self.restore_snapshot(rhi, &doc, false);
        self.project.name = doc.project_name.clone();
        self.project.file_path = Some(path.to_string());
        self.project.dirty = false;
        self.project.status_message = format!("Loaded {path}");
        self.project.rescan_projects();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.undo_baseline = Some(doc);
        self.has_uncommitted_edit = false;
    }
}
