# Checks dist/Nudgeling without showing anything on the desktop: the figure does not start alone, it starts, a second
# start is refused, the memory is backed up, a visitor comes when invited, and "Beenden" in the menu ends all of it.
param(
    [int]$Port = 47990,
    [string]$Dist = (Join-Path $PSScriptRoot 'dist')
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $Dist 'Nudgeling\Nudgeling.exe'
$data = Join-Path ([IO.Path]::GetTempPath()) "nudgeling-test-$PID"
$token = Join-Path $env:LOCALAPPDATA "Nudgeling\session-$Port.token"
$options = @('--unattended', '--no-voice', '--port', $Port, '--data-dir', "`"$data`"")
$script:failed = 0

function Test-That([bool]$Ok, [string]$What) {
    Write-Host "$(if ($Ok) { 'ok    ' } else { 'FAILED' }) $What"
    if (-not $Ok) { $script:failed++ }
}
function Get-Stage { Get-CimInstance Win32_Process -Filter "ParentProcessId=$($app.Id) and Name='nudgeling-stage.exe'" }

# Built first, so that the time limits below only measure the program.
cargo build -q --release --manifest-path (Join-Path $PSScriptRoot "daemon\Cargo.toml") -p nudgeling-stage --example quit
if ($LASTEXITCODE -ne 0) { throw "cargo build failed" }

Test-That (-not (Test-Path (Join-Path $Dist 'Nudgeling\nudgeling-daemon.exe'))) 'no console for developers in it'
$alone = Start-Process (Join-Path $Dist 'Nudgeling\nudgeling-stage.exe') -ArgumentList '--headless', "--port=$Port" -PassThru -WindowStyle Hidden
$null = $alone.Handle
$ended = $alone.WaitForExit(5000)
Test-That ($ended -and $alone.ExitCode -eq 1) 'the figure does not start without Nudgeling'
if (-not $ended) { Stop-Process -Id $alone.Id }

$app = Start-Process $exe -ArgumentList $options -PassThru
try {
    $null = $app.Handle # otherwise there is no exit code
    $log = Join-Path $data 'logs\nudgeling.log'
    $until = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $until -and -not ((Test-Path $log) -and (Select-String 'stage connected' $log -Quiet))) {
        Start-Sleep -Milliseconds 200
    }
    $stage = Get-Stage
    Test-That ([bool]$stage -and (Select-String 'stage connected' $log -Quiet)) 'starts figure and daemon'
    $lacks = "panicked|ERROR|cannot be read"
    $problems = @(Select-String $lacks (Join-Path $data 'logs\stage.log'))
    Test-That ($problems.Count -eq 0) 'the figure loads without errors'
    $problems | Select-Object -First 5 | ForEach-Object { Write-Host "       $($_.Line)" }

    $copies = @(Get-ChildItem (Join-Path $data 'backups') -Filter 'memory-*.sqlite3' -ErrorAction SilentlyContinue)
    Test-That ($copies.Count -eq 1) 'the memory is backed up'

    $second = Start-Process $exe -ArgumentList $options -PassThru
    $null = $second.Handle
    $ended = $second.WaitForExit(10000)
    Test-That ($ended -and $second.ExitCode -eq 1) 'a second start is refused'
    if (-not $ended) { Stop-Process -Id $second.Id }

    $quit = Join-Path $PSScriptRoot "daemon\target\release\examples\quit.exe"
    $menu = Start-Process $quit -PassThru -WindowStyle Hidden -ArgumentList "--port=$Port", '--invite'
    $null = $menu.WaitForExit(10000)
    $until = (Get-Date).AddSeconds(50)
    while ((Get-Date) -lt $until -and -not (Select-String 'welcomes the visitor' $log -Quiet)) { Start-Sleep -Milliseconds 300 }
    Test-That ((Select-String 'welcomes the visitor' $log -Quiet) -and @(Get-Stage).Count -eq 2) 'a visitor comes when invited'
    $problems = @(Select-String $lacks (Join-Path $data 'logs\visitor.log'))
    Test-That ($problems.Count -eq 0) 'the visitor loads without errors'
    $problems | Select-Object -First 5 | ForEach-Object { Write-Host "       $($_.Line)" }

    $figures = @(Get-Stage)
    $menu = Start-Process $quit -PassThru -WindowStyle Hidden -ArgumentList "--port=$Port"
    $null = $menu.Handle
    $ended = $menu.WaitForExit(25000)
    Test-That ($ended -and $menu.ExitCode -eq 0) '"Beenden" reaches the daemon'
    if (-not $ended) { Stop-Process -Id $menu.Id }
    Test-That ($app.WaitForExit(5000) -and $app.ExitCode -eq 0) 'the program ends'
    Start-Sleep -Milliseconds 500
    $left = @($figures.ProcessId | Where-Object { $_ -and (Get-Process -Id $_ -ErrorAction SilentlyContinue) })
    Test-That ($figures -and $left.Count -eq 0) 'and all figures with it'
} finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id }
    Start-Sleep -Milliseconds 300
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $token -ErrorAction SilentlyContinue
}
if ($script:failed) { exit 1 }
