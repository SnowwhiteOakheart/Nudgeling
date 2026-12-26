# What the scenes of the film are made of: the running program, the mouse and the
# recording. film.ps1 loads it.

Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Film {
    [StructLayout(LayoutKind.Sequential)] public struct P { public int X, Y; }
    [StructLayout(LayoutKind.Sequential)] public struct R { public int L, T, Rt, B; }
    delegate bool Each(IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr c);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out P p);
    [DllImport("user32.dll")] static extern void mouse_event(uint f, int x, int y, int d, UIntPtr e);
    [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
    [DllImport("user32.dll")] static extern short VkKeyScan(char c);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out R r);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr a, int x, int y, int cx, int cy, uint f);
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(P p);
    [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint f);
    public class Window { public IntPtr Handle; public uint Process; public string Title; public R Rect; }
    static void Real() { SetThreadDpiAwarenessContext((IntPtr)(-4)); }
    public static P Pointer() { Real(); P p; GetCursorPos(out p); return p; }
    public static void Put(int x, int y) { Real(); SetCursorPos(x, y); mouse_event(1, 0, 0, 0, UIntPtr.Zero); }
    public static void Button(uint flag) { mouse_event(flag, 0, 0, 0, UIntPtr.Zero); }
    public static uint Front() { uint p; GetWindowThreadProcessId(GetForegroundWindow(), out p); return p; }
    public static uint At(int x, int y) { Real(); uint p; GetWindowThreadProcessId(GetAncestor(WindowFromPoint(new P { X = x, Y = y }), 2), out p); return p; }
    public static void Wheel(int d) { mouse_event(0x800, 0, 0, d, UIntPtr.Zero); }
    public static void Key(byte k) { keybd_event(k, 0, 0, UIntPtr.Zero); keybd_event(k, 0, 2, UIntPtr.Zero); }
    public static void Char(char c) {
        short k = VkKeyScan(c); bool shift = (k & 0x100) != 0;
        if (shift) keybd_event(0x10, 0, 0, UIntPtr.Zero);
        Key((byte)k);
        if (shift) keybd_event(0x10, 0, 2, UIntPtr.Zero);
    }
    public static List<Window> Windows() {
        Real(); var all = new List<Window>();
        EnumWindows((w, l) => {
            if (!IsWindowVisible(w)) return true;
            var s = new StringBuilder(300); GetWindowText(w, s, 300); uint p; GetWindowThreadProcessId(w, out p); R r; GetWindowRect(w, out r);
            all.Add(new Window { Handle = w, Process = p, Title = s.ToString(), Rect = r }); return true;
        }, IntPtr.Zero);
        return all;
    }
    public static void Place(IntPtr w, int x, int y, int cx, int cy, bool front) { Real(); SetWindowPos(w, front ? IntPtr.Zero : (IntPtr)1, x, y, cx, cy, 0x10); }
}
'@

# A command of the developer console.
function Send([string]$Command) {
    $answer = & $daemon --port $Port send @($Command -split ' ') 2>&1 | Select-Object -First 2
    Write-Host ("  {0,5:n1}s {1}: {2}" -f $clock.Elapsed.TotalSeconds, $Command, ($answer -join ' ')).Trim()
}
function Wait([double]$Seconds) { Start-Sleep -Milliseconds ([int]($Seconds * 1000)) }

# The figure: its window is as big as what it draws, and it stands at the bottom in the middle.
function Get-Figure([string]$Process = 'nudgeling-stage') {
    $ids = @(Get-CimInstance Win32_Process -Filter "Name='$Process.exe'" | Where-Object CommandLine -match "$Port" | ForEach-Object ProcessId)
    [Film]::Windows() | Where-Object { $_.Process -in $ids } | ForEach-Object {
        [pscustomobject]@{ X = [int](($_.Rect.L + $_.Rect.Rt) / 2); Top = $_.Rect.T; Bottom = $_.Rect.B; Left = $_.Rect.L; Right = $_.Rect.Rt; Process = $_.Process; Title = $_.Title }
    }
}
# A window of the user's or of the film by a part of its title.
function Get-Window([string]$Title) {
    $found = [Film]::Windows() | Where-Object { $_.Title -like "*$Title*" -and $_.Rect.L -ge $Screen.X -and $_.Rect.L -lt $Screen.X + $Screen.Width } | Select-Object -First 1
    if (-not $found) { throw "no window '$Title' on this monitor" }
    $found
}

