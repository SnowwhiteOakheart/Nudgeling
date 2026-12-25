# Builds the program for users into dist/Nudgeling: Nudgeling.exe starts figure and
# daemon together. Then the installer dist/Nudgeling-Setup.exe with all of it.
# Needs only cargo.
param(
    [string]$Out = (Join-Path $PSScriptRoot 'dist\Nudgeling'),
    # Figures to put in, if their licence allows it. The project's own by default.
    [string[]]$Avatars = @('snowwhite_oakheart.vrm', 'finn_flinkfuss.vrm', 'nia_quill.vrm', 'lyra_sternenhain.vrm', 'leo_winter.vrm' |
        ForEach-Object { Join-Path $PSScriptRoot "avatars\$_" })
)
$ErrorActionPreference = 'Stop'

cargo build --release --manifest-path (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -p nudgeling-daemon -p nudgeling-stage -p nudgeling-setup
if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }

New-Item -ItemType Directory -Force (Join-Path $Out 'avatars') | Out-Null
$built = Join-Path $PSScriptRoot 'daemon\target\release'
Copy-Item (Join-Path $built 'nudgeling.exe') (Join-Path $Out 'Nudgeling.exe') -Force
Copy-Item (Join-Path $built 'nudgeling-stage.exe') $Out -Force
# The assistant for models and settings.
$setup = Join-Path $built 'nudgeling-setup.exe'
Copy-Item $setup $Out -Force
# Console and set-key.
Copy-Item (Join-Path $built 'nudgeling-daemon.exe') $Out -Force
Copy-Item (Join-Path $PSScriptRoot 'LICENSE') $Out -Force
Copy-Item (Join-Path $PSScriptRoot 'avatars\README.md') (Join-Path $Out 'avatars') -Force
# From daemon/, where cargo finds the workspace.
Push-Location (Join-Path $PSScriptRoot 'daemon')
try {
    cargo run -q --release -p nudgeling-setup --example licences -- (Join-Path $Out 'THIRD-PARTY.txt')
    if ($LASTEXITCODE -ne 0) { throw 'collecting the licences failed' }
} finally { Pop-Location }
foreach ($file in $Avatars) {
    if (Test-Path $file) { Copy-Item $file (Join-Path $Out 'avatars') -Force }
    else { throw "no figure at $file" }
}
Write-Host "Done: $(Join-Path $Out 'Nudgeling.exe')"

$installer = Join-Path (Split-Path $Out) 'Nudgeling-Setup.exe'
$packing = Start-Process $setup -ArgumentList '--pack', "`"$Out`"", '--out', "`"$installer`"" -PassThru -Wait
if ($packing.ExitCode -ne 0) { throw 'packing the installer failed' }
Write-Host "Done: $installer"
