# From the recorded scenes to the film: voice, cut, the figure that speaks, sound
# and subtitles. film.ps1 loads it; what is in the film is in story.ps1.

$voiceDir = Join-Path $Work 'voice'; $cutDir = Join-Path $Work 'cut'
$font = "fontfile='C\:/Windows/Fonts/seguisb.ttf'"
$video = '-r', '30', '-c:v', 'libx264', '-preset', 'veryfast', '-crf', '14', '-pix_fmt', 'yuv420p', '-an'
$settle = 1.5 # the figure that speaks starts so much earlier, to stand still

function Run-FFmpeg { ffmpeg -nostdin -hide_banner -loglevel error -y @args; if ($LASTEXITCODE) { throw 'ffmpeg failed, see above' } }
function Get-Length([string]$File) { [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $File) }
function Number([double]$Value) { $Value.ToString('0.###', [cultureinfo]::InvariantCulture) }

# How long a picture stands.
function Get-Seconds($Part) {
    if ($Part.Seconds) { return $Part.Seconds }
    ($Part.Cuts | ForEach-Object { $_[2] / $(if ($_.Count -gt 3) { $_[3] } else { 1 }) } | Measure-Object -Sum).Sum
}
# When it starts to speak in it.
function Get-Offset($Part) { if ($Part.After) { $Part.After } else { 0.4 } }

