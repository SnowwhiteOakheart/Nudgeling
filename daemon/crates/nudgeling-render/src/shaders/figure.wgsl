struct Material {
    base: vec4<f32>,
    // w: alpha cutoff
    emissive: vec4<f32>,
    // w: shading shift
    shade: vec4<f32>,
    // w: shading toony
    matcap: vec4<f32>,
    // w: fresnel power
    rim: vec4<f32>,
    // w: width
    outline: vec4<f32>,
    // gi equalization, rim lift, rim lighting mix, outline lighting mix
    toon: vec4<f32>,
    // roughness, metallic, normal scale (0 = no normal map)
    surface: vec4<f32>,
    // kind (0 PBR, 1 toon, 2 unlit), outline mode (1 world, 2 screen),
    // base and shade map hold colors multiplied by alpha
    kind: vec4<u32>,
    // Where each picture lies: two rows for (u, v, 1), in the order of the maps
    uv: array<vec4<f32>, 14>,
    // How far the pictures have moved: scroll, turn; w: 0 they do not,
    // 1 mask in the blue channel, 2 in the red one
    motion: vec4<f32>,
    // Three rows from the world to the cheeks, which are about 1 large there;
    // then how far they are from the middle and how red they are
    blush: array<vec4<f32>, 4>,
}

const BASE = 0;
const SHADE = 1;
const EMISSIVE = 2;
const NORMAL = 3;
const RIM = 4;
const MOTION = 5;
const WIDTH = 6;

@group(1) @binding(0) var<uniform> material: Material;
@group(1) @binding(1) var base_map: texture_2d<f32>;
@group(1) @binding(2) var shade_map: texture_2d<f32>;
@group(1) @binding(3) var emissive_map: texture_2d<f32>;
@group(1) @binding(4) var normal_map: texture_2d<f32>;
@group(1) @binding(5) var rim_map: texture_2d<f32>;
@group(1) @binding(6) var motion_map: texture_2d<f32>;
@group(1) @binding(7) var width_map: texture_2d<f32>;
@group(1) @binding(8) var matcap_map: texture_2d<f32>;
@group(1) @binding(9) var base_sampler: sampler;
@group(1) @binding(10) var shade_sampler: sampler;
@group(1) @binding(11) var emissive_sampler: sampler;
@group(1) @binding(12) var normal_sampler: sampler;
@group(1) @binding(13) var rim_sampler: sampler;
@group(1) @binding(14) var motion_sampler: sampler;
@group(1) @binding(15) var width_sampler: sampler;
@group(1) @binding(16) var matcap_sampler: sampler;

@group(2) @binding(0) var<storage, read> joints: array<mat4x4<f32>>;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) joints: vec4<u32>,
    @location(5) weights: vec4<f32>,
}

// Centroid: at edges the normal is not read from beyond the triangle, where it may point away.
struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) @interpolate(perspective, centroid) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
}

// A point of the surface in one of its pictures.
fn placed(uv: vec2<f32>, map: i32) -> vec2<f32> {
    let at = vec3(uv, 1.0);
    return vec2(dot(material.uv[map * 2].xyz, at), dot(material.uv[map * 2 + 1].xyz, at));
}

// MToon: around the middle and then along, before the pictures are placed.
fn moved(in: VertexOut) -> VertexOut {
    var out = in;
    if material.motion.w == 0.0 {
        return out;
    }
    let texel = textureSample(motion_map, motion_sampler, placed(in.uv, MOTION));
    let share = select(texel.b, texel.r, material.motion.w > 1.5);
    let turn = material.motion.z * share;
    let from_middle = in.uv - 0.5;
    out.uv = vec2(
        cos(turn) * from_middle.x + sin(turn) * from_middle.y,
        cos(turn) * from_middle.y - sin(turn) * from_middle.x,
    ) + 0.5 + material.motion.xy * share;
    return out;
}

