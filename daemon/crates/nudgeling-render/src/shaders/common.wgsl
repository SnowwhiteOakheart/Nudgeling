struct Frame {
    view_proj: mat4x4<f32>,
    // w: size of the figure compared to its file
    eye: vec4<f32>,
    // x: screen height / picture height, y: aspect of the picture, z: samples per pixel,
    // w: the figure is covered up to this x (world)
    screen: vec4<f32>,
    // Towards the light. w of the first: it is covered to the left of that x (1), to the
    // right of it (-1) or not at all (0).
    key_dir: vec4<f32>,
    key: vec4<f32>,
    fill_dir: vec4<f32>,
    fill: vec4<f32>,
    sky: vec4<f32>,
    ground: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;

fn safe_normal(v: vec3<f32>) -> vec3<f32> {
    return v / max(length(v), 1e-8);
}

fn ambient(n: vec3<f32>) -> vec3<f32> {
    return mix(frame.ground.rgb, frame.sky.rgb, n.y * 0.5 + 0.5);
}

// The target holds colors multiplied by alpha; brighter than white does not exist.
fn premultiplied(color: vec3<f32>, alpha: f32) -> vec4<f32> {
    return vec4(clamp(color, vec3(0.0), vec3(1.0)) * alpha, alpha);
}
