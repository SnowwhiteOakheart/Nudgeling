# A picture behind all windows of the second monitor, so that the user's wallpaper stays
# out of the film. It is no window of its own for Nudgeling, and never comes to the front.
param([string]$Picture)
Add-Type -AssemblyName System.Windows.Forms
Add-Type -ReferencedAssemblies System.Windows.Forms, System.Windows.Forms.Primitives, System.Drawing.Primitives, System.ComponentModel.Primitives @'
using System; using System.Runtime.InteropServices; using System.Windows.Forms;
public class Backdrop : Form {
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr a, int x, int y, int cx, int cy, uint f);
    protected override bool ShowWithoutActivation { get { return true; } }
    // Tool window that is never activated.
    protected override CreateParams CreateParams { get { var p = base.CreateParams; p.ExStyle |= 0x08000080; return p; } }
    // MA_NOACTIVATE
    protected override void WndProc(ref Message m) { if (m.Msg == 0x21) { m.Result = (IntPtr)3; return; } base.WndProc(ref m); }
    public void Back() { SetWindowPos(Handle, (IntPtr)1, 0, 0, 0, 0, 0x13); }
}
'@
[Windows.Forms.Application]::SetHighDpiMode('PerMonitorV2') | Out-Null
$place = ([Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary } | Select-Object -First 1).Bounds
$form = [Backdrop]::new()
$form.FormBorderStyle = 'None'; $form.ShowInTaskbar = $false; $form.StartPosition = 'Manual'
$form.BackgroundImage = [Drawing.Image]::FromFile($Picture); $form.BackgroundImageLayout = 'Stretch'
$form.Bounds = $place
$timer = [Windows.Forms.Timer]::new(); $timer.Interval = 500; $timer.add_Tick({ $form.Back() }); $timer.Start()
$form.add_Shown({ $form.Bounds = $place; $form.Back() })
[Windows.Forms.Application]::Run($form)
