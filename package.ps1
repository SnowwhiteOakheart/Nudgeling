# Builds the program for users into dist/Nudgeling: Nudgeling.exe starts figure and
# daemon together. Needs cargo and Godot (-Godot, GODOT or "godot" in the PATH).
#
#   .\package.ps1 -Godot D:\Godot\Godot_v4.8-stable_win64.exe
#
# Export templates are not needed: the engine is copied beside the packed project.
# The scripts stay plain text (script_export_mode=0 in stage/export_presets.cfg): compiled
# ones break the spring bones of godot-vrm.
#
# If the release template for this Godot version is installed, pass it as -Engine
# to get a smaller program.
param(
    [string]$Godot = $(if ($env:GODOT) { $env:GODOT } else { 'godot' }),
    [string]$Engine = '',
    [string]$Out = (Join-Path $PSScriptRoot 'dist\Nudgeling'),
    # Models to put in, if their licence allows it. Only Seed-san (CC0) by default.
    [string[]]$Avatars = @((Join-Path $PSScriptRoot 'stage\avatars\seed_san.vrm'))
)
$ErrorActionPreference = 'Stop'

$Godot = (Get-Command $Godot -CommandType Application | Select-Object -First 1).Source
if (-not $Engine) { $Engine = $Godot }
$project = Join-Path $PSScriptRoot 'stage'
$stage = Join-Path $Out 'stage'
$pck = Join-Path $stage 'nudgeling-stage.pck'

# Godot is a windowed program: only -Wait makes PowerShell wait for it.
function Invoke-Godot([string[]]$Arguments) {
    $run = Start-Process $Godot -ArgumentList $Arguments -Wait -PassThru -WindowStyle Hidden
    if ($run.ExitCode -ne 0) { throw "Godot failed ($($run.ExitCode)): $Arguments" }
}

cargo build --release --manifest-path (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -p nudgeling-daemon
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

New-Item -ItemType Directory -Force (Join-Path $stage 'avatars') | Out-Null
$built = Join-Path $PSScriptRoot 'daemon\target\release'
Copy-Item (Join-Path $built 'nudgeling.exe') (Join-Path $Out 'Nudgeling.exe') -Force
# Console and set-key.
Copy-Item (Join-Path $built 'nudgeling-daemon.exe') $Out -Force
Copy-Item (Join-Path $PSScriptRoot 'LICENSE') $Out -Force

if (Test-Path $pck) { Remove-Item $pck }
Invoke-Godot @('--headless', '--path', "`"$project`"", '--import')
Invoke-Godot @('--headless', '--path', "`"$project`"", '--export-pack', 'Windows', "`"$pck`"")
if (-not (Test-Path $pck)) { throw 'Godot did not write the project' }
Copy-Item $Engine (Join-Path $stage 'nudgeling-stage.exe') -Force
foreach ($file in $Avatars) {
    if (Test-Path $file) { Copy-Item $file (Join-Path $stage 'avatars') -Force }
    else { Write-Warning "no model at $file" }
}
Write-Host "Done: $(Join-Path $Out 'Nudgeling.exe')"
