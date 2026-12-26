# The scenes of the film: what is told to the figure and what the mouse does.
# On the monitor: the browser with the website on the lower right, the Snipping
# Tool with the banner above it. Coordinates are those of the monitor.
$picture = 'Snipping Tool'
$browser = 'Google Chrome'

function At([double]$X, [double]$Y) { ($Screen.X + $X), ($Screen.Y + $Y) }
function Go([double]$X, [double]$Y, [double]$Seconds = 0.8) { $p = At $X $Y; Move-Pointer $p[0] $p[1] $Seconds }
# The window at the place where the film wants it.
function Put-Window([string]$Title, [int]$X, [int]$Y) {
    $w = Get-Window $Title
    [Film]::Place($w.Handle, $Screen.X + $X, $Screen.Y + $Y, $w.Rect.Rt - $w.Rect.L, $w.Rect.B - $w.Rect.T, $true)
}
function Set-Windows { Put-Window $browser 906 473; Put-Window $picture 1354 79 }
# The website from the top, so many notches down.
function Set-Page([int]$Notches) {
    # A click beside the text, so that nothing in it is marked.
    $p = At 928 900
    Go 928 900 0.1; if ([Film]::At($p[0], $p[1]) -eq (Get-Window $browser).Process) { Click }
    Go 1200 800 0.1; Scroll 60; Wait 0.5; if ($Notches) { Scroll (-$Notches); Wait 0.5 }
}
# Where it stands: the middle of its window, which is as wide as its wings.
function Where-Is { ((Get-Figure | Where-Object Title -eq 'Nudgeling' | Select-Object -First 1).X) - $Screen.X }
# Calls it to the pointer.
function Stand-At([double]$X) {
    # A walk ends what it is busy with.
    if ($busy) { $script:busy = $false; Go ($X - 300) 1000 0.3; Send 'say come here'; Wait 9 }
    if ([Math]::Abs((Where-Is) - $X) -lt 60) { Send 'stand'; Send 'gesture face_user'; Wait 2; Go 700 880 0.1; return }
    Send 'stand'
    foreach ($try in 1..3) {
        Go $X 1000 0.3; Send 'say come here'
        foreach ($i in 1..16) { Wait 0.5; if ([Math]::Abs((Where-Is) - $X) -lt 60) { break } }
        if ([Math]::Abs((Where-Is) - $X) -lt 60) { break }
    }
    # Until it has said what it had to say.
    Go 700 880 0.1; Wait 7; Send 'gesture face_user'; Wait 2
    Write-Host "  stands at $(Where-Is)"
}
$busy = $true
$quiet = 30 # a part of the website without pictures
# Beside the browser's text, seen from close up.
$near = { Set-Windows; Set-Page $quiet; Stand-At 1390; Close-Menu }

# Puts the menu away if one is still open: a right click opens and closes it.
function Close-Menu {
    foreach ($try in 1..4) {
        $x = Where-Is; Go ($x - 235) 760 0.2; Wait 0.4; $p = At ($x - 235) 760
        if ([Film]::At($p[0], $p[1]) -notin @(Get-FigureIds)) { break }
        Go $x 850 0.2; Click-Figure right; Wait 0.8
    }
    Go 700 880 0.1; Wait 0.5
}
# A place in its menu, counted from the middle of the figure; with a click there.
function Pick([double]$X, [double]$Y, [double]$Seconds = 0.7) { Go ($at + $X) $Y $Seconds; Wait 0.15; Click-Figure }
# Opens the menu, and the whole of it.
function Open-Menu([switch]$All) {
    $script:at = Where-Is
    Go $at 850 0.7; Wait 0.1; Click-Figure right; Wait 0.9
    if ($All) { Pick -135 787; Wait 0.6 }
}