fn place(in: VertexIn) -> VertexOut {
    let m = joints[in.joints.x] * in.weights.x + joints[in.joints.y] * in.weights.y
        + joints[in.joints.z] * in.weights.z + joints[in.joints.w] * in.weights.w;
    let world = m * vec4(in.position, 1.0);
    var out: VertexOut;
    // The weights are rounded, so w is only nearly 1.
    out.world = world.xyz / world.w;
    out.normal = safe_normal((m * vec4(in.normal, 0.0)).xyz);
    out.uv = in.uv;
    out.color = in.color;
    out.clip = frame.view_proj * vec4(out.world, 1.0);
    return out;
}

@vertex
fn vs_surface(in: VertexIn) -> VertexOut {
    return place(in);
}

@vertex
fn vs_outline(in: VertexIn) -> VertexOut {
    var out = place(in);
    let width = material.outline.w * textureSampleLevel(width_map, width_sampler, placed(in.uv, WIDTH), 0.0).g;
    if material.kind.y == 2u {
        // Where the normal points to on the screen, in units of its height.
        let along = frame.view_proj * vec4(out.normal, 0.0);
        let aspect = vec2(frame.screen.y, 1.0);
        let dir = (along.xy - out.clip.xy / out.clip.w * along.w) * aspect;
        let offset = dir / max(length(dir), 1e-6) * width * 2.0 * frame.screen.x;
        out.clip = vec4(out.clip.xy + offset / aspect * out.clip.w, out.clip.zw);
    } else {
        out.world += out.normal * width * frame.eye.w;
        out.clip = frame.view_proj * vec4(out.world, 1.0);
    }
    return out;
}

fn unpacked(texel: vec4<f32>, multiplied: u32) -> vec4<f32> {
    if multiplied == 0u || texel.a <= 0.0 {
        return texel;
    }
    return vec4(min(texel.rgb / texel.a, vec3(1.0)), texel.a);
}

fn mapped_normal(in: VertexOut) -> vec3<f32> {
    let n = safe_normal(in.normal);
    // The same for the whole draw, so the derivatives below stay allowed.
    if material.surface.z == 0.0 {
        return n;
    }
    let dx = dpdx(in.world);
    let dy = dpdy(in.world);
    let uv = placed(in.uv, NORMAL);
    let du = dpdx(uv);
    let dv = dpdy(uv);
    // The files' tangents are not loaded, so the frame comes from the derivatives.
    let a = cross(dy, n);
    let b = cross(n, dx);
    let t = -(a * du.x + b * dv.x);
    let up = a * du.y + b * dv.y;
    let scale = inverseSqrt(max(max(dot(t, t), dot(up, up)), 1e-20));
    var texel = textureSample(normal_map, normal_sampler, uv).xyz * 2.0 - 1.0;
    texel = vec3(texel.xy * material.surface.z, texel.z);
    return safe_normal(t * scale * texel.x + up * scale * texel.y + n * texel.z);
}

struct Light {
    dir: vec3<f32>,
    color: vec3<f32>,
}

// MToon 1.0: 0 = shade, 1 = lit. The border is never sharper than a pixel.
fn lit_share(n: vec3<f32>, l: vec3<f32>) -> f32 {
    let shading = dot(n, l) + material.shade.w;
    let half_width = max(1.0 - material.matcap.w, fwidth(shading) * 0.5 + 1e-5);
    return clamp(shading / half_width * 0.5 + 0.5, 0.0, 1.0);
}

