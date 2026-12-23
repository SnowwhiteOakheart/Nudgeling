// KWin script of Nudgeling (loaded by kwin.rs, KDE Plasma 6 on Wayland).
// Wayland shows a program neither the pointer above other windows nor those
// windows; KWin can. This script reports both to the daemon over D-Bus and
// carries out the window moves the daemon asks for. Nothing else.
// Placeholders are filled in by the daemon.
var SERVICE = "%SERVICE%";
var PLUGIN = "%PLUGIN%";
var TICK_MS = 16;
// In ticks: how often something is looked at while nothing moves.
var CALM = 6;
var ALIVE = 120;

var lively = false;
var hidden = [];
var lastCursor = "";
var lastWindows = "";
var tick = 0;

function send(method, data) {
    callDBus(SERVICE, "/Bridge", "org.nudgeling.Bridge", method, JSON.stringify(data));
}

function onCurrentDesktop(w) {
    return w.onAllDesktops || w.desktops.indexOf(workspace.currentDesktop) >= 0;
}

// Fullscreen, maximised (fills the work area) or not to be moved.
function fixed(w) {
    try {
        if (w.fullScreen || !w.moveable) return true;
        var g = w.frameGeometry;
        var area = workspace.clientArea(KWin.MaximizeArea, w);
        return g.x <= area.x && g.y <= area.y && g.x + g.width >= area.x + area.width && g.y + g.height >= area.y + area.height;
    } catch (e) {
        return true;
    }
}

function windows() {
    var list = workspace.stackingOrder;
    var out = [];
    for (var i = list.length - 1; i >= 0; i--) {
        var w = list[i];
        if (w.deleted || w.minimized || w.hidden || !onCurrentDesktop(w)) continue;
        if (!w.normalWindow && !w.dialog) continue;
        if (hidden.indexOf(w.pid) >= 0) {
            if (!w.skipTaskbar) {
                w.skipTaskbar = true;
                w.skipPager = true;
                w.skipSwitcher = true;
            }
        }
        var g = w.frameGeometry;
        out.push({
            id: String(w.internalId), title: String(w.caption), app: String(w.resourceClass || ""), pid: w.pid,
            x: g.x, y: g.y, width: g.width, height: g.height,
            fixed: fixed(w), fullscreen: !!w.fullScreen, active: w === workspace.activeWindow
        });
    }
    return out;
}

// XWayland programs, such as the stage, count in pixels of the finest monitor.
function scale() {
    var highest = 1;
    var screens = workspace.screens || [];
    for (var i = 0; i < screens.length; i++) highest = Math.max(highest, screens[i].devicePixelRatio || 1);
    return highest;
}

function move(ask) {
    var list = workspace.stackingOrder;
    for (var i = 0; i < list.length; i++) {
        var w = list[i];
        if (String(w.internalId) !== ask.id || w.deleted || w.minimized || fixed(w)) continue;
        var g = w.frameGeometry;
        w.frameGeometry = { x: ask.x, y: ask.y, width: g.width, height: g.height };
        return;
    }
}

function orders(json) {
    try {
        var todo = JSON.parse(json);
        lively = todo.lively;
        hidden = todo.hidden;
        for (var i = 0; i < todo.moves.length; i++) move(todo.moves[i]);
    } catch (e) {
        lively = false;
    }
}

var timer = new QTimer();
timer.interval = TICK_MS;
timer.timeout.connect(function () {
    tick++;
    if (tick % 4 === 0) {
        var p = workspace.cursorPos;
        var cursor = [p.x, p.y];
        if (cursor.join() !== lastCursor) {
            lastCursor = cursor.join();
            send("Cursor", cursor);
        }
    }
    if (!lively && tick % CALM !== 0) return;
    callDBus(SERVICE, "/Bridge", "org.nudgeling.Bridge", "Orders", orders);
    var state = { scale: scale(), windows: windows() };
    var key = JSON.stringify(state);
    // Now and then also unchanged: tells the daemon that the script still runs.
    if (key !== lastWindows || tick % ALIVE === 0) {
        lastWindows = key;
        send("Windows", state);
    }
    // The daemon is gone (closed or crashed): stop and unload.
    if (tick % ALIVE === 0) {
        callDBus("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "NameHasOwner", SERVICE,
            function (present) {
                if (present) return;
                timer.stop();
                callDBus("org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting", "unloadScript", PLUGIN);
            });
    }
});
timer.start();
