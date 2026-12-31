# Builds the package for the Microsoft Store into dist/msix: Nudgeling-<version>.msix, and the picture for its page there.
# Nothing is submitted, installed or trusted. Needs cargo, the Windows SDK (makeappx, makepri) and the runtime of Visual C++
# from Visual Studio or its build tools. What to do with the package: docs/store/SUBMISSION.md. Checked by test-msix.ps1.
param(
    [string]$Out = (Join-Path $PSScriptRoot 'dist\msix'),
    # Who offers it, from Partner Center > Product identity. Usually they are in packaging/windows/store-identity.psd1.
    [string]$IdentityName,
    [string]$Publisher,
    [string]$PublisherDisplayName,
    # Only for installing it by hand somewhere: a certificate with its key, whose subject is the publisher. The Store signs
    # what is submitted itself. The password is asked for.
    [string]$Pfx,
    # Folder with vcruntime140.dll and the others, if Visual Studio is not found.
    [string]$CppRuntime,
    # Takes the program as it is in $Out\files instead of building it again.
    [switch]$NoBuild
)
$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot 'packaging\windows'
$files = Join-Path $Out 'files'

function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    $said = & $Tool @Arguments 2>&1
    if ($LASTEXITCODE -ne 0) { $said | Out-Host; throw "$(Split-Path $Tool -Leaf) failed" }
}

# Three values or none: with only some of them it would be a package that nobody can use.
$identity = Import-PowerShellDataFile (Join-Path $source 'store-identity.psd1')
foreach ($name in 'IdentityName', 'Publisher', 'PublisherDisplayName') {
    if ($PSBoundParameters.ContainsKey($name)) { $identity[$name] = $PSBoundParameters[$name] }
}
$given = @($identity.Values | Where-Object { $_ }).Count
if ($given -notin 0, 3) { throw 'IdentityName, Publisher and PublisherDisplayName belong together: all or none' }
$isTest = $given -eq 0
if ($isTest) {
    $identity = @{ IdentityName = 'Nudgeling.LocalTest'; Publisher = 'CN=Nudgeling Local Test'; PublisherDisplayName = 'Local test, not for the Store' }
}