fn toon(in: VertexOut, base: vec3<f32>, n: vec3<f32>, v: vec3<f32>, outline: bool) -> vec3<f32> {
    let shade = material.shade.rgb * unpacked(textureSample(shade_map, shade_sampler, placed(in.uv, SHADE)), material.kind.w).rgb;
    let gi = mix(ambient(n), (frame.sky.rgb + frame.ground.rgb) * 0.5, material.toon.x);
    let light = frame.key.rgb + frame.fill.rgb + gi;
    // More light than white would only wash out the painted colors.
    let exposure = 1.0 / max(1.0, max(light.r, max(light.g, light.b)));
    var color = mix(shade, base, lit_share(n, frame.key_dir.xyz)) * frame.key.rgb;
    color += mix(shade, base, lit_share(n, frame.fill_dir.xyz)) * frame.fill.rgb;
    color = (color + base * gi) * exposure;

    let x = safe_normal(vec3(v.z, 0.0, -v.x));
    let y = cross(v, x);
    let at = vec2(dot(x, n), -dot(y, n)) * 0.495 + 0.5;
    var rim = material.matcap.rgb * textureSample(matcap_map, matcap_sampler, at).rgb;
    let edge = clamp(1.0 - dot(n, v) + material.toon.y, 0.0, 1.0);
    rim += material.rim.rgb * pow(max(edge, 1e-5), max(material.rim.w, 1e-5));
    rim *= textureSample(rim_map, rim_sampler, placed(in.uv, RIM)).rgb;
    rim *= mix(vec3(1.0), light * exposure, material.toon.z);
    if outline {
        return material.outline.rgb * mix(vec3(1.0), color, material.toon.w);
    }
    return color + rim;
}

fn highlight(n: vec3<f32>, v: vec3<f32>, light: Light, f0: vec3<f32>, a2: f32) -> vec3<f32> {
    let h = safe_normal(v + light.dir);
    let nl = max(dot(n, light.dir), 0.0);
    let nv = max(dot(n, v), 1e-3);
    let nh = max(dot(n, h), 0.0);
    let d = nh * nh * (a2 - 1.0) + 1.0;
    // GGX with the height-correlated Smith term; pi is part of the light's color.
    let sight = 0.5 / max(nl * sqrt(nv * nv * (1.0 - a2) + a2) + nv * sqrt(nl * nl * (1.0 - a2) + a2), 1e-4);
    let fresnel = f0 + (1.0 - f0) * pow(1.0 - max(dot(v, h), 0.0), 5.0);
    return light.color * nl * a2 / (d * d) * sight * fresnel;
}

fn plain(base: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let rough = clamp(material.surface.x, 0.05, 1.0);
    let f0 = mix(vec3(0.04), base, material.surface.y);
    let diffuse = base * (1.0 - material.surface.y);
    let a2 = pow(rough, 4.0);
    let key = Light(frame.key_dir.xyz, frame.key.rgb);
    let fill = Light(frame.fill_dir.xyz, frame.fill.rgb);
    var color = diffuse * (key.color * max(dot(n, key.dir), 0.0) + fill.color * max(dot(n, fill.dir), 0.0) + ambient(n));
    color += highlight(n, v, key, f0, a2) + highlight(n, v, fill, f0, a2);
    // Reflection of the surroundings (Karis' approximation of the BRDF).
    let r = rough * vec4(-1.0, -0.0275, -0.572, 0.022) + vec4(1.0, 0.0425, 1.04, -0.04);
    let k = min(r.x * r.x, exp2(-9.28 * max(dot(n, v), 0.0))) * r.x + r.y;
    return color + ambient(reflect(-v, n)) * (f0 * (-1.04 * k + r.z) + 1.04 * k + r.w);
}

fn base_color(in: VertexOut) -> vec4<f32> {
    var color = material.base * unpacked(textureSample(base_map, base_sampler, placed(in.uv, BASE)), material.kind.z);
    // MToon does not know vertex colors; some files hold rubbish there.
    if material.kind.x != 1u {
        color *= in.color;
    }
    return color;
}

// Red cheeks, soft at their edge.
fn blushed(color: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let strength = material.blush[3].y;
    if strength == 0.0 {
        return color;
    }
    let at = vec4(world, 1.0);
    let place = vec3(dot(material.blush[0], at), dot(material.blush[1], at), dot(material.blush[2], at));
    let off = vec2(abs(place.x) - material.blush[3].x, place.y);
    let share = strength * exp(-1.1 * dot(off, off)) * smoothstep(0.0, 0.5, place.z);
    return mix(color, color * vec3(1.0, 0.52, 0.52) + vec3(0.04, 0.0, 0.01), share);
}

