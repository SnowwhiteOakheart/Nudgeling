# Makes films on a virtual screen: nothing appears on the desktop, no second monitor, and the mouse stays free.
# The whole story, for the long film and the shorts, is one file: film/stories/<story>.toml. How: film/README.md.
#   .\film\studio.ps1 speak               the voices (only what is new or changed)
#   .\film\studio.ps1 look sit 2.5        one picture of a part, to try something
#   .\film\studio.ps1 film tour           films the parts that changed, and puts the film together
#   .\film\studio.ps1 film short-friend   the same for a short in portrait format
#   .\film\studio.ps1 film                all films of the story
[CmdletBinding()]
param(
    [Parameter(Position = 0, Mandatory)][ValidateSet('speak', 'look', 'film')][string]$Do,
    [Parameter(Position = 1)][string]$Name,
    [Parameter(Position = 2)][string]$At = '1',
    [ValidateSet('wide', 'tall')][string]$Shape = 'wide',
    [string]$Story = 'tour',
    # Music for under the voices: a file, or 'none'. Without it music/<film>.wav or music/<wide|tall>.wav in the work folder, else the own music box.
    [string]$Music,
    # So many parts are filmed at once.
    [int]$Together = 3,
    # Films and speaks again what is there already.
    [switch]$Again,
    [string]$Work = (Join-Path $PSScriptRoot "..\dist\film\$Story")
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
# From the folder of the shell, which is not always the one of the process.
$Work = $PSCmdlet.GetUnresolvedProviderPathFromPSPath($Work)
$mine = Join-Path $env:LOCALAPPDATA 'Nudgeling'
$script = Join-Path $PSScriptRoot "stories\$Story.toml"
foreach ($folder in 'voice', 'film') { New-Item -ItemType Directory -Force (Join-Path $Work $folder) | Out-Null }
. (Join-Path $PSScriptRoot 'voices.ps1')

Push-Location (Join-Path $root 'daemon')
try { cargo build -q --release -p nudgeling-studio; if ($LASTEXITCODE) { throw 'cargo build failed' } } finally { Pop-Location }
$studio = Join-Path $root 'daemon\target\release\nudgeling-studio.exe'
function Invoke-Studio { $rest = @($args | Select-Object -Skip 1 | ForEach-Object { $_ }); & $studio $args[0] $script $Work @rest; if ($LASTEXITCODE) { throw "the studio failed: $args" } }
function Get-Mark([string]$Text) { [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData([Text.Encoding]::UTF8.GetBytes($Text))) }

# Speaks every line that is new or changed, and listens to it to find mistakes.
function Invoke-Speak([string]$Film) {
    $lines = @((Invoke-Studio lines @($Film | Where-Object { $_ })) | ConvertFrom-Json) | Where-Object {
        $file = Join-Path $Work "voice\$($_.file)"; $mark = "$file.txt"; $text = "$($_.voice)|$($_.how)|$($_.text)"
        $Again -or -not (Test-Path $file) -or -not (Test-Path $mark) -or (Get-Content -Raw $mark) -cne $text
    }
    if (-not $lines) { return }
    $tts = Start-Voice 'tts' 49831
    try {
        $stt = Start-Voice 'stt' 49832
        try {
            foreach ($line in $lines) {
                $file = Join-Path $Work "voice\$($line.file)"
                $best = $null
                # The voice sometimes swallows a word: up to four takes, the best one stays.
                foreach ($take in 1..4) {
                    $raw = "$file.$take.wav"
                    Invoke-Speech 49831 $line.text $line.voice $line.how $raw
                    $heard = Get-Heard 49832 $raw
                    $share = Get-Likeness $line.text $heard
                    # Sighs and long pauses do not show in the words, but in the time it takes.
                    if ($line.text.Length / (Get-Length $raw) -lt 7) { $share -= 0.3 }
                    if (-not $best -or $share -gt $best.Share) { $best = @{ Share = $share; Raw = $raw; Heard = $heard } }
                    if ($share -ge 0.95) { break }
                }
                # Without the silence around it, and all equally loud.
                Run-FFmpeg -i $best.Raw -af 'silenceremove=start_periods=1:start_threshold=-45dB,areverse,silenceremove=start_periods=1:start_threshold=-45dB,areverse,loudnorm=I=-17:TP=-2:LRA=7,aresample=48000' -ac 1 '-c:a' pcm_s16le $file
                Remove-Item "$file.?.wav"
                Set-Content -NoNewline -LiteralPath "$file.txt" -Value "$($line.voice)|$($line.how)|$($line.text)"
                Write-Host ('{0,-18} {1,4:p0}  {2}' -f $line.file, $best.Share, $best.Heard)
            }
        } finally { Stop-Process -Id $stt.Id }
    } finally { Stop-Process -Id $tts.Id }
}

function Invoke-Film([string]$Film) {
    $names = @(Invoke-Studio names $Film); $shape = $names[0]; $names = $names | Select-Object -Skip 1
    # A part is filmed again when its text in the story, its voices or the studio changed.
    $texts = @{}; $common = ''
    foreach ($piece in (Get-Content -Raw $script) -split '(?m)^\[\[part\]\]\r?$') {
        if ($piece -match '(?m)^name = "([^"]+)"' -and $piece -notmatch '(?m)^\[\[cast\]\]') { $texts[$Matches[1]] = $piece } else { $common = ($piece -split '(?m)^\[film')[0] }
    }
    $made = (Get-FileHash $studio).Hash + (Get-FileHash (Join-Path $PSScriptRoot 'window.html')).Hash + $common
    $todo = foreach ($name in $names) {
        $voices = Get-ChildItem (Join-Path $Work 'voice') -Filter "${name}_?.wav" | Get-FileHash | ForEach-Object Hash
        $mark = Get-Mark "$made$($texts[$name])$voices"; $sign = Join-Path $Work "$shape\$name.txt"
        if ($Again -or -not (Test-Path (Join-Path $Work "$shape\$name.wav")) -or -not (Test-Path $sign) -or (Get-Content -Raw $sign) -ne $mark) { @{ Name = $name; Sign = $sign; Mark = $mark } }
    }
    $failed = $todo | ForEach-Object -ThrottleLimit $Together -Parallel {
        $out = & $using:studio shoot $using:script $using:Work $using:shape $_.Name 2>&1
        if ($LASTEXITCODE) { "$($_.Name): $out" } else { Set-Content -NoNewline -LiteralPath $_.Sign -Value $_.Mark; Write-Host $out }
    }
    if ($failed) { throw ($failed -join "`n") }
    Invoke-Studio words $Film
    $out = Join-Path $Work 'film'; $list = @(Get-Content (Join-Path $out "$Film.parts.txt"))
    foreach ($kind in 'mp4', 'wav') { Set-Content (Join-Path $out "$Film.$kind.txt") ($list | ForEach-Object { "file '../$shape/$_.$kind'" }) }
    $tune = switch ($Music) { '' { @("$Work\music\$Film.wav", "$Work\music\$shape.wav", "$out\$Film.music.wav") | Where-Object { Test-Path $_ } | Select-Object -First 1 } 'none' { $null } default { (Resolve-Path $Music).Path } }
    $length = ($list | ForEach-Object { Get-Length (Join-Path $Work "$shape\$_.wav") } | Measure-Object -Sum).Sum
    $mp4 = Join-Path $out "$Film.mp4"
    $in = @('-f', 'concat', '-safe', '0', '-i', "$Film.mp4.txt", '-f', 'concat', '-safe', '0', '-i', "$Film.wav.txt")
    if ($tune) {
        # A piece shorter than the film is repeated; the end of it fades into its next beginning.
        $times = [Math]::Max(1, [Math]::Ceiling($length / [Math]::Max(1, (Get-Length $tune) - 2)))
        $in += @('-i', $tune) * $times
        $joined = ''; $last = '2'
        for ($i = 1; $i -lt $times; $i++) { $joined += "[$last][$($i + 2)]acrossfade=d=2[t$i];"; $last = "t$i" }
        $joined += "[$last]anull[tune];"
    }
    # The music makes room for the voices.
    $sound = if ($tune) {
        "[1]asplit[v][key];$joined[tune]aresample=48000,loudnorm=I=-27:TP=-6,aresample=48000,afade=t=in:d=1.5,afade=t=out:st=$(Number ($length - 2.5)):d=2.5[m];" +
        '[m][key]sidechaincompress=threshold=0.03:ratio=5:attack=60:release=700[low];[v]pan=stereo|c0=c0|c1=c0[s];[s][low]amix=inputs=2:normalize=0:duration=first,alimiter=limit=0.89:level=0[a]'
    } else { '[1]pan=stereo|c0=c0|c1=c0,alimiter=limit=0.89:level=0[a]' }
    # From its folder, because the filter for texts does not like the colon of a drive.
    Push-Location $out
    try { Run-FFmpeg @in -filter_complex "[0]ass=$Film.ass[p];$sound" -map '[p]' -map '[a]' -t (Number $length) '-c:v' libx264 -preset slow -crf 21 -pix_fmt yuv420p '-c:a' aac '-b:a' 160k -movflags +faststart $mp4 } finally { Pop-Location }
    '{0}  {1:n1} s  {2:n1} MB' -f $mp4, (Get-Length $mp4), ((Get-Item $mp4).Length / 1MB)
}

Invoke-Studio props 2>$null
switch ($Do) {
    'speak' { Invoke-Speak $Name }
    'look' { Invoke-Studio shoot $Shape $Name $At }
    'film' {
        $films = if ($Name) { @($Name) } else { @(Select-String -Path $script -Pattern '^\[film\.([\w-]+)\]' | ForEach-Object { $_.Matches[0].Groups[1].Value }) }
        foreach ($film in $films) { Invoke-Speak $film; Invoke-Film $film }
    }
}