# The Store wants a first number above 0 and keeps the fourth for itself. So 0.14.0 becomes 1.14.0.0 and 1.0.0 becomes 2.0.0.0.
$version = [regex]::Match((Get-Content (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -Raw), '(?m)^version = "(\d+)\.(\d+)\.(\d+)"')
if (-not $version.Success) { throw 'no version in daemon/Cargo.toml' }
$number = '{0}.{1}.{2}.0' -f (1 + $version.Groups[1].Value), $version.Groups[2].Value, $version.Groups[3].Value

$kits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin'
$sdk = Get-ChildItem $kits -Directory -Filter '10.*' -ErrorAction SilentlyContinue |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64\makeappx.exe') } | Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $sdk) { throw 'the Windows SDK is missing (makeappx.exe)' }
$sdk = Join-Path $sdk.FullName 'x64'

# llama.cpp and CrispASR need the runtime of Visual C++. An app of the Store may not start its installer, which asks for an
# administrator, so the files lie beside the program and the assistant copies them to what it loads (`bring_cpp_runtime`).
if (-not $CppRuntime) {
    $vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $studio = if (Test-Path $vswhere) { & $vswhere -products * -latest -property installationPath }
    if ($studio) {
        $CppRuntime = Get-ChildItem (Join-Path $studio 'VC\Redist\MSVC\*\x64\Microsoft.VC*.CRT') -Directory |
            Sort-Object { [version]$_.Parent.Parent.Name } | Select-Object -Last 1 -ExpandProperty FullName
    }
}
if (-not $CppRuntime) { throw 'no runtime of Visual C++ found; name its folder with -CppRuntime' }
$openMp = Get-ChildItem (Split-Path $CppRuntime) -Directory -Filter 'Microsoft.VC*.OpenMP' -ErrorAction SilentlyContinue | Select-Object -First 1
$libraries = @('vcruntime140', 'vcruntime140_1', 'msvcp140', 'msvcp140_1', 'msvcp140_2', 'msvcp140_atomic_wait', 'msvcp140_codecvt_ids', 'concrt140' |
    ForEach-Object { Join-Path $CppRuntime "$_.dll" })
$libraries += if ($openMp) { Join-Path $openMp.FullName 'vcomp140.dll' } else { Join-Path $CppRuntime 'vcomp140.dll' }
foreach ($file in $libraries) { if (-not (Test-Path $file)) { throw "$file is missing" } }
$runtimeVersion = (Get-Item $libraries[0]).VersionInfo
# Older ones crash programs of newer compilers.
if ([version]::new($runtimeVersion.FileMajorPart, $runtimeVersion.FileMinorPart) -lt [version]'14.40') { throw "the runtime of Visual C++ in $CppRuntime is too old" }

if (-not $NoBuild) {
    if (Test-Path $files) {
        if (-not (Test-Path (Join-Path $files 'Nudgeling.exe'))) { throw "$files holds something else; name another folder with -Out" }
        Remove-Item $files -Recurse -Force
    }
    & (Join-Path $PSScriptRoot 'package.ps1') -Out $files
}
foreach ($name in 'Images', 'Strings') {
    if (Test-Path (Join-Path $files $name)) { Remove-Item (Join-Path $files $name) -Recurse -Force }
}
Copy-Item $libraries $files -Force
$notices = Join-Path $files 'THIRD-PARTY.txt'
$note = "Microsoft Visual C++ Runtime $($runtimeVersion.FileVersion)"
if (-not (Select-String -LiteralPath $notices -SimpleMatch $note -Quiet)) {
    Add-Content -LiteralPath $notices -Encoding utf8 -Value @"

================================================================================
$note
$(($libraries | Split-Path -Leaf) -join ', ')

Copyright (c) Microsoft Corporation. All rights reserved. Redistributable code of
Visual Studio, passed on unchanged under its licence terms:
https://visualstudio.microsoft.com/license-terms/
"@
}

Push-Location (Join-Path $PSScriptRoot 'daemon')
try {
    cargo run -q --release --locked -p nudgeling-setup --example store_images -- 'assets/nudgeling.png' (Join-Path $files 'Images') (Join-Path $Out 'store-tile-300.png')
    if ($LASTEXITCODE -ne 0) { throw 'making the images failed' }
} finally { Pop-Location }

$manifest = Get-Content (Join-Path $source 'AppxManifest.xml') -Raw
$values = $identity.Clone()
$values.Version = $number
foreach ($name in $values.Keys) { $manifest = $manifest.Replace("{$name}", [Security.SecurityElement]::Escape($values[$name])) }
$manifestFile = Join-Path $files 'AppxManifest.xml'
[IO.File]::WriteAllText($manifestFile, $manifest)

# The texts go into resources.pri and are not needed after that.
Copy-Item (Join-Path $source 'Strings') $files -Recurse
Invoke-Tool (Join-Path $sdk 'makepri.exe') @('new', '/pr', $files, '/cf', (Join-Path $source 'priconfig.xml'), '/mn', $manifestFile, '/of', (Join-Path $files 'resources.pri'), '/o')
Remove-Item (Join-Path $files 'Strings') -Recurse -Force

$package = Join-Path $Out "Nudgeling-$number$(if ($isTest) { '-test' }).msix"
Invoke-Tool (Join-Path $sdk 'makeappx.exe') @('pack', '/d', $files, '/p', $package, '/o', '/h', 'SHA256')
if ($Pfx) {
    $password = [Net.NetworkCredential]::new('', (Read-Host 'Password of the certificate' -AsSecureString)).Password
    Invoke-Tool (Join-Path $sdk 'signtool.exe') @('sign', '/fd', 'SHA256', '/f', $Pfx, '/p', $password, $package)
}
Write-Host "Done: $package ($([math]::Round((Get-Item $package).Length / 1MB)) MB)"
if ($isTest) { Write-Warning 'With a test identity: good for test-msix.ps1, not for the Store. Fill in packaging/windows/store-identity.psd1.' }
