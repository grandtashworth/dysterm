// What the phosphor remembers, and the light that spreads through the glass.

struct Fade { keep: vec4f, step: vec4f }

@group(0) @binding(0) var<uniform> fade: Fade;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;
@group(0) @binding(3) var previous: texture_2d<f32>;

struct Screen { @builtin(position) at: vec4f, @location(0) uv: vec2f }

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Screen {
    let c = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return Screen(vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0), c);
}

// Each colour fades at its own rate, so white text dies down through green.
@fragment
fn afterglow(in: Screen) -> @location(0) vec4f {
    let t = 1.0 / vec2f(textureDimensions(source));
    var now = vec3f(0.0);
    for (var i = 0u; i < 4u; i++) {
        let o = vec2f(f32(i & 1u), f32(i >> 1u)) * 2.0 - 1.0;
        let c = textureSampleLevel(source, linear, in.uv + o * t * fade.step.x, 0.0).rgb;
        now += pow(c, vec3f(2.2)) * 0.25;
    }
    let was = textureSampleLevel(previous, linear, in.uv, 0.0).rgb * fade.keep.rgb;
    return vec4f(max(now, was), 1.0);
}

@fragment
fn blur(in: Screen) -> @location(0) vec4f {
    // A Gaussian, each sample falling between two texels so that the sampler
    // averages them and none is skipped. A skipped one shows as a stripe.
    let d = fade.step.xy / vec2f(textureDimensions(source));
    let sigma = fade.step.z;
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var i = 0; i < 8; i++) {
        let at = f32(i) * 2.0 + 0.5;
        let w = exp(-0.5 * at * at / (sigma * sigma));
        sum += textureSampleLevel(source, linear, in.uv + d * at, 0.0).rgb * w;
        sum += textureSampleLevel(source, linear, in.uv - d * at, 0.0).rgb * w;
        total += 2.0 * w;
    }
    return vec4f(sum / total, 1.0);
}
