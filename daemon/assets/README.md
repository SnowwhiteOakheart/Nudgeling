# Program icon

`nudgeling.ico` (programs) and `nudgeling.png` (window of the setup assistant) show the figure Mira Falk by Snowwhite
Oakheart. Made from `daemon/` with

```powershell
cargo run --release -p nudgeling-render --example shot -- ../avatars/mira_falk.vrm face.png --size 1024x1024 --face --yaw -25 --morph relaxed=1
```
```powershell
cargo run --release -p nudgeling-setup --example icon -- face.png assets
```
