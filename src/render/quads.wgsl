// The flat picture: characters and furniture, before the glass.

struct Page { size: vec2f, atlas: vec2f }

@group(0) @binding(0) var<uniform> page: Page;
@group(0) @binding(1) var glyphs: texture_2d<f32>;
@group(0) @binding(2) var linear: sampler;

struct Quad {
    @location(0) rect: vec4f,
    @location(1) uv: vec4f,
    @location(2) color: vec4f,
    @location(3) kind: u32,
}

struct Corner {
    @builtin(position) at: vec4f,
    @location(0) uv: vec2f,
    @location(1) @interpolate(flat) color: vec4f,
    @location(2) @interpolate(flat) kind: u32,
    @location(3) local: vec2f,
    @location(4) @interpolate(flat) size: vec2f,
}

const SOLID = 0u;
const MASK = 1u;
const COLOR = 2u;
const CURL = 3u;
const LAMP = 4u;

@vertex
fn vs(@builtin(vertex_index) i: u32, q: Quad) -> Corner {
    let c = vec2f(f32(i & 1u), f32(i >> 1u));
    let p = q.rect.xy + c * q.rect.zw;
    var out: Corner;
    out.at = vec4f(p.x / page.size.x * 2.0 - 1.0, 1.0 - p.y / page.size.y * 2.0, 0.0, 1.0);
    out.uv = (q.uv.xy + c * q.uv.zw) / page.atlas;
    out.color = q.color;
    out.kind = q.kind;
    out.local = c * q.rect.zw;
    out.size = q.rect.zw;
    return out;
}

// Blending is premultiplied throughout.
@fragment
fn fs(in: Corner) -> @location(0) vec4f {
    let texel = textureSampleLevel(glyphs, linear, in.uv, 0.0);
    var a = in.color.a;
    switch in.kind {
        case MASK: { a *= texel.a; }
        case COLOR: { return texel * a; }
        case CURL: {
            // One full wave per cell, so neighbouring cells join.
            let h = in.size.y;
            let wave = h * 0.5 + sin(in.local.x / in.size.x * 6.2831853) * h * 0.28;
            a *= clamp(h * 0.16 + 0.5 - abs(in.local.y - wave), 0.0, 1.0);
        }
        case LAMP: {
            let r = in.size.x * 0.5;
            a *= clamp(r - length(in.local - r), 0.0, 1.0);
        }
        default: {}
    }
    return vec4f(in.color.rgb * a, a);
}
