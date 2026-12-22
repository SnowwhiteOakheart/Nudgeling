@echo off
rem Starts the stage on Windows with real pixels on every monitor. Godot is only
rem system-DPI aware: on a monitor with another scale Windows would otherwise report
rem and draw converted pixels. Set GODOT if "godot" is not in the PATH.
setlocal
set "__COMPAT_LAYER=HIGHDPIAWARE"
if not defined GODOT set "GODOT=godot"
"%GODOT%" --path "%~dp0." -- --real-pixels %*
