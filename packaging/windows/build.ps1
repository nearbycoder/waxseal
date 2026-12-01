# Builds Waxseal for Windows x64 into dist\: an installer (NSIS) and a portable zip.
#
#   pwsh packaging/windows/build.ps1 [-SkipBuild] [-Gpu]
#
# -Gpu also builds the Vulkan engines (waxseal-stt-gpu.exe, waxseal-llm-gpu.exe; needs the
# Vulkan SDK). The app tries them first and falls back to the CPU engines.
# Signing: set WINDOWS_SIGN_COMMAND to a command that signs the file named by its last argument
# (signtool with a certificate, or Azure Trusted Signing); without it the files stay unsigned.
param([switch]$SkipBuild, [switch]$Gpu)
$ErrorActionPreference = 'Stop'
Set-Location (Join-Path $PSScriptRoot '..\..')

$version = (Select-String -Path Cargo.toml -Pattern '^version = "(.+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$dist = 'dist'
$stage = 'target\package-windows\Waxseal'
New-Item -ItemType Directory -Force $dist | Out-Null
if (Test-Path 'target\package-windows') { Remove-Item -Recurse -Force 'target\package-windows' }
New-Item -ItemType Directory -Force $stage | Out-Null

function Invoke-Checked([string]$exe, [string[]]$arguments) {
  & $exe @arguments
  if ($LASTEXITCODE -ne 0) { throw "$exe $($arguments -join ' ') failed with exit code $LASTEXITCODE" }
}

# Portable CPU code for the engines (see packaging/engine-cpu.sh): an AVX2 baseline instead of
# the build machine's own instruction set. The engines' build scripts don't rebuild when these
# change, so a stamp file per target directory triggers a clean when they differ.
# Also name MSVC's optimization flags: the Rust-to-CMake glue sets the Release flag variables
# itself and drops CMake's /O2, which left whisper.cpp unoptimized (15 times slower than on
# Linux on the same CPU). Both engine crates pass CMAKE_* variables through to CMake.
function Set-EngineCpu([string]$dir) {
  $env:GGML_NATIVE = 'OFF'; $env:GGML_AVX = 'ON'; $env:GGML_AVX2 = 'ON'; $env:GGML_FMA = 'ON'; $env:GGML_F16C = 'ON'; $env:GGML_BMI2 = 'ON'
  $env:CMAKE_C_FLAGS_RELEASE = '/O2 /Ob2 /DNDEBUG'; $env:CMAKE_CXX_FLAGS_RELEASE = '/O2 /Ob2 /DNDEBUG'
  $flags = 'native=OFF avx=ON avx2=ON fma=ON f16c=ON bmi2=ON release=/O2/Ob2/DNDEBUG'
  $stamp = Join-Path $dir 'engine-cpu-host.txt'
  if (-not (Test-Path $stamp) -or (Get-Content $stamp -Raw).Trim() -ne $flags) {
    $env:CARGO_TARGET_DIR = $dir
    & cargo clean --release -p whisper-rs-sys -p llama-cpp-sys-2 2>$null
    Remove-Item Env:\CARGO_TARGET_DIR
    New-Item -ItemType Directory -Force $dir | Out-Null
    Set-Content $stamp $flags
  }
}

# The GPU (Vulkan) build's shader generator nests deep enough to pass MSBuild's 260-character
# path limit under a long checkout path; WAXSEAL_GPU_TARGET_DIR picks a short directory.
$gpuDir = if ($env:WAXSEAL_GPU_TARGET_DIR) { $env:WAXSEAL_GPU_TARGET_DIR } else { 'target\gpu' }

if (-not $SkipBuild) {
  Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'waxseal')
  Set-EngineCpu 'target'
  Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'waxseal-stt', '-p', 'waxseal-llm')
  if ($Gpu) {
    Set-EngineCpu $gpuDir
    $env:CARGO_TARGET_DIR = $gpuDir
    Invoke-Checked cargo @('build', '--release', '--locked', '-p', 'waxseal-stt', '-p', 'waxseal-llm', '--features', 'waxseal-stt/vulkan,waxseal-llm/vulkan')
    Remove-Item Env:\CARGO_TARGET_DIR
  }
}

foreach ($b in 'waxseal', 'waxseal-stt', 'waxseal-llm') { Copy-Item "target\release\$b.exe" $stage }
if ((Test-Path "$gpuDir\release\waxseal-stt.exe") -and (Test-Path "$gpuDir\release\waxseal-llm.exe")) {
  Copy-Item "$gpuDir\release\waxseal-stt.exe" "$stage\waxseal-stt-gpu.exe"
  Copy-Item "$gpuDir\release\waxseal-llm.exe" "$stage\waxseal-llm-gpu.exe"
}
Copy-Item 'packaging\icons\waxseal.ico' $stage
# The engines' C++ code needs the Visual C++ runtime (and OpenMP); ship it beside the app
# (app-local deployment of the redistributable files) so a fresh Windows needs nothing else.
$vc = Get-ChildItem "${env:ProgramFiles}\Microsoft Visual Studio\2022\*\VC\Redist\MSVC\*\x64" -Directory -ErrorAction SilentlyContinue | Sort-Object FullName | Select-Object -Last 1
foreach ($dll in 'msvcp140.dll', 'msvcp140_1.dll', 'vcruntime140.dll', 'vcruntime140_1.dll', 'vcomp140.dll') {
  $src = $null
  if ($vc) { $src = Get-ChildItem $vc.FullName -Recurse -Filter $dll -ErrorAction SilentlyContinue | Where-Object { $_.FullName -notmatch 'debug' } | Select-Object -First 1 }
  if (-not $src -and (Test-Path "$env:SystemRoot\System32\$dll")) { $src = Get-Item "$env:SystemRoot\System32\$dll" }
  if ($src) { Copy-Item $src.FullName $stage } else { Write-Warning "$dll not found; not bundled" }
}
foreach ($f in 'THIRD_PARTY_NOTICES.md', 'LICENSE') { if (Test-Path $f) { Copy-Item $f $stage } }
# The installer's license page wants plain text.
if (Test-Path 'EULA.md') { Copy-Item 'EULA.md' "$stage\EULA.txt" } else { Set-Content "$stage\EULA.txt" 'See https://nearbycoder.github.io/waxseal-site/terms/' }

if ($env:WINDOWS_SIGN_COMMAND) {
  Get-ChildItem "$stage\*.exe" | ForEach-Object { Invoke-Expression "$($env:WINDOWS_SIGN_COMMAND) `"$($_.FullName)`""; if ($LASTEXITCODE -ne 0) { throw "signing $($_.Name) failed" } }
}

# Portable: unzip and run. It registers waxseal:// links on first run if nothing else has.
$zip = "$dist\Waxseal-$version-windows-x64-portable.zip"
if (Test-Path $zip) { Remove-Item $zip }
Compress-Archive -Path "$stage\*" -DestinationPath $zip

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = "${env:ProgramFiles(x86)}\NSIS\makensis.exe" }
$setup = (Resolve-Path $dist).Path + "\Waxseal-$version-windows-x64-setup.exe"
Invoke-Checked $makensis @("/DVERSION=$version", "/DSTAGE=$((Resolve-Path $stage).Path)", "/DOUTFILE=$setup", 'packaging\windows\installer.nsi')
if ($env:WINDOWS_SIGN_COMMAND) { Invoke-Expression "$($env:WINDOWS_SIGN_COMMAND) `"$setup`""; if ($LASTEXITCODE -ne 0) { throw 'signing the installer failed' } }

Write-Host "built $setup"
Write-Host "built $zip"
