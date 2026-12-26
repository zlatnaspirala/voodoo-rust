param(
    [string]$EmsdkPath = $env:EMSDK,
    [string]$JoltPath = $env:JOLT_PHYSICS_DIR
)

$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
. (Join-Path $PSScriptRoot "emscripten-env.ps1")

# The Editor persists Package Configuration beside the workspace. Standalone
# script builds use those same saved paths when explicit arguments are absent.
$packageConfigPath = Join-Path (Get-Location) "voodoo.package.config.json"
$packageConfig = $null
if (Test-Path $packageConfigPath -PathType Leaf) {
    try {
        $packageConfig = Get-Content $packageConfigPath -Raw | ConvertFrom-Json
    } catch {
        throw "Could not read package configuration $packageConfigPath : $_"
    }
}
if ([string]::IsNullOrWhiteSpace($EmsdkPath) -and $packageConfig) {
    $EmsdkPath = [string]$packageConfig.emsdk_path
}
if ([string]::IsNullOrWhiteSpace($JoltPath) -and $packageConfig) {
    $JoltPath = [string]$packageConfig.jolt_physics_path
}

$emscripten = Initialize-VoodooEmscriptenEnvironment -EmsdkPath $EmsdkPath
$cargoFeatures = @("--features", "web-runtime")
$workerEnabled = $env:VOODOO_WEB_PHYSICS_WORKER -eq "1"
$joltEnabled = $env:VOODOO_WEB_JOLT -eq "1"

if ($workerEnabled -and -not $joltEnabled) {
    throw "VOODOO_WEB_PHYSICS_WORKER=1 requires VOODOO_WEB_JOLT=1."
}

if ($joltEnabled) {
    if ([string]::IsNullOrWhiteSpace($JoltPath)) {
        throw "Web Jolt is enabled, but no Jolt path is configured. Enter a valid Jolt root in Editor > Package Configuration or pass -JoltPath."
    }
    $joltRoot = (Resolve-Path $JoltPath -ErrorAction Stop).Path
    if (-not (Test-Path (Join-Path $joltRoot "Build/CMakeLists.txt") -PathType Leaf) -or
        -not (Test-Path (Join-Path $joltRoot "Jolt/Jolt.h") -PathType Leaf)) {
        throw "Invalid Jolt root: $joltRoot (expected Build/CMakeLists.txt and Jolt/Jolt.h)."
    }

    $env:JOLT_PHYSICS_DIR = $joltRoot
    $joltBuildDir = Join-Path $joltRoot "Build/WASM_Distribution"
    $joltArchive = Get-ChildItem -Path $joltBuildDir -Filter "libJolt.a" -File -Recurse -ErrorAction SilentlyContinue |
        Sort-Object FullName | Select-Object -First 1
    if (-not $joltArchive) {
        Write-Host "[WebPhysics] Jolt WebAssembly archive is missing; building it from the configured Jolt source..."
        & (Join-Path $PSScriptRoot "build-jolt-wasm.ps1") -EmsdkPath $emscripten.SdkRoot -JoltPath $joltRoot
        if ($LASTEXITCODE -ne 0) {
            throw "Jolt WebAssembly build failed with exit code $LASTEXITCODE"
        }
        $joltArchive = Get-ChildItem -Path $joltBuildDir -Filter "libJolt.a" -File -Recurse -ErrorAction SilentlyContinue |
            Sort-Object FullName | Select-Object -First 1
    }
    if (-not $joltArchive) {
        throw "Jolt build completed but libJolt.a was not found under $joltBuildDir."
    }

    $env:JOLT_WASM_LIBRARY_DIR = $joltArchive.DirectoryName
    if ($workerEnabled) {
        $cargoFeatures = @("--features", "web-runtime,web-physics-worker")
        Write-Host "[WebPhysics] Building with worker-owned Jolt physics."
    } else {
        $cargoFeatures = @("--features", "web-runtime,voodoo-physics/jolt-cpp")
        Write-Host "[WebPhysics] Building with main-thread Jolt WebAssembly backend."
    }
    Write-Host "[WebPhysics] Jolt source: $joltRoot"
    Write-Host "[WebPhysics] Jolt archive: $($joltArchive.FullName)"
} else {
    Write-Host "[WebPhysics] Building with deterministic fallback. Set VOODOO_WEB_JOLT=1 to enable Jolt."
}
cargo build -p voodoo-runtime --bin voodoo-runtime-web --profile wasm-release --target wasm32-unknown-emscripten --target-dir target/web-runtime --config .cargo/config-web-runtime.toml @cargoFeatures
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

$stage = "packages/web"
New-Item -ItemType Directory -Force -Path $stage | Out-Null
Get-ChildItem "target/web-runtime/wasm32-unknown-emscripten/wasm-release" -File | Where-Object { $_.Name -in @("voodoo-runtime-web.js", "voodoo_runtime_web.wasm", "voodoo_runtime_web.data") } | Copy-Item -Destination $stage -Force
Copy-Item "web/video-bridge.js" -Destination $stage -Force
$shell = Get-Content "web/shell-runtime.html" -Raw
$shell = $shell.Replace("{{{ SCRIPT }}}", '<script src="./voodoo-runtime-web.js"></script>')
Set-Content -Path (Join-Path $stage "shell.html") -Value $shell -NoNewline
Copy-Item "web/.htaccess" (Join-Path $stage ".htaccess") -Force
$workerStage = Join-Path $stage "physics-worker"
New-Item -ItemType Directory -Force -Path $workerStage | Out-Null
Copy-Item "web/physics-worker/protocol.mjs" $workerStage -Force
Copy-Item "web/physics-worker/host.mjs" $workerStage -Force
Copy-Item "web/physics-worker/bridge.mjs" $workerStage -Force
if ($workerEnabled) {
    if ($env:VOODOO_WEB_JOLT -ne "1") {
        throw "VOODOO_WEB_PHYSICS_WORKER=1 requires VOODOO_WEB_JOLT=1."
    }
    & web/build-physics-worker.ps1
    if ($LASTEXITCODE -ne 0) { throw "Dedicated Jolt physics worker build failed." }
    Copy-Item "web/physics-worker/worker.mjs" $workerStage -Force
    Copy-Item "web/physics-worker/smoke-test.html" $workerStage -Force
    Copy-Item "web/physics-worker/jolt-physics-worker.mjs" $workerStage -Force
    Copy-Item "web/physics-worker/jolt-physics-worker.wasm" $workerStage -Force
}
