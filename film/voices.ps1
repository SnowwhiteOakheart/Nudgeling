# The voices for films: the speech model of the user on a port of its own, and what is needed around it.

function Run-FFmpeg { ffmpeg -nostdin -hide_banner -loglevel error -y @args; if ($LASTEXITCODE) { throw 'ffmpeg failed, see above' } }
function Get-Length([string]$File) { [double](ffprobe -v error -show_entries format=duration -of csv=p=0 $File) }
function Number([double]$Value) { $Value.ToString('0.###', [cultureinfo]::InvariantCulture) }

# A server of the voice, as the user's voice.toml has it, on a port of its own.
function Start-Voice([string]$Section, [int]$OnPort) {
    $part = ((Get-Content -Raw (Join-Path $mine 'voice.toml')) -split '(?m)^\[' | Where-Object { $_ -like "$Section]*" })
    $of = { param($key) if ($part -match "(?m)^$key\s*=\s*['`"](.*)['`"]\s*$") { $Matches[1] } }
    $say = @('--server', '--host', '127.0.0.1', '--port', $OnPort, '-m', "`"$(& $of model)`"")
    if ($Section -eq 'tts') { $say += '--backend', (& $of backend), '--codec-model', "`"$(& $of codec_model)`"", '--voice-dir', "`"$mine\voices`"" } else { $say += '-l', 'en' }
    $server = Start-Process (& $of server) -ArgumentList $say -PassThru -WindowStyle Hidden -WorkingDirectory (Join-Path $mine 'voices')
    foreach ($i in 1..120) { try { $null = Invoke-WebRequest "http://127.0.0.1:$OnPort/health" -TimeoutSec 2; return $server } catch { Start-Sleep 1 } }
    Stop-Process -Id $server.Id; throw "the $Section server does not start"
}

function Invoke-Speech([int]$Port, [string]$Text, [string]$Speaker, [string]$How, [string]$File) {
    $wish = @{ input = $Text; language = 'en'; response_format = 'wav'; stream = $false; voice = $Speaker; instructions = $How } | ConvertTo-Json
    Invoke-WebRequest "http://127.0.0.1:$Port/v1/audio/speech" -Method Post -ContentType 'application/json; charset=utf-8' -Body $wish -OutFile $File
}

function Get-Heard([int]$Port, [string]$File) {
    "$((Invoke-RestMethod "http://127.0.0.1:$Port/v1/audio/transcriptions" -Method Post -Form @{ file = Get-Item $File; language = 'en' }).text)".Trim()
}

# How many of the words were heard, 0 to 1.
function Get-Likeness([string]$Said, [string]$Heard) {
    $words = { param($text) @(($text.ToLowerInvariant() -replace "[^a-z0-9' ]", ' ') -split '\s+' | Where-Object { $_ }) }
    $wanted = & $words $Said; $left = [Collections.Generic.List[string]]@(& $words $Heard)
    $extra = [Math]::Max(0, $left.Count - $wanted.Count)
    $found = @($wanted | Where-Object { $left.Remove($_) }).Count
    [Math]::Max(0, ($found - $extra) / [Math]::Max(1, $wanted.Count))
}
