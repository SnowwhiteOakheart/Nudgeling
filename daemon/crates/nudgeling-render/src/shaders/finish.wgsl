// The desktop blends sRGB values as they are stored, so what goes out is
// encode(color) * alpha.
@group(0) @binding(0) var picture: texture_2d<f32>;

override srgb_target: bool = false;

@vertex
fn vs_all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fs_finish(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = textureLoad(picture, vec2<i32>(at.xy), 0);
    if texel.a <= 0.0 {
        return vec4(0.0);
    }
    var color = encode(clamp(texel.rgb / texel.a, vec3(0.0), vec3(1.0))) * texel.a;
    if srgb_target {
        // The target encodes once more.
        color = decode(color);
    }
    return vec4(color, texel.a);
}
