// Lays the finished picture (premultiplied) on a background, turned over if a
// mirror is to turn it back. The target holds the values as they are stored.
struct Look {
    top: vec4<f32>,
    bottom: vec4<f32>,
    /// 1 = turned over from left to right / from top to bottom.
    flip: vec2<f32>,
    size: vec2<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> look: Look;

@vertex
fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_backdrop(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let place = mix(at.xy, look.size - at.xy, look.flip);
    let texel = textureLoad(picture, vec2<i32>(place), 0);
    let behind = mix(look.top.rgb, look.bottom.rgb, place.y / look.size.y);
    return vec4(texel.rgb + behind * (1.0 - texel.a), 1.0);
}
