struct U {
    ramp: array<vec4<f32>, 5>,
    shape: vec4<f32>, // width, height, corner, time
    look: vec4<f32>,  // fade from, brightness limit, side of the limit, linear surface
    more: vec4<f32>,  // seed x, seed y, grain, screen scale
}

@group(0) @binding(0) var<uniform> u: U;

// The way across the bands (a unit arrow), how far the slopes of the field show as light and shade, and the step the slope
// is measured over.
const ACROSS: vec2<f32> = vec2<f32>(0.8, 0.6);
const SHEEN: f32 = 0.2;
const STEP: f32 = 0.01;

struct Out {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

// One triangle that covers the box.
@vertex
fn vs(@builtin(vertex_index) i: u32) -> Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Out;
    out.uv = p;
    out.pos = vec4<f32>(p.x * 2.0 - 1.0, 1.0 - p.y * 2.0, 0.0, 1.0);
    return out;
}

// Where a point is carried to by three waves, each shorter and lower than the one before and bending it. Only sines: no
// random numbers, so there is nothing that could leave a line in the field.
fn bent(at: vec2<f32>, t: f32) -> vec2<f32> {
    var p = at;
    p += 0.24 * vec2<f32>(sin(2.1 * p.y + 0.50 * t + 0.6), sin(1.7 * p.x - 0.39 * t + 2.4));
    p += 0.13 * vec2<f32>(sin(3.4 * p.y - 0.31 * t + 4.3), sin(2.8 * p.x + 0.55 * t + 1.1));
    p += 0.05 * vec2<f32>(sin(5.9 * p.x + 0.42 * t + 5.2), sin(5.1 * p.y - 0.63 * t + 0.2));
    return p;
}

// How far along the ramp a point is: 0 in the lower left corner, 1 in the upper right one, bent on the way.
fn along(p: vec2<f32>, reach: f32) -> f32 {
    let start = p + u.more.xy;
    return dot(bent(start, u.shape.w) - u.more.xy, ACROSS) / reach + 0.5;
}

// The mixing space back to linear colour (OKLab, Björn Ottosson, public domain).
fn to_linear(lab: vec3<f32>) -> vec3<f32> {
    let root = vec3<f32>(
        lab.x + 0.3963377774 * lab.y + 0.2158037573 * lab.z,
        lab.x - 0.1055613458 * lab.y - 0.0638541728 * lab.z,
        lab.x - 0.0894841775 * lab.y - 1.2914855480 * lab.z,
    );
    let cone = root * root * root;
    return clamp(vec3<f32>(
        dot(cone, vec3<f32>(4.0767416621, -3.3077115913, 0.2309699292)),
        dot(cone, vec3<f32>(-1.2684380046, 2.6097574011, -0.3413193965)),
        dot(cone, vec3<f32>(-0.0041960863, -0.7034186147, 1.7076147010)),
    ), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn encode(c: vec3<f32>) -> vec3<f32> {
    return select(c * 12.92, 1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c > vec3<f32>(0.0031308));
}

fn decode(c: vec3<f32>) -> vec3<f32> {
    return select(c / 12.92, pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c > vec3<f32>(0.04045));
}

// What is left of the whole number `x` after `m`, exactly.
fn rest(x: f32, m: f32) -> f32 {
    return x - m * floor((x + 0.5) / m);
}

// Cubed and cut back to below `m`, in two steps so that no number grows too large to be exact.
fn cubed(x: f32, m: f32) -> f32 {
    return rest(rest(x * x, m) * x, m);
}

// A number from 0 to 1 for a pixel, worked out in whole numbers so that every graphics card gets the same one. Two rounds
// of different lengths, so that the pattern does not come round again within a screen.
fn speck(pixel: vec2<f32>) -> f32 {
    let first = cubed(rest(cubed(rest(pixel.x + 17.0, 251.0), 251.0) + pixel.y, 251.0), 251.0);
    let second = rest(cubed(rest(pixel.y, 241.0), 241.0) + pixel.x * 5.0, 241.0);
    return rest(first + second, 251.0) / 250.0;
}

@fragment
fn fs(in: Out) -> @location(0) vec4<f32> {
    let size = u.shape.xy;
    let aspect = size.x / size.y;
    // The box's middle is nought and its height one.
    let p = vec2<f32>((in.uv.x - 0.5) * aspect, 0.5 - in.uv.y);
    let reach = dot(vec2<f32>(aspect, 1.0), abs(ACROSS));
    let here = along(p, reach);

    // The ramp's colours, one blending into the next.
    let place = clamp(here, 0.0, 1.0) * 4.0;
    var lab = u.ramp[0].xyz;
    for (var i = 0; i < 4; i++) {
        lab = mix(lab, u.ramp[i + 1].xyz, smoothstep(f32(i), f32(i) + 1.0, place));
    }

    // Light and shade: brighter where the waves press the bands together, dimmer where they pull them apart.
    let squeeze = clamp((along(p + ACROSS * STEP, reach) - here) / STEP * reach - 1.0, -1.0, 1.0);
    lab = u.ramp[0].xyz + (lab - u.ramp[0].xyz) * (1.0 + SHEEN * squeeze);

    // Held to the brightness the words over it can stand.
    var lin = to_linear(lab);
    let lum = dot(lin, vec3<f32>(0.2126, 0.7152, 0.0722));
    let cap = u.look.y;
    if u.look.z > 0.0 {
        if lum > cap {
            lin *= cap / lum;
        }
    } else if lum < cap {
        lin = mix(lin, vec3<f32>(1.0), (cap - lum) / max(1.0 - lum, 0.0001));
    }

    // Still grain, the same size on any screen, strongest in the middle tones.
    var color = encode(lin);
    let pixel = floor(in.uv * size / max(u.more.w, 1.0));
    let grain = speck(pixel) + speck(pixel + vec2<f32>(101.0, 67.0)) - 1.0;
    let tone = dot(color, vec3<f32>(0.2126, 0.7152, 0.0722));
    color = clamp(color + grain * u.more.z * (0.45 + 2.2 * tone * (1.0 - tone)), vec3<f32>(0.0), vec3<f32>(1.0));

    // Thinned out at the bottom, and cut to the rounded corner.
    var alpha = 1.0;
    if u.look.x < 1.0 {
        alpha = 1.0 - smoothstep(u.look.x, 1.0, in.uv.y);
    }
    let half = size * 0.5;
    let r = u.shape.z;
    let q = abs(in.uv * size - half) - (half - vec2<f32>(r));
    let dist = length(max(q, vec2<f32>(0.0))) - r;
    alpha *= clamp(0.5 - dist, 0.0, 1.0);

    if u.look.w > 0.5 {
        color = decode(color);
    }
    return vec4<f32>(color, alpha);
}
