// The console itself: a tube behind a steel bezel, bolted into board-formed
// concrete, with hazard tape along the top.
//
// Light is added up in linear space and encoded once, at the end.

struct Console {
    size: vec4f,    // width, height, seconds, scale
    glass: vec4f,   // x, y, width, height
    status: vec4f,
    plant: vec4f,
    tube: vec4f,    // bow, scanlines, bloom, convergence
    light: vec4f,   // grain, flicker, vignette, afterglow
    room: vec4f,    // hazard height, bezel width, focus, alarm
    tears: array<vec4f, 8>,   // y, height, strength, hue
    specks: array<vec4f, 8>,  // x, y, size, lit
}

@group(0) @binding(0) var<uniform> u: Console;
@group(0) @binding(1) var picture: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;
@group(0) @binding(3) var memory: texture_2d<f32>;
@group(0) @binding(4) var halo: texture_2d<f32>;

// 1.0 when the screen's format does the encoding itself.
override GAMMA: f32 = 2.2;

const PHOSPHOR = vec3f(0.0, 0.552, 0.038);
const ALARM = vec3f(0.745, 0.019, 0.011);

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let c = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(c.x * 2.0 - 1.0, 1.0 - c.y * 2.0, 0.0, 1.0);
}

fn to_linear(c: vec3f) -> vec3f { return pow(max(c, vec3f(0.0)), vec3f(2.2)); }
fn grey(v: f32) -> vec3f { return to_linear(vec3f(v * 0.94, v, v * 1.06)); }

fn hash(p: vec2f) -> f32 {
    var q = fract(vec3f(p.xyx) * 0.1031);
    q += dot(q, q.yzx + 33.33);
    return fract((q.x + q.y) * q.z);
}

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2f(1.0, 0.0)), s.x),
               mix(hash(i + vec2f(0.0, 1.0)), hash(i + vec2f(1.0, 1.0)), s.x), s.y);
}

