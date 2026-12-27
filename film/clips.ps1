# Makes the clips of single functions without a desktop: the figure is the real stage, played without a window
# (`examples/clips.rs`), the windows around it are drawn (`window.html`). Nothing appears on the screen.
#   .\film\clips.ps1            all of them, or some: .\film\clips.ps1 land,door
# Each becomes docs/videos/<name>.mp4 (website), docs/videos/<name>.gif (README and documents) and a still.
param([string[]]$Names = @('land', 'stumble', 'squeeze', 'follow', 'movie', 'door'))
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$work = Join-Path $root 'dist\film\clips'
$videos = Join-Path $root 'docs\videos'; $stills = Join-Path $root 'docs\site\still'
New-Item -ItemType Directory -Force $work | Out-Null

# The title in the corner, the second of the still, and the part of the picture: width and left edge; it always reaches down to the taskbar.
$clips = @{
    land = 'Lands on the next window', 2.7, 1200, 40; stumble = 'Stumbles when you pull the window away', 2.0, 1120, 160
    squeeze = 'Gets squeezed between two windows', 2.8, 1120, 100; follow = 'Runs after a dragged window', 1.9, 1200, 50
    movie = 'Movie night with a friend', 8, 800, 150; door = 'Somebody is at the door', 5.6, 960, 320
}
function Run-FFmpeg { & ffmpeg -v error -y @args; if ($LASTEXITCODE) { throw 'ffmpeg failed' } }

# Name of the picture, what it shows, and its size without the room for the shadow.
$edge = (Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\App Paths\msedge.exe').'(default)'
$page = ([uri](Join-Path $PSScriptRoot 'window.html')).AbsoluteUri
foreach ($p in @('photos', 'photos', 620, 330), @('photos_low', 'photos', 480, 240), @('notes', 'notes', 640, 190), @('mail', 'mail', 460, 380),
    @('notes_tall', 'notes', 440, 380), @('back', 'back', 1200, 640), @('pointer', 'pointer', -48, -48)) {
    $size = "$($p[2] + 80),$($p[3] + 80)"; $png = Join-Path $work "$($p[0]).png"
    Remove-Item $png -ErrorAction Ignore
    $view = @('--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--allow-file-access-from-files', "--user-data-dir=`"$work\edge`"",
        '--force-device-scale-factor=1', '--default-background-color=00000000', "--window-size=$size", "--screenshot=`"$png`"", "`"${page}?what=$($p[1])`"")
    Start-Process $edge $view -Wait -WindowStyle Hidden
    Run-FFmpeg -i $png -vf "crop=$($p[2] + 80):$($p[3] + 80):0:0" -f rawvideo -pix_fmt rgba (Join-Path $work "$($p[0]).rgba")
}

Push-Location (Join-Path $root 'daemon')
try {
    cargo build -q --release -p nudgeling-stage --example clips
    if ($LASTEXITCODE) { throw 'cargo build failed' }
    $program = Join-Path $root 'daemon\target\release\examples\clips.exe'
    $Names | ForEach-Object -ThrottleLimit 3 -Parallel {
        & $using:program $using:work $_ "--avatars=$using:root\avatars" '--figure=snowwhite_oakheart.vrm' | Set-Content (Join-Path $using:work "$_.log")
        if ($LASTEXITCODE) { throw "recording $_ failed" }
    }
} finally { Pop-Location }

$font = "fontfile='C\:/Windows/Fonts/segoeui.ttf'"
foreach ($name in $Names) {
    $title, $still, $width, $left = $clips[$name]; $height = $width * 9 / 16
    $raw = Join-Path $work "$name.rgb"; $mp4 = Join-Path $videos "$name.mp4"
    $text = "crop=${width}:${height}:${left}:$(720 - $height),scale=960:540:flags=lanczos,drawtext=${font}:text='$title':fontsize=25:fontcolor=white:x=20:y=20:box=1:boxcolor=0x1d1638@0.8:boxborderw=12"
    Run-FFmpeg -f rawvideo -pix_fmt rgb24 -s 1280x720 -r 30 -i $raw -vf "$text,format=yuv420p" '-c:v' libx264 -preset slow -crf 23 -movflags +faststart -an $mp4
    Run-FFmpeg -i $mp4 -vf 'fps=15,scale=640:-1:flags=lanczos,split[a][b];[a]palettegen=max_colors=160:stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4:diff_mode=rectangle' -loop 0 (Join-Path $videos "$name.gif")
    Run-FFmpeg -ss $still.ToString([cultureinfo]::InvariantCulture) -i $mp4 '-frames:v' 1 -vf 'scale=800:-1:flags=lanczos' '-c:v' libwebp -quality 85 (Join-Path $stills "$name.webp")
    Remove-Item $raw
}
Get-ChildItem $videos | Where-Object BaseName -In $Names | ForEach-Object { '{0,-14} {1,6:n0} KB' -f $_.Name, ($_.Length / 1KB) }
