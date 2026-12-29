struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) x: vec4<f32>,
    @location(3) y: vec4<f32>,
    @location(4) z: vec4<f32>,
    @location(5) at: vec4<f32>,
    @location(6) color: vec4<f32>,
    @location(7) tint: vec3<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
    @location(3) local: vec2<f32>,
}

@vertex
fn vs_prop(in: VertexIn) -> VertexOut {
    var out: VertexOut;
    out.world = in.x.xyz * in.position.x + in.y.xyz * in.position.y + in.z.xyz * in.position.z + in.at.xyz;
    // Cofactors: right for shapes stretched in one direction, too.
    out.normal = cross(in.y.xyz, in.z.xyz) * in.normal.x + cross(in.z.xyz, in.x.xyz) * in.normal.y
        + cross(in.x.xyz, in.y.xyz) * in.normal.z;
    out.color = vec4(in.color.rgb * in.tint, in.color.a);
    out.local = in.position.xy * 2.0;
    out.clip = frame.view_proj * vec4(out.world, 1.0);
    return out;
}

@fragment
fn fs_prop(in: VertexOut) -> @location(0) vec4<f32> {
    if in.color.a < 0.0 {
        // Soft: a shadow or a glow.
        let fade = max(1.0 - dot(in.local, in.local), 0.0);
        return premultiplied(in.color.rgb, -in.color.a * fade * fade);
    }
    if in.color.a > 1.5 {
        // A screen: it shines by itself.
        return vec4(in.color.rgb, 1.0);
    }
    let n = safe_normal(in.normal);
    // Wrapped around, so that small things do not get a black side.
    let key = dot(n, frame.key_dir.xyz) * 0.4 + 0.6;
    let fill = dot(n, frame.fill_dir.xyz) * 0.4 + 0.6;
    return premultiplied(in.color.rgb * (frame.key.rgb * key + frame.fill.rgb * fill + ambient(n)), in.color.a);
}