// Distance to a rounded rectangle given as centre and half size.
fn box(p: vec2f, half: vec2f, r: f32) -> f32 {
    let q = abs(p) - half + r;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// `p` is in logical pixels from here down to `bezel`.
fn concrete(p: vec2f, height: f32) -> vec3f {
    var v = mix(0.185, 0.115, clamp(p.y / height, 0.0, 1.0));
    // Damp, and the pour drying unevenly.
    v += (noise(p * 0.021) - 0.5) * 0.050 + (noise(p * 0.16) - 0.5) * 0.022;
    // The shutter boards are still in it.
    let board = p.y - floor(p.y / 36.0) * 36.0;
    if board >= 33.0 && board < 35.0 { v *= 0.42; }
    if board >= 35.0 { v += 0.045; }
    // Stones in the pour, some catching the light and some holes where they were.
    let cell = floor(p / 13.0);
    let at = (cell + 0.2 + 0.6 * vec2f(hash(cell), hash(cell + 71.0))) * 13.0;
    let stone = hash(cell + 19.0);
    let near = 1.0 - smoothstep(0.5, 1.7, length(p - at));
    if stone > 0.72 { v += near * 0.09; } else if stone < 0.22 { v -= near * 0.10; }
    return grey(max(v, 0.0));
}

fn hazard(p: vec2f) -> vec3f {
    let stripe = fract((p.x + p.y) / 19.8);
    let worn = 0.62 + 0.38 * noise(p * vec2f(0.35, 0.9)) - 0.25 * step(0.83, noise(p * 0.6 + 40.0));
    let tape = select(vec3f(0.082), vec3f(0.784, 0.627, 0.0), stripe < 0.5);
    return to_linear(tape * worn);
}

fn bolt(p: vec2f, at: vec2f, turn: f32, under: vec3f) -> vec3f {
    let d = p - at;
    let r = length(d);
    if r > 5.0 { return under; }
    let lit = 0.5 - 0.5 * dot(normalize(d + 0.001), normalize(vec2f(1.0, 1.4)));
    var c = grey(0.20 + 0.26 * lit * smoothstep(0.0, 4.0, r));
    let slot = abs(dot(d, vec2f(cos(turn), sin(turn))));
    c *= mix(0.22, 1.0, smoothstep(0.5, 1.1, slot));
    let well = under * 0.35;
    return mix(c, well, smoothstep(3.6, 4.4, r));
}

// Steel round the glass. `d` is the distance out from the glass.
fn bezel(p: vec2f, d: f32, width: f32, centre: vec2f, half: vec2f) -> vec3f {
    let t = clamp(d / width, 0.0, 1.0);
    let rel = p - centre;
    var v = mix(0.215, 0.125, clamp(rel.y / half.y * 0.5 + 0.5, 0.0, 1.0));
    v += (hash(vec2f(floor(p.y * 2.0), floor(p.x / 46.0))) - 0.5) * 0.022;
    // Lit from above and the left: the outer lip catches it, the inner falls away.
    let side = select(sign(rel.y), sign(rel.x), abs(rel.x) / half.x > abs(rel.y) / half.y);
    v += (1.0 - smoothstep(0.0, 0.14, 1.0 - t)) * select(0.15, -0.07, side > 0.0);
    v *= mix(0.40, 1.0, smoothstep(0.0, 0.30, t));
    var c = grey(v);
    let m = half + width * 0.5;
    for (var i = 0; i < 4; i++) {
        let s = vec2f(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0;
        c = bolt(p, centre + s * m, 0.7 + f32(i) * 1.9, c);
    }
    return c;
}

fn tube(p: vec2f) -> vec4f {
    let size = u.size.xy;
    let scale = u.size.w;
    let time = u.size.z;
    let half = u.glass.zw * 0.5;
    let c = (p - u.glass.xy) / half - 1.0;
    // The same bow as Layout::through_glass.
    let q = c * (1.0 + u.tube.x * c.yx * c.yx);

    let edge = -box(q * half, half, 12.0 * scale * min(1.0, u.room.y));
    let inside = clamp(edge + 0.5, 0.0, 1.0);
    if inside <= 0.0 { return vec4f(0.0); }

    let at = u.glass.xy + (q * 0.5 + 0.5) * u.glass.zw;
    let uv = at / size;

    // The three guns never quite agree away from the middle of the tube.
    let miss = c * length(c) * u.tube.w * 1.3 * scale / size;
    var light = to_linear(vec3f(
        textureSampleLevel(picture, linear, uv + miss, 0.0).r,
        textureSampleLevel(picture, linear, uv, 0.0).g,
        textureSampleLevel(picture, linear, uv - miss, 0.0).b));

    light = max(light, textureSampleLevel(memory, linear, uv, 0.0).rgb * u.light.w * 0.55);
    light += textureSampleLevel(halo, linear, uv, 0.0).rgb * u.tube.z * 0.75;

    // An interface left on for years leaves its own ghost.
    let ghost = 1.0 - smoothstep(0.0, 1.0, length((q * 0.5 + 0.5 - vec2f(0.5, 0.12)) * vec2f(1.0, 1.5)));
    light += PHOSPHOR * ghost * 0.010;

    // Scanlines stay on the pixel grid, so the curve cannot make them crawl.
    let pitch = max(round(3.0 * scale), 3.0);
    let dark = step(floor(p.y) - floor(floor(p.y) / pitch) * pitch, max(round(scale), 1.0) - 0.5);
    light *= 1.0 + u.tube.y * 0.16 - dark * u.tube.y * 0.50;

    for (var i = 0; i < 8; i++) {
        let tear = u.tears[i];
        if tear.z > 0.0 {
            let dy = ((q.y * 0.5 + 0.5) - tear.x) * u.glass.w / (tear.y * scale);
            let band = exp(-dy * dy * 2.5);
            let streak = noise(vec2f(at.x * 0.012 + time * 31.0, floor(at.y / scale)));
            light += mix(PHOSPHOR, ALARM, tear.w) * band * tear.z * (0.35 + 0.65 * streak);
        }
        let speck = u.specks[i];
        if speck.w > 0.0 {
            let d = abs(at - u.glass.xy - speck.xy * u.glass.zw) / scale;
            if max(d.x, d.y) < speck.z { light += PHOSPHOR * 0.8 + 0.03; }
        }
    }

    let grain = hash(floor(p / scale) + fract(time * vec2f(7.13, 3.77)) * 641.0) - 0.5;
    light += grain * u.light.x * (0.006 + light * 0.16);

    light *= 1.0 - u.light.z * 0.42 * pow(dot(c, c) * 0.5, 1.4);
    light *= u.light.y;
    // The tube sits back from the steel.
    light *= mix(0.35, 1.0, smoothstep(0.0, 16.0 * scale, edge));
    light += ALARM * u.room.w * 0.30 * (1.0 - smoothstep(0.0, 90.0 * scale, edge));
    // Whatever light is left in the room, on the glass.
    let sheen = smoothstep(0.35, 0.0, abs(c.x * 0.45 + c.y + 0.92)) * 0.0035 * min(1.0, u.room.y);
    light += vec3f(sheen) * vec3f(0.8, 1.0, 0.9);
    return vec4f(max(light, vec3f(0.0)), inside);
}

fn strip(p: vec2f, r: vec4f) -> vec3f {
    let uv = p / u.size.xy;
    var c = to_linear(textureSampleLevel(picture, linear, uv, 0.0).rgb);
    c += textureSampleLevel(halo, linear, uv, 0.0).rgb * u.tube.z * 0.6;
    let pitch = max(round(3.0 * u.size.w), 3.0);
    let y = floor(p.y - r.y);
    return c * (1.0 - 0.28 * step(y - floor(y / pitch) * pitch, 0.5));
}

@fragment
fn fs(@builtin(position) frag: vec4f) -> @location(0) vec4f {
    let p = frag.xy;
    let scale = u.size.w;
    var c: vec3f;

    if p.y < u.room.x {
        c = hazard(p / scale);
        // A black seam under the tape.
        c *= step(1.5 * scale, u.room.x - p.y);
    } else if p.y >= u.status.y && p.y < u.status.y + u.status.w {
        c = strip(p, u.status);
    } else if u.plant.w > 0.0 && p.y >= u.plant.y {
        c = strip(p, u.plant);
    } else {
        let half = u.glass.zw * 0.5;
        let centre = u.glass.xy + half;
        let width = u.room.y;
        let d = box(p - centre, half, 0.0);
        c = vec3f(0.0);
        if width > 0.0 && d > 0.0 {
            let out = box(p - centre, half + width, 3.0 * scale);
            if out > 0.0 {
                c = concrete(p / scale, u.size.y / scale);
                // The housing stands proud of the wall and shades it.
                c *= mix(0.25, 1.0, smoothstep(0.0, 9.0 * scale, out));
                c *= step(1.5 * scale, out);
            } else {
                c = bezel(p / scale, d / scale, width / scale, centre / scale, half / scale);
            }
            // Light from the tube spills onto what holds it.
            let near = clamp(p, u.glass.xy + 8.0 * scale, u.glass.xy + u.glass.zw - 8.0 * scale);
            let spill = textureSampleLevel(halo, linear, near / u.size.xy, 0.0).rgb;
            let reach = 1.0 - smoothstep(0.0, width * 1.8, d);
            c += (spill * 0.16 * u.tube.z * u.light.y + ALARM * u.room.w * 0.05) * reach * (0.4 + 8.0 * c);
        }
        let t = tube(p);
        // Corners the tube does not reach are the dark inside the housing.
        if d <= 0.0 { c = t.rgb * t.a; }
    }

    c *= mix(0.78, 1.0, u.room.z);
    // Roll bright light off softly rather than clipping it.
    c = c / (1.0 + max(c - 0.8, vec3f(0.0)) * 0.6);
    var v = pow(clamp(c, vec3f(0.0), vec3f(1.0)), vec3f(1.0 / GAMMA));
    // Dither: the darkest concrete spans only a few of the screen's steps.
    v += (hash(p + 0.5) - 0.5) / 255.0;
    return vec4f(v, 1.0);
}
