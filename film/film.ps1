# Makes the demo video of Nudgeling, step by step. How: film/README.md.
#   .\film\film.ps1 start                 the figure with its own data, on the monitor of the film
#   .\film\film.ps1 record push, sit      records these scenes (all without names)
#   .\film\film.ps1 stop
#   .\film\film.ps1 cut                   the pictures from the recorded scenes
#   .\film\film.ps1 speak                 the texts, with the voice of the figure
#   .\film\film.ps1 narrate               the figure that speaks
#   .\film\film.ps1 mix                   the film and its subtitles
#   .\film\film.ps1 clips                 short clips and stills for README and website
param(
    [Parameter(Position = 0)][ValidateSet('start', 'record', 'send', 'stop', 'speak', 'cut', 'narrate', 'mix', 'clips')][string]$Do,
    [Parameter(Position = 1)][string[]]$Names,
    # The monitor of the film, as ffmpeg counts them.
    [int]$Monitor = 1,
    [int]$Port = 47810,
    # The voice of the narrator, one that the speech model knows.
    [string]$Voice = 'ono_anna',
    [string]$Work = (Join-Path $PSScriptRoot '..\dist\film')
)
$ErrorActionPreference = 'Stop'
$Names = @($Names -split ',' | Where-Object { $_ })
$root = Split-Path $PSScriptRoot
$program = Join-Path $root 'dist\Nudgeling'
# Not in the package, but package.ps1 builds it too.
$daemon = Join-Path $root 'daemon\target\package\release\nudgeling-daemon.exe'
$mine = Join-Path $env:LOCALAPPDATA 'Nudgeling'
$Work = [IO.Path]::GetFullPath($Work)
foreach ($name in 'raw', 'look', 'cut', 'voice') { New-Item -ItemType Directory -Force (Join-Path $Work $name) | Out-Null }
$data = Join-Path $Work 'data'
. (Join-Path $PSScriptRoot 'stage.ps1')
Add-Type -AssemblyName System.Windows.Forms
$Screen = ([Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary } | Select-Object -First 1).Bounds
if (-not $Screen -and $Do -in 'start', 'record') { throw 'the film needs a second monitor' }
function Get-Filmed { Get-CimInstance Win32_Process -Filter "Name like 'Nudgeling%'" | Where-Object CommandLine -match "\b$Port\b" }
$clock = [Diagnostics.Stopwatch]::StartNew()

switch ($Do) {
    { $_ -in 'cut', 'speak', 'narrate', 'mix', 'clips' } { . (Join-Path $PSScriptRoot 'edit.ps1'); . (Join-Path $PSScriptRoot 'story.ps1') }
    'cut' { Invoke-Cut $Names }
    'speak' { Invoke-Speak $Names }
    'narrate' { Invoke-Narrate }
    'mix' { Invoke-Mix }
    'clips' { Invoke-Clips $Names }
    'start' {
        if (Get-Process Nudgeling, nudgeling-stage -ErrorAction SilentlyContinue) { throw 'Nudgeling is running already, quit it first' }
        # Always from the beginning, so that a scene looks the same next time.
        if (Test-Path $data) { Remove-Item -Recurse -Force $data }
        Push-Location (Join-Path $root 'daemon')
        try { cargo run -q --release -p nudgeling-daemon --example film_data -- $data $Screen.X $Screen.Y $Screen.Width $Screen.Height } finally { Pop-Location }
        if ($LASTEXITCODE -ne 0) { throw 'no data directory' }
        # The models as the user has set them up; the figure does not speak while it is filmed.
        Copy-Item (Join-Path $mine 'voice.toml') $data
        if (Test-Path (Join-Path $mine 'dances')) { Copy-Item -Recurse (Join-Path $mine 'dances') $data }
        Start-Process (Join-Path $program 'Nudgeling.exe') -ArgumentList '--port', $Port, '--data-dir', "`"$data`""
        $wall = Start-Process pwsh -PassThru -WindowStyle Hidden -ArgumentList '-NoProfile', '-File', "`"$PSScriptRoot\backdrop.ps1`"", "`"$PSScriptRoot\background.jpg`""
        Set-Content (Join-Path $Work 'backdrop.pid') $wall.Id
        Wait 8
        Send 'mute on'
    }
    'send' { Send ($Names -join ' ') }
    'record' {
        . (Join-Path $PSScriptRoot 'scenes.ps1')
        $before = [Film]::Pointer()
        foreach ($name in $(if ($Names) { $Names } else { $scenes.Keys })) {
            $scene = $scenes[$name]
            if (-not $scene) { throw "no scene '$name'" }
            Write-Host "$name"
            # Again if the user needed the mouse meanwhile.
            foreach ($try in 1..5) {
                Wait-Still
                try {
                    if ($scene.Before) { & $scene.Before }
                    Record $name $scene.Seconds $scene.Play ([bool]$scene.Pointer)
                    break
                } catch { [Film]::Button(4); Write-Warning "${name}: $_" }
            }
        }
        # The mouse goes back to the user's work.
        if ($lastPut) { [Film]::Put($before.X, $before.Y) }
    }
    'stop' {
        $wall = Get-Process -Id (Get-Content (Join-Path $Work 'backdrop.pid')) -ErrorAction SilentlyContinue
        if ($wall -and $wall.ProcessName -eq 'pwsh') { Stop-Process -Id $wall.Id }
        Send 'quit'
        # Only what was started here, known by its port.
        foreach ($i in 1..15) { if (-not (Get-Filmed)) { return }; Wait 1 }
        Get-Filmed | ForEach-Object { Stop-Process -Id $_.ProcessId }
    }
}
