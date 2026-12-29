// SPDX-License-Identifier: MIT OR Apache-2.0

// Blur of the rendered game behind a menu: a separable nine-tap Gaussian along
// one axis per pass, then a plain copy of the result onto the screen.

struct Params {
    // xy: one texel step along the blurred axis, in texture coordinates;
    // z: how much of the blurred picture shows.
    values: vec4<f32>,
    // The glass pane in pixels: its centre and half its size.
    pane: vec4<f32>,
    // x: the corner radius of the pane, 0 for no pane (the blur then covers
    // the whole screen); yz: the size of the screen, in pixels.
    look: vec4<f32>,
};

@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var samp: sampler;
@group(0) @binding(2) var<uniform> params: Params;

struct VertexOut {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// One triangle that covers the whole target.
@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> VertexOut {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var out: VertexOut;
    out.position = vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(corner.x, 1.0 - corner.y);
    return out;
}

fn tap(uv: vec2<f32>, offset: vec2<f32>, weight: f32) -> vec3<f32> {
    return (textureSample(src, samp, uv + offset).rgb
        + textureSample(src, samp, uv - offset).rgb) * weight;
}

@fragment
fn fs_blur(in: VertexOut) -> @location(0) vec4<f32> {
    let step = params.values.xy;
    var color = textureSample(src, samp, in.uv).rgb * 0.2270270270;
    color += tap(in.uv, step * 1.0, 0.1945945946);
    color += tap(in.uv, step * 2.0, 0.1216216216);
    color += tap(in.uv, step * 3.0, 0.0540540541);
    color += tap(in.uv, step * 4.0, 0.0162162162);
    return vec4<f32>(color, 1.0);
}

@fragment
fn fs_blit(in: VertexOut) -> @location(0) vec4<f32> {
    return vec4<f32>(enhance_color(textureSample(src, samp, in.uv).rgb), 1.0);
}

// How far `p` (from the centre of the pane) is outside its rounded edge.
fn pane_distance(p: vec2<f32>) -> f32 {
    let radius = params.look.x;
    let q = abs(p) - params.pane.zw + radius;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// The blurred picture over the sharp one, as opaque as `values.z`: the blur
// fades in and out with it. With a pane only the pane is blurred: it bends the
// picture near its edge as thick glass does, its edge catches the light from
// the top left, and it casts a soft shadow on the sharp game around it.
@fragment
fn fs_blit_mix(in: VertexOut) -> @location(0) vec4<f32> {
    let strength = params.values.z;
    if (params.look.x <= 0.0) {
        return vec4<f32>(enhance_color(textureSampleLevel(src, samp, in.uv, 0.0).rgb), strength);
    }
    let screen = params.look.yz;
    let p = in.uv * screen - params.pane.xy;
    let distance = pane_distance(p);
    let slope = vec2<f32>(
        pane_distance(p + vec2<f32>(1.0, 0.0)) - pane_distance(p - vec2<f32>(1.0, 0.0)),
        pane_distance(p + vec2<f32>(0.0, 1.0)) - pane_distance(p - vec2<f32>(0.0, 1.0)),
    );
    let normal = slope / max(length(slope), 0.001);
    let bevel = params.look.x * 1.6;
    let near_edge = clamp(1.0 + distance / bevel, 0.0, 1.0);
    let bend = normal * near_edge * near_edge * near_edge * bevel * 0.9;
    let uv = clamp(in.uv - bend / screen, vec2<f32>(0.0), vec2<f32>(1.0));
    var glass = enhance_color(textureSampleLevel(src, samp, uv, 0.0).rgb);
    // Livelier colours keep the frost from looking grey.
    let grey = dot(glass, vec3<f32>(0.299, 0.587, 0.114));
    glass = max(mix(vec3<f32>(grey), glass, 1.3), vec3<f32>(0.0));
    let light = dot(normal, normalize(vec2<f32>(-0.55, -0.85)));
    glass += vec3<f32>(0.75, 0.93, 1.0) * near_edge * near_edge * (0.05 + 0.11 * max(light, 0.0));
    let inside = clamp(0.5 - distance, 0.0, 1.0);
    let shadow = 0.42 * exp(-max(distance, 0.0) / (params.look.x * 1.8));
    return vec4<f32>(glass * inside, mix(shadow, 1.0, inside) * strength);
}
