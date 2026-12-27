# Builds the program for users into dist/Nudgeling: Nudgeling.exe starts figure and
# daemon together. With -Setup also the installer dist/Nudgeling-Setup.exe with all
# of it, for a release, and the same in dist/Nudgeling-Setup.zip, because browsers
# like to block unsigned programs.
# Needs only cargo.
param(
    [string]$Out = (Join-Path $PSScriptRoot 'dist\Nudgeling'),
    # Figures to put in, if their licence allows it. The project's own by default.
    [string[]]$Avatars = @('snowwhite_oakheart.vrm', 'finn_flinkfuss.vrm', 'nia_quill.vrm', 'lyra_sternenhain.vrm', 'leo_winter.vrm' |
        ForEach-Object { Join-Path $PSScriptRoot "avatars\$_" }),
    # Also packs the installer.
    [switch]$Setup
)
$ErrorActionPreference = 'Stop'

# Compilers write the paths of the sources into the program, and with them the name of the user account. They become
# neutral here, in a folder of its own, so that this build and the others do not throw away each other's results.
$target = Join-Path $PSScriptRoot 'daemon\target\package'
$cargoHome = if ($env:CARGO_HOME) { $env:CARGO_HOME } else { Join-Path $env:USERPROFILE '.cargo' }
$private = [ordered]@{ $env:USERPROFILE = 'home'; $cargoHome = 'cargo'; (rustc --print sysroot) = 'rust'; $PSScriptRoot = 'nudgeling' }
$files = New-Object -ComObject Scripting.FileSystemObject
$before = @{ CARGO_ENCODED_RUSTFLAGS = $env:CARGO_ENCODED_RUSTFLAGS; CFLAGS = $env:CFLAGS; CXXFLAGS = $env:CXXFLAGS }
# crt-static: a fresh Windows has no VCRUNTIME140.dll.
$env:CARGO_ENCODED_RUSTFLAGS = (@('-Ctarget-feature=+crt-static', '-Cstrip=symbols') + @($private.Keys | ForEach-Object { "--remap-path-prefix=$_=$($private[$_])" })) -join [char]0x1f
# The C compiler gets the short names (C:\Users\NAME~1), so both.
$trims = @($cargoHome, $PSScriptRoot | ForEach-Object { $files.GetFolder($_).ShortPath; $_ } | Where-Object { $_ -notmatch ' ' } |
    Select-Object -Unique | ForEach-Object { "/d1trimfile:$_\" }) -join ' '
$env:CFLAGS = "$env:CFLAGS $trims".Trim()
$env:CXXFLAGS = "$env:CXXFLAGS $trims".Trim()
try {
    cargo build --release --locked --target-dir $target --manifest-path (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -p nudgeling-daemon -p nudgeling-stage -p nudgeling-setup --bin nudgeling --bin nudgeling-stage --bin nudgeling-setup --features nudgeling-stage/shipped
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    # With the same flags, so that it is not all compiled again. From daemon/, where cargo finds the workspace.
    New-Item -ItemType Directory -Force (Join-Path $Out 'avatars') | Out-Null
    Push-Location (Join-Path $PSScriptRoot 'daemon')
    try {
        cargo run -q --release --locked --target-dir $target -p nudgeling-setup --example licences -- (Join-Path $Out 'THIRD-PARTY.txt')
        if ($LASTEXITCODE -ne 0) { throw 'collecting the licences failed' }
    } finally { Pop-Location }
} finally {
    foreach ($name in $before.Keys) { Set-Item "env:$name" $before[$name] }
}

$built = Join-Path $target 'release'
# Whoever gets the program does not learn who built it.
foreach ($name in 'nudgeling', 'nudgeling-stage', 'nudgeling-setup') {
    $bytes = [IO.File]::ReadAllText((Join-Path $built "$name.exe"), [Text.Encoding]::GetEncoding(28591))
    if ($bytes.IndexOf("\Users\$env:USERNAME\", [StringComparison]::OrdinalIgnoreCase) -ge 0) { throw "$name.exe names the user account" }
    # A name that ends with a zero is a library it loads, not a text.
    if ($bytes -match 'VCRUNTIME140(_1)?\.dll\x00') { throw "$name.exe needs a runtime that a fresh Windows lacks" }
}
Copy-Item (Join-Path $built 'nudgeling.exe') (Join-Path $Out 'Nudgeling.exe') -Force
Copy-Item (Join-Path $built 'nudgeling-stage.exe') $Out -Force
# The assistant for models and settings.
$assistant = Join-Path $built 'nudgeling-setup.exe'
Copy-Item $assistant $Out -Force
# The console is only for developers. Earlier versions had it here.
Remove-Item (Join-Path $Out 'nudgeling-daemon.exe') -ErrorAction SilentlyContinue
Copy-Item (Join-Path $PSScriptRoot 'LICENSE') $Out -Force
Copy-Item (Join-Path $PSScriptRoot 'avatars\README.md') (Join-Path $Out 'avatars') -Force
foreach ($file in $Avatars) {
    if (Test-Path $file) { Copy-Item $file (Join-Path $Out 'avatars') -Force }
    else { throw "no figure at $file" }
}
Write-Host "Done: $(Join-Path $Out 'Nudgeling.exe')"

if (-not $Setup) { return }
$installer = Join-Path (Split-Path $Out) 'Nudgeling-Setup.exe'
$packing = Start-Process $assistant -ArgumentList '--pack', "`"$Out`"", '--out', "`"$installer`"" -PassThru -Wait
if ($packing.ExitCode -ne 0) { throw 'packing the installer failed' }
$zip = [IO.Path]::ChangeExtension($installer, '.zip')
Compress-Archive -LiteralPath $installer -DestinationPath $zip -CompressionLevel Fastest -Force
Write-Host "Done: $installer and $zip"