# A server of the voice, as the user's voice.toml has it, on a port of its own.
function Start-Voice([string]$Section, [int]$OnPort) {
    $part = ((Get-Content -Raw (Join-Path $mine 'voice.toml')) -split '(?m)^\[' | Where-Object { $_ -like "$Section]*" })
    $of = { param($key) if ($part -match "(?m)^$key\s*=\s*['`"](.*)['`"]\s*$") { $Matches[1] } }
    $say = @('--server', '--host', '127.0.0.1', '--port', $OnPort, '-m', "`"$(& $of model)`"")
    if ($Section -eq 'tts') { $say += '--backend', (& $of backend), '--codec-model', "`"$(& $of codec_model)`"", '--voice-dir', "`"$mine\voices`"" } else { $say += '-l', 'en' }
    $server = Start-Process (& $of server) -ArgumentList $say -PassThru -WindowStyle Hidden -WorkingDirectory (Join-Path $mine 'voices')
    foreach ($i in 1..120) { try { $null = Invoke-WebRequest "http://127.0.0.1:$OnPort/health" -TimeoutSec 2; return $server } catch { Wait 1 } }
    Stop-Process -Id $server.Id; throw "the $Section server does not start"
}

# Speaks the texts of these parts, and listens to them to find mistakes.
function Invoke-Speak([string[]]$Names) {
    $tts = Start-Voice 'tts' 49831
    try {
        $stt = Start-Voice 'stt' 49832
        try {
            foreach ($part in $story | Where-Object { -not $Names -or $_.Name -in $Names }) {
                $file = Join-Path $voiceDir "$($part.Name).wav"; $text = $part.Say -join ' '
                $wish = @{ input = $text; language = 'en'; response_format = 'wav'; stream = $false; voice = $Voice; instructions = $part.How } | ConvertTo-Json
                Invoke-WebRequest 'http://127.0.0.1:49831/v1/audio/speech' -Method Post -ContentType 'application/json; charset=utf-8' -Body $wish -OutFile $file
                $heard = (Invoke-RestMethod 'http://127.0.0.1:49832/v1/audio/transcriptions' -Method Post -Form @{ file = Get-Item $file; language = 'en' }).text
                $length = Get-Length $file; $room = (Get-Seconds $part) - (Get-Offset $part)
                Write-Host ('{0,-11} {1,5:n1} s of {2,5:n1} {3} | {4}' -f $part.Name, $length, $room, $(if ($length -gt $room - 0.2) { 'TOO LONG' } else { '' }), "$heard".Trim())
            }
        } finally { Stop-Process -Id $stt.Id }
    } finally { Stop-Process -Id $tts.Id }
}

# Cuts the pictures to size and writes the line at the top.
function Invoke-Cut([string[]]$Names) {
    foreach ($part in $story + $extra | Where-Object { -not $Names -or $_.Name -in $Names }) {
        $out = Join-Path $cutDir "$($part.Name).mp4"; $seconds = Get-Seconds $part
        if (-not $part.Cuts) {
            # A card with the logo.
            $lines = ($part.Card | ForEach-Object { "drawtext=${font}:text='$($_[0])':fontsize=$($_[1]):fontcolor=$($_[2]):x=(w-tw)/2:y=$($_[3])" }) -join ','
            Run-FFmpeg -f lavfi -i "color=0x1d1638:s=1920x1080:r=30:d=$(Number $seconds)" -loop 1 -t (Number $seconds) -i (Join-Path $root 'daemon\assets\nudgeling.png') -filter_complex "[1]scale=360:-1,format=rgba[l];[0][l]overlay=(W-w)/2:220,$lines,fade=t=in:d=0.3,fade=t=out:st=$(Number ($seconds - 0.3)):d=0.3,format=yuv420p" @video $out
            continue
        }
        $in = @(); $filter = @(); $i = 0
        foreach ($cut in $part.Cuts) {
            $in += '-ss', (Number $cut[1]), '-t', (Number $cut[2]), '-i', (Join-Path $Work "raw\$($cut[0]).mp4")
            $speed = if ($cut.Count -gt 3) { $cut[3] } else { 1 }
            $view = if ($cut.Count -gt 4) { $cut[4] } else { $part.View }
            # What is in the taskbar is nobody's business.
            $filter += "[$i]split[a$i][b$i];[b$i]crop=1920:48:0:1032,gblur=sigma=22:steps=3[c$i];[a$i][c$i]overlay=0:1032,crop=$view,scale=1920:1080:flags=lanczos,setsar=1,setpts=(PTS-STARTPTS)/$(Number $speed),fps=30[v$i]"
            $i++
        }
        $title = $part.Title -replace "'", ([char]0x2019) -replace ',', '\,'
        $filter += ((0..($i - 1) | ForEach-Object { "[v$_]" }) -join '') + "concat=n=${i}:v=1:a=0,drawtext=${font}:text='$title':fontsize=46:fontcolor=white:x=36:y=36:box=1:boxcolor=0x1d1638@0.8:boxborderw=18[v]"
        Run-FFmpeg @in -filter_complex ($filter -join ';') -map '[v]' @video $out
    }
    Write-Host ('{0:n1} s in all' -f ($story | ForEach-Object { Get-Seconds $_ } | Measure-Object -Sum).Sum)
}

# When what starts: used by the voice, the figure and the subtitles.
function Get-Plan {
    $at = 0.0
    foreach ($part in $story) {
        $length = Get-Length (Join-Path $cutDir "$($part.Name).mp4")
        $sound = Join-Path $voiceDir "$($part.Name).wav"
        [pscustomobject]@{ Part = $part; At = $at; Seconds = $length; Speaks = $at + (Get-Offset $part); Sound = $sound; Spoken = Get-Length $sound }
        $at += $length
    }
}

# The figure that speaks, on nothing, as raw pictures.
function Invoke-Narrate {
    $plan = Get-Plan; $total = $plan[-1].At + $plan[-1].Seconds
    $user = @{ type = 'look_at'; target = @{ kind = 'user' } }; $there = @{ type = 'look_at'; target = @{ kind = 'screen'; point = @{ x = 1200; y = 1350 } } }
    $told = [Collections.Generic.List[object]]::new()
    $told.Add(@(0, @{ type = 'stage_settings'; ragdoll_falls = $false; nudges_windows = $false; microphone = $false; remembers_talks = $false; quiet_hours = @{ from = 0; to = 0 }; volume = 100; figure_size = 250; barge_in = $false; needs_name = $false; accessories = @() }))
    $told.Add(@(0.1, @{ type = 'move_avatar'; action_id = 1; speed_px_per_s = 0.0; target = @{ x = 255; y = 2300 }; locomotion = 'teleport' }))
    # Wings would hide the film.
    $told.Add(@(0.15, @{ type = 'switch_garment'; id = 'part:snowwhite wings'; on = $false }))
    $lines = foreach ($p in $plan) {
        $a = $settle + $p.At; $speaks = $settle + $p.Speaks
        $told.Add(@(($speaks - 0.15), $user)); $told.Add(@(($speaks + $p.Spoken + 0.2), $there))
        $told.Add(@(($a + 0.1), @{ type = 'set_expression'; expression = $(if ($p.Part.Face) { $p.Part.Face } else { 'happy' }); weight = 0.4; fade_ms = 300 }))
        for ($i = 0; $i -lt $p.Part.Does.Count; $i += 2) { $told.Add(@(($a + $p.Part.Does[$i]), @{ type = 'play_gesture'; gesture = $p.Part.Does[$i + 1] })) }
        $pcm = [IO.Path]::ChangeExtension($p.Sound, 'pcm'); Run-FFmpeg -i $p.Sound -f s16le -ac 1 -ar 24000 $pcm
        @{ at = $speaks; text = ($p.Part.Say -join ' '); sound = $pcm; rate = 24000 }
    }
    @{ seconds = $total + $settle; messages = $told; lines = @($lines) } | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $Work 'narrate.json')
    Push-Location (Join-Path $root 'daemon')
    try { cargo run -q --release -p nudgeling-stage --example narrate -- (Join-Path $Work 'narrate.json') (Join-Path $Work 'narrate.rgba') "--model=$program\avatars\snowwhite_oakheart.vrm" 2>&1 | Out-File (Join-Path $Work 'narrate.log') } finally { Pop-Location }
    if ($LASTEXITCODE) { throw 'narrate failed, see narrate.log' }
}

# Everything together.
function Invoke-Mix {
    $plan = Get-Plan; $total = $plan[-1].At + $plan[-1].Seconds; $n = $plan.Count
    $in = @(); $filter = @()
    foreach ($p in $plan) { $in += '-i', (Join-Path $cutDir "$($p.Part.Name).mp4") }
    $filter += ((0..($n - 1) | ForEach-Object { "[$_]" }) -join '') + "concat=n=${n}:v=1:a=0[bg]"
    $in += '-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', '760x480', '-r', '30', '-ss', (Number $settle), '-i', (Join-Path $Work 'narrate.rgba')
    # It comes up from below, and is away while a scene needs the place.
    $out = @(); $shown = $false
    foreach ($p in $plan) {
        $wants = -not $p.Part.Alone
        if ($wants -ne $shown) { $out += , @($p.At, $wants); $shown = $wants }
    }
    $y = '1'
    foreach ($o in $out) {
        $s = Number ($o[0] + $(if ($o[1]) { 0.15 } else { -0.5 })); $e = "min(max((t-$s)/0.45,0),1)"
        $y = if ($o[1]) { "if(gte(t,$s),pow(1-$e,3),$y)" } else { "if(gte(t,$s),pow($e,3),$y)" }
    }
    $filter += "[bg][$n]overlay=x=0:y='600+480*($y)':alpha=premultiplied:format=yuv420:eval=frame[v]"
    $j = 0
    foreach ($p in $plan) {
        $in += '-i', $p.Sound
        $filter += "[$($n + 1 + $j)]aresample=48000,loudnorm=I=-17:TP=-2:LRA=7,aresample=48000,adelay=$([int]($p.Speaks * 1000)):all=1[a$j]"; $j++
    }
    $filter += ((0..($n - 1) | ForEach-Object { "[a$_]" }) -join '') + "amix=inputs=${n}:normalize=0:duration=longest,alimiter=limit=0.89:level=0,apad=whole_dur=$(Number $total),pan=stereo|c0=c0|c1=c0[a]"
    $graph = Join-Path $Work 'mix.txt'; Set-Content $graph ($filter -join ";`n")
    Run-FFmpeg @in -/filter_complex $graph -map '[v]' -map '[a]' -t (Number $total) '-c:v' libx264 -preset slower -crf 26 -pix_fmt yuv420p '-c:a' aac '-b:a' 128k -movflags +faststart (Join-Path $Work 'nudgeling-demo.mp4')
    Write-Subtitles $plan
}

function Stamp([double]$Seconds) { [TimeSpan]::FromSeconds($Seconds).ToString('hh\:mm\:ss\.fff') }
# A part of the subtitle stands as long as its share of the letters that are spoken.
function Write-Subtitles($Plan) {
    foreach ($language in 'Say', 'De') {
        $rows = @('WEBVTT', '')
        foreach ($p in $Plan) {
            $letters = ($p.Part.Say -join '').Length; $at = $p.Speaks - 0.05
            for ($i = 0; $i -lt $p.Part.Say.Count; $i++) {
                $end = $at + ($p.Spoken + 0.1) * $p.Part.Say[$i].Length / $letters
                $rows += "$(Stamp $at) --> $(Stamp $end)", $p.Part[$language][$i], ''; $at = $end
            }
        }
        $code = if ($language -eq 'De') { 'de' } else { 'en' }
        [IO.File]::WriteAllText((Join-Path $Work "demo.$code.vtt"), ($rows -join "`n"))
    }
}

# The short clips and stills for the README and the website, out of the pictures
# of the film. The name of the file, the part of the story and the second of its still.
$clips = [ordered]@{
    push = 'push', 5.4; sit = 'sit', 3.5; title = 'title', 5; ride = 'ride', 1.6; rope = 'rope', 5.2; peek = 'peek', 2.4; corner = 'corner', 4
    pet = 'pet', 3.2; wave = 'wave', 2.6; firefly = 'firefly', 3.2; feed = 'feed', 1.5; rps = 'rps', 2.4; charades = 'charades', 1.5; fish = 'fish', 2
    laptop = 'laptop', 3.6; dance = 'dance', 2.2; friend = 'friend', 7.4; chat = 'chat', 6.5; wheel = 'wheel', 3; weather = 'weather', 2.4
    wings = 'wardrobe', 4.4; size = 'size', 8; figure = 'acrobatics', 1.6
}
function Invoke-Clips([string[]]$Names) {
    $videos = Join-Path $root 'docs\videos'; $stills = Join-Path $root 'docs\site\still'
    foreach ($name in $clips.Keys | Where-Object { -not $Names -or $_ -in $Names }) {
        $from = Join-Path $cutDir "$($clips[$name][0]).mp4"
        Run-FFmpeg -i $from -vf 'fps=15,scale=800:-1:flags=lanczos' '-c:v' libwebp_anim -loop 0 -quality 62 -compression_level 6 (Join-Path $videos "$name.webp")
        Run-FFmpeg -ss (Number $clips[$name][1]) -i $from '-frames:v' 1 -vf 'scale=800:-1:flags=lanczos' '-c:v' libwebp -quality 85 (Join-Path $stills "$name.webp")
    }
    if ($Names) { return }
    # Pictures of the menu, the settings, and the smallest and the biggest figure.
    $images = Join-Path $root 'docs\images'
    foreach ($shot in @('menu', 'feed', 4.9, '700:400:980:640'), @('settings', 'size', 7.2, '700:440:980:600'), @('size-small', 'size', 10.5, '680:720:980:320'), @('size-big', 'size', 19.5, '680:720:980:320')) {
        Run-FFmpeg -ss (Number $shot[2]) -i (Join-Path $Work "raw\$($shot[1]).mp4") '-frames:v' 1 -vf "crop=$($shot[3])" (Join-Path $images "$($shot[0]).png")
    }
}
