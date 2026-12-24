// Halves a picture. sRGB views decode and encode, so this calculates linearly.
@group(0) @binding(0) var larger: texture_2d<f32>;

@vertex
fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn texel(at: vec4<f32>, x: i32, y: i32) -> vec4<f32> {
    let last = vec2<i32>(textureDimensions(larger)) - 1;
    return textureLoad(larger, min(vec2<i32>(at.xy) * 2 + vec2(x, y), last), 0);
}

@fragment
fn fs_plain(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return (texel(at, 0, 0) + texel(at, 1, 0) + texel(at, 0, 1) + texel(at, 1, 1)) * 0.25;
}

// The color of invisible texels must not bleed into visible ones, so textures with
// holes are filtered multiplied by alpha; `unpacked` in figure.wgsl divides again.
@fragment
fn fs_premultiply(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = textureLoad(larger, vec2<i32>(at.xy), 0);
    return vec4(texel.rgb * texel.a, texel.a);
}