# The user comes first: whoever moves the mouse meanwhile keeps it.
$script:lastPut = $null
function Step-Pointer([double]$X, [double]$Y) {
    $now = [Film]::Pointer()
    if ($lastPut -and ([Math]::Abs($now.X - $lastPut.X) + [Math]::Abs($now.Y - $lastPut.Y)) -gt 40) { throw 'somebody is using the mouse' }
    if ($X -lt $Screen.X -or $X -ge $Screen.X + $Screen.Width -or $Y -lt $Screen.Y -or $Y -ge $Screen.Y + $Screen.Height) { throw "($X, $Y) is not on the monitor of the film" }
    [Film]::Put([int]$X, [int]$Y)
    $script:lastPut = [Film]::Pointer()
}
# Until nobody has moved the mouse for a while.
function Wait-Still {
    $script:lastPut = $null
    $still = 0
    while ($still -lt 4) { $a = [Film]::Pointer(); Wait 1; $b = [Film]::Pointer(); $still = if ($a.X -eq $b.X -and $a.Y -eq $b.Y) { $still + 1 } else { 0 } }
}
# Moves the pointer there, gently.
function Move-Pointer([double]$X, [double]$Y, [double]$Seconds = 0.8) {
    $from = [Film]::Pointer()
    # It comes over from the other monitor.
    if ($from.X -lt $Screen.X -or $from.X -ge $Screen.X + $Screen.Width) { Step-Pointer $X $Y; return }
    $steps = [Math]::Max(1, [int]($Seconds * 60)); $time = [Diagnostics.Stopwatch]::StartNew()
    for ($i = 1; $i -le $steps; $i++) {
        $t = $i / $steps; $e = $t * $t * (3 - 2 * $t)
        Step-Pointer ($from.X + ($X - $from.X) * $e) ($from.Y + ($Y - $from.Y) * $e)
        $left = $i * 1000 / 60 - $time.ElapsedMilliseconds; if ($left -gt 1) { Start-Sleep -Milliseconds ([int]$left) }
    }
}
# Follows a path: a block that says for a time where the pointer is.
function Move-Along([double]$Seconds, [scriptblock]$Path) {
    $time = [Diagnostics.Stopwatch]::StartNew()
    while (($t = $time.Elapsed.TotalSeconds) -lt $Seconds) { $p = & $Path $t; Step-Pointer $p[0] $p[1]; Start-Sleep -Milliseconds 12 }
}
$buttons = @{ left = 2, 4; right = 8, 16; middle = 32, 64 }
function Click([string]$Button = 'left') {
    [Film]::Button($buttons[$Button][0]); Wait 0.12; [Film]::Button($buttons[$Button][1])
}
# A click that must reach the figure or its menu, never what lies behind them.
function Click-Figure([string]$Button = 'left', [switch]$Hold) {
    $p = [Film]::Pointer()
    foreach ($i in 1..10) { if ([Film]::At($p.X, $p.Y) -in @(Get-FigureIds)) { if ($Hold) { [Film]::Button($buttons[$Button][0]) } else { Click $Button }; return }; Wait 0.1 }
    throw "the figure is not at ($($p.X), $($p.Y))"
}
# Turns the wheel, down with a negative number.
function Scroll([int]$Notches) {
    for ($i = 0; $i -lt [Math]::Abs($Notches); $i++) { [Film]::Wheel([Math]::Sign($Notches) * 120); Wait 0.06 }
}
# Types into the menu of the figure, and nowhere else.
function Write-Menu([string]$Text) {
    foreach ($c in $Text.ToCharArray()) {
        if ([Film]::Front() -notin @((Get-FigureIds))) { throw 'the menu of the figure is not in front' }
        [Film]::Char($c); Start-Sleep -Milliseconds 45
    }
}
function Get-FigureIds { if (-not $script:ids) { $script:ids = @(Get-Figure | ForEach-Object Process) }; $script:ids }

# Records one scene: picture only, the voice comes later.
function Record([string]$Name, [double]$Seconds, [scriptblock]$Play, [bool]$Pointer) {
    $out = Join-Path $Work "raw\$Name.mp4"
    $grab = "gfxcapture=monitor_idx=${Monitor}:max_framerate=30:capture_cursor=$([int]$Pointer)"
    $ffmpeg = Start-Process ffmpeg -PassThru -NoNewWindow -ArgumentList @('-hide_banner', '-loglevel', 'error', '-y', '-f', 'lavfi', '-i', $grab,
        '-t', $Seconds, '-vf', 'hwdownload,format=bgra,fps=30,format=yuv420p', '-c:v', 'libx264', '-preset', 'ultrafast', '-crf', '12', "`"$out`"")
    $null = $ffmpeg.Handle
    Wait 1
    $script:clock = [Diagnostics.Stopwatch]::StartNew(); $script:lastPut = $null
    try { & $Play; $ffmpeg.WaitForExit() } finally { if (-not $ffmpeg.HasExited) { Stop-Process -Id $ffmpeg.Id } }
    # The scene at a glance.
    ffmpeg -hide_banner -loglevel error -y -i $out -vf "fps=1,scale=480:-1,tile=5x$([Math]::Ceiling($Seconds / 5))" -frames:v 1 (Join-Path $Work "look\$Name.jpg")
}
