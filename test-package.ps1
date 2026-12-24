# Checks dist/Nudgeling without showing anything on the desktop: it starts, a second
# start is refused, and "Beenden" in the menu ends all of it.
param(
    [int]$Port = 47990
)
$ErrorActionPreference = 'Stop'
$exe = Join-Path $PSScriptRoot 'dist\Nudgeling\Nudgeling.exe'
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

$app = Start-Process $exe -ArgumentList $options -PassThru
try {
    $null = $app.Handle # otherwise there is no exit code
    $log = Join-Path $data 'logs\nudgeling.log'
    $until = (Get-Date).AddSeconds(20)
    while ((Get-Date) -lt $until -and -not (Select-String 'stage connected' $log -Quiet -ErrorAction SilentlyContinue)) {
        Start-Sleep -Milliseconds 200
    }
    $stage = Get-Stage
    Test-That ([bool]$stage -and (Select-String 'stage connected' $log -Quiet)) 'starts figure and daemon'
    $lacks = "panicked|ERROR|cannot be read"
    $problems = @(Select-String $lacks (Join-Path $data 'logs\stage.log'))
    Test-That ($problems.Count -eq 0) 'the figure loads without errors'
    $problems | Select-Object -First 5 | ForEach-Object { Write-Host "       $($_.Line)" }

    $second = Start-Process $exe -ArgumentList $options -PassThru
    $null = $second.Handle
    $ended = $second.WaitForExit(10000)
    Test-That ($ended -and $second.ExitCode -eq 1) 'a second start is refused'
    if (-not $ended) { Stop-Process -Id $second.Id }

    $menu = Start-Process (Join-Path $PSScriptRoot "daemon\target\release\examples\quit.exe") -PassThru -WindowStyle Hidden -ArgumentList "--port=$Port"
    $null = $menu.Handle
    $ended = $menu.WaitForExit(25000)
    Test-That ($ended -and $menu.ExitCode -eq 0) '"Beenden" reaches the daemon'
    if (-not $ended) { Stop-Process -Id $menu.Id }
    Test-That ($app.WaitForExit(5000) -and $app.ExitCode -eq 0) 'the program ends'
    Start-Sleep -Milliseconds 500
    Test-That (-not ($stage -and (Get-Process -Id $stage.ProcessId -ErrorAction SilentlyContinue))) 'and the figure with it'
} finally {
    if (-not $app.HasExited) { Stop-Process -Id $app.Id }
    Start-Sleep -Milliseconds 300
    Remove-Item $data -Recurse -Force -ErrorAction SilentlyContinue
    Remove-Item $token -ErrorAction SilentlyContinue
}
if ($script:failed) { exit 1 }