fn shaded(in: VertexOut, base: vec3<f32>, front: bool, outline: bool) -> vec3<f32> {
    let color = lighted(in, base, front, outline);
    if outline {
        return color;
    }
    return blushed(color, in.world);
}

fn lighted(in: VertexOut, base: vec3<f32>, front: bool, outline: bool) -> vec3<f32> {
    if material.kind.x == 2u {
        return base;
    }
    var n = mapped_normal(in);
    if !front {
        n = -n;
    }
    let v = safe_normal(frame.eye.xyz - in.world);
    if outline {
        return toon(in, base, n, v, true);
    }
    let emissive = material.emissive.rgb * textureSample(emissive_map, emissive_sampler, placed(in.uv, EMISSIVE)).rgb;
    if material.kind.x == 1u {
        return toon(in, base, n, v, false) + emissive;
    }
    return plain(base, n, v) + emissive;
}

struct Masked {
    @location(0) color: vec4<f32>,
    @builtin(sample_mask) mask: u32,
}

// Edge about one pixel wide, as samples. Color and alpha stay whole, so the
// resolved pixel is premultiplied by itself.
fn coverage(alpha: f32) -> u32 {
    let cutoff = material.emissive.w;
    let share = clamp((alpha - cutoff) / max(fwidth(alpha), 1e-4) + 0.5, 0.0, 1.0);
    return (1u << u32(share * frame.screen.z + 0.5)) - 1u;
}

// Below a blanket: clothes must not stick out of it.
fn is_covered(in: VertexOut) -> bool {
    return (in.world.x - frame.screen.w) * frame.key_dir.w < 0.0;
}

@fragment
fn fs_opaque(raw: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let in = moved(raw);
    return premultiplied(shaded(in, base_color(in).rgb, front, false), 1.0);
}

// Apart, because a shader that leaves out pixels is only tested for depth
// after it ran.
@fragment
fn fs_opaque_covered(raw: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let in = moved(raw);
    let color = shaded(in, base_color(in).rgb, front, false);
    if is_covered(raw) {
        discard;
    }
    return premultiplied(color, 1.0);
}

@fragment
fn fs_mask(raw: VertexOut, @builtin(front_facing) front: bool) -> Masked {
    let in = moved(raw);
    let base = base_color(in);
    let mask = coverage(base.a);
    let color = shaded(in, base.rgb, front, false);
    if mask == 0u || is_covered(raw) {
        discard;
    }
    return Masked(premultiplied(color, 1.0), mask);
}

@fragment
fn fs_blend(raw: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let in = moved(raw);
    let base = base_color(in);
    let color = shaded(in, base.rgb, front, false);
    // Invisible parts must not write depth.
    if base.a < 0.002 || is_covered(raw) {
        discard;
    }
    return premultiplied(color, min(base.a, 1.0));
}

// The hull shows its inner side; its normals point outwards all the same.
@fragment
fn fs_outline_opaque(raw: VertexOut) -> @location(0) vec4<f32> {
    let in = moved(raw);
    return premultiplied(shaded(in, base_color(in).rgb, true, true), 1.0);
}

@fragment
fn fs_outline_opaque_covered(raw: VertexOut) -> @location(0) vec4<f32> {
    let in = moved(raw);
    let color = shaded(in, base_color(in).rgb, true, true);
    if is_covered(raw) {
        discard;
    }
    return premultiplied(color, 1.0);
}

@fragment
fn fs_outline_mask(raw: VertexOut) -> Masked {
    let in = moved(raw);
    let base = base_color(in);
    let mask = coverage(base.a);
    let color = shaded(in, base.rgb, true, true);
    if mask == 0u || is_covered(raw) {
        discard;
    }
    return Masked(premultiplied(color, 1.0), mask);
}

@fragment
fn fs_outline_blend(raw: VertexOut) -> @location(0) vec4<f32> {
    let in = moved(raw);
    let base = base_color(in);
    let color = shaded(in, base.rgb, true, true);
    if base.a < 0.002 || is_covered(raw) {
        discard;
    }
    return premultiplied(color, min(base.a, 1.0));
}
