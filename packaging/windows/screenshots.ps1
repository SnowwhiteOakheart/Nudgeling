# Takes the pictures for the page in the Microsoft Store out of the demo video: 1920 x 1080, as the Store wants them.
# Needs ffmpeg. The captions are in docs/store/LISTING.md, in the same order. After a new film the times have to be looked up again.
param([string]$Out = (Join-Path $PSScriptRoot '..\..\dist\msix\screenshots'))
$ErrorActionPreference = 'Stop'
$film = Join-Path $PSScriptRoot '..\..\docs\videos\nudgeling-demo.mp4'
# Seconds.
$pictures = [ordered]@{
    '1-pushes-a-window' = 11.5
    '2-rides-along'     = 27.5
    '3-asks-first'      = 195.5
    '4-movie-night'     = 131.5
    '5-reminders'       = 371.5
    '6-memories'        = 179.5
    '7-works-along'     = 347.5
    '8-goes-fishing'    = 339.5
}
New-Item -ItemType Directory -Force $Out | Out-Null
foreach ($name in $pictures.Keys) {
    ffmpeg -v error -y -ss $pictures[$name].ToString([cultureinfo]::InvariantCulture) -i $film -frames:v 1 (Join-Path $Out "$name.png")
    if ($LASTEXITCODE -ne 0) { throw "$name failed" }
}
Write-Host "Done: $((Resolve-Path $Out).Path)"
