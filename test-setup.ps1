# Checks dist/Nudgeling-Setup.exe without showing anything: it installs into a folder of
# its own, writes the settings, the program starts there, and it can be removed again.
# With -Models it also downloads: '--brain qwen --voice small --backend vulkan' and so on.
param(
    [int]$Port = 47991,
    [string]$Models = '--brain none --voice off --no-ears',
    # Kept if given, to go on with a download.
    [string]$Data,
    [string]$Dist = (Join-Path $PSScriptRoot 'dist')
)
$ErrorActionPreference = 'Stop'
$setup = Join-Path $Dist 'Nudgeling-Setup.exe'
$base = Join-Path ([IO.Path]::GetTempPath()) "nudgeling-setup-test-$PID"
$keep = [bool]$Data
if (-not $keep) { $Data = Join-Path $base 'data' }
$folder = Join-Path $base 'Programs\Nudgeling'
$key = "Nudgeling-setup-test-$PID"
$entry = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$key"
$token = Join-Path $env:LOCALAPPDATA "Nudgeling\session-$Port.token"
$places = "--unattended --links `"$base`" --key $key --data-dir `"$Data`""
$script:failed = 0

function Test-That([bool]$Ok, [string]$What) {
    Write-Host "$(if ($Ok) { 'ok    ' } else { 'FAILED' }) $What"
    if (-not $Ok) { $script:failed++ }
}
function Invoke-Hidden([string]$Program, [string]$Options) {
    $log = Join-Path $base 'log.txt'
    $run = Start-Process $Program -ArgumentList $Options -PassThru -Wait -RedirectStandardError $log
    if ($run.ExitCode -ne 0) { Get-Content $log | Select-Object -Last 5 | Write-Host }
    $run.ExitCode
}

New-Item -ItemType Directory $base | Out-Null
try {
    $began = Get-Date
    $code = Invoke-Hidden $setup "$places --folder `"$folder`" $Models"
    Test-That ($code -eq 0) "installs ($([int]((Get-Date) - $began).TotalSeconds) s)"
    Test-That ((Test-Path "$folder\Nudgeling.exe") -and (Test-Path "$Data\voice.toml")) 'program and settings are there'
    $figures = Get-ChildItem -LiteralPath "$folder\avatars" -Filter '*.vrm' -File
    $expected = @('snowwhite_oakheart.vrm', 'finn_flinkfuss.vrm', 'nia_quill.vrm', 'lyra_sternenhain.vrm', 'leo_winter.vrm')
    Test-That (-not (Compare-Object $expected @($figures.Name))) 'all five bundled figures'
    Test-That ((Test-Path "$folder\LICENSE") -and (Select-String 'Silero Team' "$folder\THIRD-PARTY.txt" -Quiet)) 'with all licences'
    Test-That ((Get-ChildItem "$base\start-menu" -Filter *.lnk).Count -eq 2) 'two shortcuts'
    Test-That ((Get-ItemProperty $entry).UninstallString -match 'uninstall') 'listed among the programs'
    Test-That ((Invoke-Hidden $setup "$places --folder `"$folder`" $Models") -eq 0) 'installs over itself'

    $app = Start-Process "$folder\Nudgeling.exe" -PassThru -ArgumentList "--unattended --no-voice --port $Port --data-dir `"$Data`""
    $null = $app.Handle
    try {
        $log = "$Data\logs\nudgeling.log"
        $until = (Get-Date).AddSeconds(20)
        while ((Get-Date) -lt $until -and -not ((Test-Path $log) -and (Select-String 'stage connected' $log -Quiet))) {
            Start-Sleep -Milliseconds 200
        }
        Test-That ([bool](Select-String 'stage connected' $log -Quiet)) 'the installed program starts'
        # An update waits until the program has ended.
        Set-Content "$folder\LICENSE" 'old'
        $update = Start-Process $setup -PassThru -RedirectStandardError "$base\update.txt" -ArgumentList "--update $places --folder `"$folder`""
        $null = $update.Handle
        Start-Sleep 2
        Test-That (-not $update.HasExited -and (Get-Content "$folder\LICENSE" -TotalCount 1) -eq 'old') 'an update waits for the program'
        $stage = Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) and Name='nudgeling-stage.exe'"
    } finally {
        if (-not $app.HasExited) { Stop-Process -Id $app.Id }
        if ($stage) { Stop-Process -Id $stage.ProcessId -ErrorAction SilentlyContinue }
    }

    $ended = $update.WaitForExit(90000)
    if (-not $ended) { Stop-Process -Id $update.Id }
    Test-That ($ended -and $update.ExitCode -eq 0 -and (Get-Content "$folder\LICENSE" -TotalCount 1) -ne 'old') 'and then replaces it'
    Test-That (-not (Test-Path "$folder\.before-update") -and (Test-Path "$folder\Nudgeling.exe")) 'without leaving the old files'
    if ($update.ExitCode -ne 0) { Get-Content "$base\update.txt" | Select-Object -Last 5 | Write-Host }

    $code = Invoke-Hidden "$folder\nudgeling-setup.exe" "--uninstall $places"
    $until = (Get-Date).AddSeconds(15)
    while ((Get-Date) -lt $until -and ((Test-Path $entry) -or (Test-Path $folder))) { Start-Sleep -Milliseconds 200 }
    Test-That ($code -eq 0 -and -not (Test-Path $folder)) 'removes itself completely'
    Test-That (-not (Test-Path $entry) -and -not (Get-ChildItem "$base\start-menu")) 'and its shortcuts and entry'
    Test-That (Test-Path "$Data\voice.toml") 'but not the settings'
} finally {
    Remove-Item $entry -ErrorAction SilentlyContinue
    Remove-Item $token -ErrorAction SilentlyContinue
    Remove-Item $base -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item (Join-Path ([IO.Path]::GetTempPath()) 'nudgeling-remove-*.exe') -ErrorAction SilentlyContinue
}
if ($script:failed) { exit 1 }
