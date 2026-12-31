# Checks the package of package-msix.ps1 without showing anything on the desktop. First the file itself: manifest, images,
# texts, programs. Then it is registered for this user for a moment, unpacked and under a test identity (needs the developer
# mode of Windows, no certificate and no administrator), and run invisibly with a port, data and a home folder of its own:
# where the data ends up, that the program folder stays as it is, starting with Windows, the end from the menu.
# Whatever happens, the package is removed again at the end.
param(
    # The newest in dist/msix unless another is named.
    [string]$Package,
    [int]$Port = 47985,
    # Only checks the file.
    [switch]$FileOnly,
    # A llama-server.exe that is there already, to see that it takes the runtime of Visual C++ from the package. Only read.
    [string]$LlamaServer,
    # Lets the Windows App Certification Kit check the package afterwards. It asks for an administrator, opens windows and
    # starts the program visibly, so never without the user.
    [switch]$Wack
)
$ErrorActionPreference = 'Stop'
if (-not $Package) {
    $Package = Get-ChildItem (Join-Path $PSScriptRoot 'dist\msix') -Filter '*.msix' -ErrorAction SilentlyContinue |
        Sort-Object LastWriteTime | Select-Object -Last 1 -ExpandProperty FullName
}
if (-not $Package -or -not (Test-Path $Package)) { throw 'no package; run package-msix.ps1 first' }
$Package = (Resolve-Path $Package).Path
$work = Join-Path ([IO.Path]::GetTempPath()) "nudgeling-msix-$PID"
$files = Join-Path $work 'files'
$script:failed = 0

