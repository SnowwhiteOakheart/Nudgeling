# Makes clips out of the long film of the studio, once `.\film\studio.ps1 film tour` has filmed its parts.
#   .\film\film-clips.ps1            all of them, or some: .\film\film-clips.ps1 fish,cards
# Each becomes docs/videos/<name>.webp (website, README and documents) and a still.
param([string[]]$Names = @('push', 'shoved', 'dance', 'near', 'tickle', 'feed', 'fish', 'cards'))
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$parts = Join-Path $root 'dist\film\tour\wide'

# The title in the corner, the second of the still, the part of the picture (width, left and upper edge),
# and which seconds of which parts of the film: name, from, to.
$clips = @{
    push = 'Moves your windows', 2.5, 1600, 200, 180, @(, @('push', 0, 7))
    shoved = 'Gives way to your windows', 2.5, 1600, 160, 180, @(, @('shoved', 0, 6.5))
    dance = 'Dances to your music', 4.5, 1344, 130, 310, @(, @('dance', 0, 9))
    near = 'Comes really close', 6.5, 1536, 200, 130, @(, @('near', 1.5, 8.5))
    tickle = 'Knows where you touch her', 2.6, 1152, 390, 395, @(, @('tickle', 0.4, 6.5))
    feed = 'Eats bite by bite', 2.2, 1200, 360, 215, @(, @('feed', 0.6, 11))
    fish = 'Goes fishing', 9, 1536, 110, 150, @(, @('fish', 2, 13.6))
    cards = 'Plays cards with you', 12, 1344, 310, 324, @(@('cards', 0, 7), @('cards-friend', 3, 12.8))
}
function Run-FFmpeg { & ffmpeg -v error -y @args; if ($LASTEXITCODE) { throw 'ffmpeg failed' } }

$font = "fontfile='C\:/Windows/Fonts/segoeui.ttf'"
foreach ($name in $Names) {
    $title, $still, $width, $left, $top, $cuts = $clips[$name]
    $in = @(); $join = ''
    foreach ($cut in $cuts) {
        $in += '-ss', "$($cut[1])", '-to', $cut[2].ToString([cultureinfo]::InvariantCulture), '-i', (Join-Path $parts "$($cut[0]).mp4")
        $join += "[$($in.Count / 6 - 1):v]"
    }
    $view = "${join}concat=n=$($cuts.Count):v=1:a=0,crop=${width}:$($width * 9 / 16):${left}:${top},scale=800:450:flags=lanczos," +
        "drawtext=${font}:text='$title':fontsize=21:fontcolor=white:x=17:y=17:box=1:boxcolor=0x1d1638@0.8:boxborderw=10"
    $webp = Join-Path $root "docs\videos\$name.webp"
    Run-FFmpeg @in -filter_complex "$view,fps=15" '-c:v' libwebp_anim -loop 0 -quality 62 -compression_level 6 -an $webp
    Run-FFmpeg @in -filter_complex "$view,trim=start=$($still.ToString([cultureinfo]::InvariantCulture))" '-frames:v' 1 '-c:v' libwebp -quality 85 (Join-Path $root "docs\site\still\$name.webp")
    '{0,-12} {1,6:n0} KB' -f $name, ((Get-Item $webp).Length / 1KB)
}
