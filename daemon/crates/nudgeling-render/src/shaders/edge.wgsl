// Something flat that stands in front of the figure and is not part of the
// picture. How near it is comes from the depth range of the viewport.
@vertex
fn vs_edge(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    return vec4(f32(i & 1u) * 4.0 - 1.0, f32(i >> 1u) * 4.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_edge() -> @location(0) vec4<f32> {
    return vec4(0.0);
}