function Test-That([bool]$Ok, [string]$What) {
    Write-Host "$(if ($Ok) { 'ok    ' } else { 'FAILED' }) $What"
    if (-not $Ok) { $script:failed++ }
}
function Wait-Until([scriptblock]$Condition, [int]$Seconds) {
    $until = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $until) {
        if (& $Condition) { return $true }
        Start-Sleep -Milliseconds 250
    }
    return $false
}
function Get-Contents([string]$Folder) {
    Get-ChildItem $Folder -Recurse -File | ForEach-Object { "$($_.FullName.Substring($Folder.Length)) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }
}

$sdk = Get-ChildItem (Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\bin') -Directory -Filter '10.*' |
    Where-Object { Test-Path (Join-Path $_.FullName 'x64\makeappx.exe') } | Sort-Object { [version]$_.Name } | Select-Object -Last 1
$sdk = Join-Path $sdk.FullName 'x64'
New-Item -ItemType Directory $work | Out-Null
$registered = $null
$local = $null
try {
    # --- The file. makeappx checks the manifest against its schema and every block against its hash. ---
    $said = & (Join-Path $sdk 'makeappx.exe') unpack /p $Package /d $files 2>&1
    Test-That ($LASTEXITCODE -eq 0) "$(Split-Path $Package -Leaf) can be unpacked"
    if ($LASTEXITCODE -ne 0) { $said | Out-Host; exit 1 }
    [xml]$manifest = Get-Content (Join-Path $files 'AppxManifest.xml') -Raw
    $root = $manifest.Package
    $isTest = $root.Identity.Name -eq 'Nudgeling.LocalTest'
    $cargo = [regex]::Match((Get-Content (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -Raw), '(?m)^version = "(\d+)\.(\d+\.\d+)"')
    Test-That ($root.Identity.Version -eq "$(1 + $cargo.Groups[1].Value).$($cargo.Groups[2].Value).0") "version $($root.Identity.Version) fits daemon/Cargo.toml"
    Test-That (-not (Select-String -LiteralPath (Join-Path $files 'AppxManifest.xml') -Pattern '\{[A-Z]\w+\}' -CaseSensitive -Quiet)) 'nothing left open in the manifest'

    $wanted = 'runFullTrust', 'microphone', 'webcam', 'location'
    $asked = @($root.Capabilities.ChildNodes | Where-Object { $_.NodeType -eq 'Element' } | ForEach-Object { $_.Name })
    Test-That (-not (Compare-Object $wanted $asked)) "asks only for $($wanted -join ', ')"
    $programs = @($root.Applications.Application.Executable) + 'nudgeling-stage.exe'
    Test-That (-not ($programs | Where-Object { -not (Test-Path (Join-Path $files $_)) })) 'all programs are in it'
    $libraries = 'vcruntime140.dll', 'vcruntime140_1.dll', 'msvcp140.dll', 'vcomp140.dll'
    Test-That (-not ($libraries | Where-Object { -not (Test-Path (Join-Path $files $_)) })) 'the runtime of Visual C++ too'
    $foreign = @(Get-ChildItem $files -Recurse -File | Where-Object { $_.Extension -in '.pfx', '.snk', '.pdb', '.resw', '.zip', '.sqlite3', '.toml', '.token', '.log' })
    Test-That ($foreign.Count -eq 0) 'no keys, data or leftovers of the build'
    $foreign | ForEach-Object { Write-Host "       $($_.Name)" }
    $elevated = @(Get-ChildItem $files -Filter '*.exe' | Where-Object {
            [Text.Encoding]::GetEncoding(28591).GetString([IO.File]::ReadAllBytes($_.FullName)) -match 'level="(requireAdministrator|highestAvailable)"|uiAccess="true"' })
    Test-That ($elevated.Count -eq 0) 'no program asks for an administrator'

    Add-Type -AssemblyName System.Drawing
    $sizes = @{ AppList = 44, 44; SmallTile = 71, 71; MedTile = 150, 150; WideTile = 310, 150; StoreLogo = 50, 50 }
    $wrong = @(foreach ($name in $sizes.Keys) {
        foreach ($scale in 100, 125, 150, 200, 400) {
            $file = Join-Path $files "Images\$name.scale-$scale.png"
            if (-not (Test-Path $file)) { "$file is missing"; continue }
            $picture = [Drawing.Image]::FromFile($file)
            $off = [math]::Max([math]::Abs($picture.Width - $sizes[$name][0] * $scale / 100), [math]::Abs($picture.Height - $sizes[$name][1] * $scale / 100))
            $picture.Dispose()
            if ($off -gt 1) { "$file has the wrong size" }
        }
    })
    $wrong += @(foreach ($size in 16, 24, 32, 48, 256) { foreach ($form in '', '_altform-unplated', '_altform-lightunplated') {
            if (-not (Test-Path (Join-Path $files "Images\AppList.targetsize-$size$form.png"))) { "AppList $size$form is missing" } } })
    Test-That (-not $wrong) 'all logos in all sizes'
    $wrong | ForEach-Object { Write-Host "       $_" }

    $dump = Join-Path $work 'resources.xml'
    $null = & (Join-Path $sdk 'makepri.exe') dump /if (Join-Path $files 'resources.pri') /of $dump /o 2>&1
    $texts = if (Test-Path $dump) { Get-Content $dump -Raw }
    $missing = @($root.Resources.Resource.Language | Where-Object { $texts -notmatch "Language-$_" })
    Test-That ($texts -and $missing.Count -eq 0 -and $texts -match 'name="SetupName"') "texts in $($root.Resources.Resource.Language -join ', ')"
    if ($FileOnly) { exit [int]($script:failed -gt 0) }

    # --- The program inside a package. ---
    cargo build -q --release --manifest-path (Join-Path $PSScriptRoot 'daemon\Cargo.toml') -p nudgeling-desktop -p nudgeling-stage --example store_probe --example quit
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    $examples = Join-Path $PSScriptRoot 'daemon\target\release\examples'
    Copy-Item (Join-Path $examples 'store_probe.exe') $files
    # Always an identity of its own, so that it never meets an edition that the user has installed.
    $root.Identity.Name = "Nudgeling.LocalTest$PID"
    $root.Identity.Publisher = 'CN=Nudgeling Local Test'
    # Not in the start menu either.
    foreach ($application in @($root.Applications.Application)) { $application.VisualElements.SetAttribute('AppListEntry', 'none') }
    $manifest.Save((Join-Path $files 'AppxManifest.xml'))
    Add-AppxPackage -Register (Join-Path $files 'AppxManifest.xml')
    $registered = Get-AppxPackage "Nudgeling.LocalTest$PID"
    Test-That ([bool]$registered) 'Windows registers it'
    if (-not $registered) { exit 1 }
    $family = $registered.PackageFamilyName
    $local = Join-Path $env:LOCALAPPDATA "Packages\$family"
    $data = Join-Path $local 'LocalState'
    $homeFolder = Join-Path $work 'home'
    New-Item -ItemType Directory $homeFolder | Out-Null
    $before = Get-Contents $files

    $script:reports = 0
    function Invoke-Probe([string[]]$Task) {
        $script:reports++
        $report = Join-Path $work "report-$script:reports.txt"
        $line = (@($report) + $Task | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -join ' '
        Invoke-CommandInDesktopPackage -PackageFamilyName $family -AppId Nudgeling -Command (Join-Path $files 'store_probe.exe') -Args $line
        if (-not (Wait-Until { Test-Path $report } 20)) { throw "no answer from inside the package ($($Task[0]))" }
        $answer = @{}
        foreach ($text in Get-Content $report) { $key, $value = $text -split '=', 2; $answer[$key] = $value }
        $answer
    }
    $seen = Invoke-Probe 'look'
    Test-That ($seen.data -eq $data) 'it knows that it is a package, and where its data belongs'
    Test-That ($seen.starts -eq 'False' -and $seen.switched_on -eq 'True' -and $seen.switched_off -eq 'True') 'starting with Windows is off, and can be switched on and off'
    Test-That ($seen.media -eq 'ok') 'it may ask what plays'
    if ($seen.starts -ne 'False' -or $seen.switched_on -ne 'True' -or $seen.switched_off -ne 'True' -or $seen.media -ne 'ok') { $seen | Out-Host }

    $id = [int](Invoke-Probe @('run', $homeFolder, (Join-Path $files 'Nudgeling.exe'), '--unattended', '--no-voice', '--port', "$Port")).pid
    $app = Get-Process -Id $id
    $null = $app.Handle
    try {
        $log = Join-Path $data 'logs\nudgeling.log'
        Test-That (Wait-Until { (Test-Path $log) -and (Select-String 'stage connected' $log -Quiet) } 30) 'figure and daemon start in the package'
        $problems = @(Get-ChildItem (Join-Path $data 'logs') -Filter '*.log' -ErrorAction SilentlyContinue | Select-String 'panicked|ERROR|cannot be read')
        Test-That ($problems.Count -eq 0) 'without errors'
        $problems | Select-Object -First 5 | ForEach-Object { Write-Host "       $($_.Line)" }
        Test-That (Test-Path (Join-Path $data 'memory.sqlite3')) 'the memory is in the data of the package'
        $copies = @(Get-ChildItem (Join-Path $homeFolder 'Nudgeling\backups') -Filter 'memory-*.sqlite3' -ErrorAction SilentlyContinue)
        Test-That ($copies.Count -eq 1) 'its copy is where it stays when the package goes'
        Test-That (-not (Test-Path (Join-Path $local 'LocalCache\Local\Nudgeling'))) 'nothing is redirected'

        $env:NUDGELING_STORE_DATA = $data
        try { $menu = Start-Process (Join-Path $examples 'quit.exe') -PassThru -WindowStyle Hidden -ArgumentList "--port=$Port" }
        finally { Remove-Item env:NUDGELING_STORE_DATA }
        $null = $menu.Handle
        $ended = $menu.WaitForExit(25000)
        Test-That ($ended -and $menu.ExitCode -eq 0 -and $app.WaitForExit(5000) -and $app.ExitCode -eq 0) '"Beenden" in the menu ends it'
        if (-not $ended) { Stop-Process -Id $menu.Id }
    } finally {
        if (-not $app.HasExited) { Stop-Process -Id $id }
    }
    Test-That (-not (Compare-Object $before (Get-Contents $files))) 'the program folder is as before'

    if ($LlamaServer) {
        # A copy in the data of the package, as the assistant would load it, without the runtime of Visual C++ beside it.
        $folder = Join-Path $data 'runtimes\llama'
        New-Item -ItemType Directory -Force $folder | Out-Null
        Get-ChildItem (Split-Path $LlamaServer) -File | Where-Object { $_.Name -notmatch '^(vcruntime|msvcp|vcomp|concrt)' -and ($_.Name -eq 'llama-server.exe' -or $_.Extension -eq '.dll') -and $_.Name -notmatch 'cuda|cublas|cufft' } |
            Copy-Item -Destination $folder
        $null = Invoke-Probe @('libraries', $folder)
        $id = [int](Invoke-Probe @('run', $homeFolder, (Join-Path $folder 'llama-server.exe'), '--port', "$($Port + 1)", '--host', '127.0.0.1')).pid
        Start-Sleep -Seconds 4
        $server = Get-Process -Id $id -ErrorAction SilentlyContinue
        Test-That ([bool]$server) 'a downloaded llama-server runs'
        if ($server) {
            $loaded = @($server.Modules.FileName | Where-Object { $_ -match '\\(vcruntime140|msvcp140|vcomp140)[^\\]*\.dll$' })
            Test-That ($loaded -and -not ($loaded | Where-Object { -not $_.StartsWith($folder, 'OrdinalIgnoreCase') })) 'and takes the runtime of Visual C++ that the package brings'
            $loaded | ForEach-Object { Write-Host "       $_" }
            Stop-Process -Id $id
            $server.WaitForExit()
        }
    }
} finally {
    if ($registered) {
        Remove-AppxPackage $registered.PackageFullName
        $gone = Wait-Until { -not (Test-Path $local) } 15
        Test-That (-not (Get-AppxPackage "Nudgeling.LocalTest$PID")) 'Windows removes it again'
        Test-That $gone 'and its data with it'
        Test-That ([bool](Get-ChildItem (Join-Path $work 'home\Nudgeling\backups') -ErrorAction SilentlyContinue)) 'the copies of the memory stay'
    }
    Start-Sleep -Milliseconds 300
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
if ($Wack) {
    if ($isTest) { Write-Warning 'With the test identity some of its remarks mean nothing.' }
    $report = [IO.Path]::ChangeExtension($Package, '.wack.xml')
    if (Test-Path $report) { Remove-Item $report }
    $kit = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10\App Certification Kit\appcert.exe'
    if (-not (Test-Path $kit)) { throw 'the Windows App Certification Kit is missing' }
    Start-Process $kit -Verb RunAs -Wait -ArgumentList 'test', '-appxpackagepath', "`"$Package`"", '-reportoutputpath', "`"$report`""
    if (Test-Path $report) { Write-Host "Overall result: $(([xml](Get-Content $report -Raw)).REPORT.OVERALL_RESULT), see $report" }
    else { Test-That $false 'the kit wrote a report' }
}
if ($script:failed) { exit 1 }