$scenes = [ordered]@{
    push = @{ Seconds = 14; Before = { Set-Windows; Set-Page 0; Wait 1 }; Play = { Wait 0.3; Send "push left 460 2600 $picture" } }
    title = @{ Seconds = 12; Pointer = $true; Before = { Put-Window $picture 1354 -330; Set-Page 0; Stand-At 800; Go 1150 380 }; Play = {
        Go 1420 492 1; Wait 0.2; Click; Wait 0.6; Go 1250 380 1.2 } }
    ride = @{ Seconds = 9; Pointer = $true; Before = { Go 1700 492 0.5 }; Play = {
        Go 1700 492 0.4; [Film]::Button(2); Wait 0.1; Go 1480 600 1.4; Wait 0.2; Go 1300 480 1.2; Wait 0.2; Go 1700 492 1.4; [Film]::Button(4) } }
    sit = @{ Seconds = 13; Before = { Set-Windows; Set-Page 0; Stand-At 1050; Close-Menu }; Play = { Wait 0.3; Send "sit $browser" } }
    belly = @{ Seconds = 12; Before = { Set-Windows }; Play = { Wait 0.3; Send 'rest belly' } }
    rope = @{ Seconds = 24; Play = { Wait 0.3; Send 'explore rope' } }
    peek = @{ Seconds = 16; Before = { Set-Windows; Set-Page 0; Wait 1 }; Play = { Wait 0.3; Send 'peek' } }
    corner = @{ Seconds = 14; Play = { Wait 0.3; Send 'corner' } }
    # Close up.
    pet = @{ Seconds = 9; Pointer = $true; Before = $near; Play = {
        $x = Where-Is; Go $x 745 0.8; Move-Along 5.5 { param($t) At ($x + 22 * [Math]::Sin($t * 5)) (748 + 5 * [Math]::Sin($t * 2.3)) }; Go ($x - 260) 700 0.7 } }
    wave = @{ Seconds = 12; Pointer = $true; Before = $near; Play = {
        $x = Where-Is; Go ($x - 90) 790 0.7; Move-Along 1.6 { param($t) At ($x - 90 * [Math]::Cos($t * 13)) 790 }
        Go ($x - 420) 860 0.6; Move-Along 6 { param($t) At ($x - 420 + 330 * [Math]::Sin($t * 1.1)) (860 + 40 * [Math]::Sin($t * 3)) } } }
    firefly = @{ Seconds = 20; Pointer = $true; Before = $near; Play = {
        $x = Where-Is; Go ($x - 420) 700 0.4; $script:busy = $true; Send 'say catch the firefly'; Wait 0.3
        Move-Along 17 { param($t) At ($x - 190 - 330 * [Math]::Cos($t * 0.8)) (760 + 70 * [Math]::Sin($t * 1.7)) } } }
    dance = @{ Seconds = 14; Before = $near; Play = { Wait 0.3; $script:busy = $true; Send 'say dance for me' } }
    laptop = @{ Seconds = 12; Before = $near; Play = { Wait 0.3; $script:busy = $true; Send 'say get your laptop' } }
    tea = @{ Seconds = 14; Before = $near; Play = { Wait 0.3; $script:busy = $true; Send 'say do you want to have tea' } }
    fish = @{ Seconds = 24; Before = { & $near }; Play = { Wait 0.3; $script:busy = $true; Send 'say go fishing' } }
    wings = @{ Seconds = 14; Before = $near; Play = { Wait 0.3; Send 'say take off your wings'; Wait 6; Send 'say put your wings back on' } }
    weather = @{ Seconds = 20; Before = $near; Play = { Wait 0.3; Send 'gesture shelter'; Wait 7; Send 'gesture fan'; Wait 6; Send 'gesture shiver' } }
    note = @{ Seconds = 14; Before = $near; Play = { Send 'alarm 3s Time for a cup of tea!' } }
    wheel = @{ Seconds = 10; Pointer = $true; Before = $near; Play = {
        $x = Where-Is; Go $x 850 0.8; Wait 0.2; Click-Figure middle; Wait 0.9
        Move-Along 4 { param($t) $a = -1.57 + $t * 1.5; At ($x + 134 * [Math]::Cos($a)) (850 + 134 * [Math]::Sin($a)) } } }
    # In its menu.
    chat = @{ Seconds = 26; Pointer = $true; Before = $near; Play = {
        Open-Menu; Pick -235 748; Wait 0.3; Write-Menu 'What do you like most about living on my desktop?'; Wait 0.4; [Film]::Key(13); Wait 0.3; Go ($at - 520) 900 1 } }
    feed = @{ Seconds = 14; Pointer = $true; Before = $near; Play = { Open-Menu -All; Pick -251 908; Wait 0.4; Go ($at - 520) 900 0.8 } }
    rps = @{ Seconds = 24; Pointer = $true; Before = $near; Play = { Open-Menu -All; Pick -250 1018; Wait 0.6; Go ($at - 250) 900 0.2; Scroll -30; Wait 0.5; Pick -223 812; Wait 3.5; Pick -164 849 1; Wait 0.5; Go ($at - 420) 900 0.8 } }
    charades = @{ Seconds = 30; Pointer = $true; Before = $near; Play = { Open-Menu -All; Pick -250 1018; Wait 0.6; Go ($at - 250) 900 0.2; Scroll -30; Wait 0.5; Pick -284 928; Wait 0.6; Go ($at - 420) 900 0.6; Wait 8
        Pick -173 810 1; Wait 0.4; Go ($at - 420) 900 0.6; Wait 6; Pick -127 899 0.8 } }
    wardrobe = @{ Seconds = 16; Pointer = $true; Before = $near; Play = {
        Open-Menu -All; Pick -316 1054; Wait 0.6; Pick -231 896; Wait 0.8; Pick -112 961; Wait 3; Pick -112 961 0.2; Wait 1.5; Go ($at - 420) 900 0.8 } }
    # The slider from one end to the other. Then film.ps1 stop and start as well.
    size = @{ Seconds = 22; Pointer = $true; Before = $near; Play = {
        Open-Menu -All; Pick -316 1054; Wait 0.6; Go ($at - 231) 900 0.3; Scroll -5; Wait 0.6
        Go ($at - 243) 924 0.5; Click-Figure -Hold; Wait 0.1; Go ($at - 350) 924 1.2; [Film]::Button(4); Wait 3
        # The menu follows the small figure.
        Go ($at - 310) 924 0.4; Wait 0.2; Click-Figure -Hold; Wait 0.1; Go ($at - 60) 924 1.6; [Film]::Button(4); Wait 1; Go ($at - 480) 940 1 } }
    sulk = @{ Seconds = 14; Before = $near; Play = { Wait 0.3; Send 'say you are stupid'; Wait 5; Send "say i'm sorry" } }
    friend = @{ Seconds = 60; Pointer = $true; Before = $near; Play = { Open-Menu -All; Pick -250 1018; Wait 0.6; Go ($at - 250) 900 0.2; Scroll -30; Wait 0.5; Pick -161 928; Wait 0.6; Go ($at - 520) 900 0.6 } }
    # Another figure, in trousers, shows what a skirt better does not. The menu
    # is elsewhere with it, so these two come last: then film.ps1 stop and start.
    figure = @{ Seconds = 14; Pointer = $true; Before = $near; Play = { Open-Menu -All; Pick -316 1054; Wait 0.6; Pick -231 765; Wait 1; Go ($at - 231) 877 0.5; Wait 0.5; Go ($at - 231) 813 0.5; Click-Figure; Wait 0.6; Go ($at - 520) 900 0.6 } }
    acrobatics = @{ Seconds = 26; Before = $near; Play = { Wait 0.3; Send 'gesture backflip'; Wait 5; Send 'gesture cartwheel'; Wait 6; Send 'gesture handstand_side' } }
}
