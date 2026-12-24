// A player figure (`MaterialExtra::figure`): a robot whose face is a screen behind black
// glass, with silver hair, a white shell, cloth and lamps of its own. `material.glow.w` says
// which of them a surface is (`FigureKind`), `material.figure` how the figure is this frame:
//
//  0      x time (s), y the screen's power (0..1), z glitch (0..1), w how bright the eyes are
//  1      rgb the eyes' colour (linear), w the boot scan (0..1, 1: done)
//  2 3 4  the left eye:  offset xy, scale xy | top lid, its slant (+ lower at the nose), bottom
//         lid, arch (a happy eye, open below) | hollow (0 solid..1 a ring), the lid's bar,
//         lashes, tilt
//  5 6 7  the right eye, alike
//  8      x the big X, y a drop of sweat, z a warning sign, w both eyes as small crosses
//  9      the model's turn in the world (a quaternion)
//  10     xyz between the eyes, w how much light the eyes throw on the figure itself
//  11     xyz where the face looks, w how far the eyes are open (0..1)
//  12     xyz the headband's lamps, w their brightness
//  13     xyz the syringe at the tail's end, w its brightness
//  14     xyz the head's up, w how far the mouth is open (0..1)
//  15     xyz the head's middle, w the figure's number (not for the shader)
//
// (xyz places and directions in the model's frame, that of `in.local`)

const FIG_VISOR: i32 = 1;
const FIG_HAIR: i32 = 2;
const FIG_CLOTH: i32 = 3;
const FIG_LAMP: i32 = 4;
const FIG_SHELL: i32 = 5;
const FIG_DARK: i32 = 6;
const FIG_MOUTH: i32 = 7;
const FIG_TEETH: i32 = 8;

// The face's own units: the eyes' middles are this far from the face's, and this is an
// eye's half size.
const EYE_X: f32 = 0.0485;
const EYE_R: vec2<f32> = vec2<f32>(0.0194, 0.0385);

fn figure_kind() -> i32 {
    return i32(select(0.0, max(material.glow.w, 0.0), RICH) + 0.5);
}

// What `figure_surface` had to do with at this point, for what is laid on it later
// (`figure_screen`'s glass, `figure_own_light`): the normal and the way to the eye (world), the
// point (model), the colour it answered, and whether there is any (not in the plain pictures).
var<private> fig_n: vec3<f32>;
var<private> fig_v: vec3<f32>;
var<private> fig_at: vec3<f32>;
var<private> fig_albedo: vec3<f32>;
var<private> fig_seen: bool;

fn fig_hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let k = q + vec2<f32>(dot(q, q.yx + vec2<f32>(33.33)));
    return fract((k.x + k.y) * k.x);
}

// Smooth noise along x, a little different every step of y.
fn fig_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = mix(fig_hash(i), fig_hash(i + vec2<f32>(1.0, 0.0)), u.x);
    let b = mix(fig_hash(i + vec2<f32>(0.0, 1.0)), fig_hash(i + vec2<f32>(1.0, 1.0)), u.x);
    return mix(a, b, u.y);
}

fn fig_rot(q: vec4<f32>, v: vec3<f32>) -> vec3<f32> {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

// A world direction in the figure's own frame.
fn fig_to_model(v: vec3<f32>) -> vec3<f32> {
    let q = material.figure[9];
    if (dot(q, q) < 0.5) {
        return v;
    }
    return fig_rot(vec4<f32>(-q.xyz, q.w), v);
}

fn fig_segment(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>) -> vec2<f32> {
    let ab = b - a;
    let t = clamp(dot(p - a, ab) / max(dot(ab, ab), 1e-9), 0.0, 1.0);
    return vec2<f32>(length(p - a - ab * t), t);
}

// How much of a pixel a stroke covers: `d` the distance to its outline, `half` half its
// width, `aa` half the edge's softness. A stroke thinner than that is drawn as wide and as much
// fainter, so that a fine line far away neither flickers nor grows.
fn fig_cover(d: f32, half: f32, aa: f32) -> f32 {
    let w = max(half, aa);
    return (1.0 - smoothstep(-aa, aa, d - (w - half))) * half / w;
}

// The distance to an upright oval hardly fuller than an ellipse.
fn fig_oval(p: vec2<f32>, r: vec2<f32>) -> f32 {
    let q = max(abs(p) / r, vec2<f32>(1e-4));
    let e = 2.12;
    let k = pow(pow(q.x, e) + pow(q.y, e), 1.0 / e);
    let g = pow(k, 1.0 - e) * pow(q, vec2<f32>(e - 1.0)) / r;
    return (k - 1.0) / max(length(g), 1e-4);
}

fn fig_smax(a: f32, b: f32, k: f32) -> f32 {
    let h = max(k - abs(a - b), 0.0) / k;
    return max(a, b) + h * h * k * 0.25;
}

// One eye with its lid, brow and the marks at its corner: x how much of the point is lit, y the
// distance to the nearest of it (for the light it spreads), z how deep inside it the point
// lies, w how far down the eye (0 its middle .. 1 its lower end). `side` -1 the left eye, 1
// the right one; `aa` half a pixel on the face.
//
// (as in the show and in the pictures the player picked: the lid cuts the eye along the lower
// edge of a brow, a wedge cut off square at the nose that runs out into a thin tip beyond the
// eye. A lid that hangs - bored, tired - is a hairline across the eye instead, and the brow
// stays up by itself.)
fn fig_eye(face: vec2<f32>, side: f32, a: vec4<f32>, b: vec4<f32>, c: vec4<f32>, aa: f32) -> vec4<f32> {
    // (x outwards on either eye)
    var p = vec2<f32>((face.x - side * EYE_X - a.x) * side, face.y - a.y);
    let cs = cos(c.w);
    let sn = sin(c.w);
    p = vec2<f32>(p.x * cs + p.y * sn, p.y * cs - p.x * sn);
    let r = EYE_R * max(a.zw, vec2<f32>(0.03));
    var d = fig_oval(p, r);
    // (shut to a line: thick at the nose, thin outside, a little longer than the eye is wide)
    let flat_eye = smoothstep(0.62, 0.30, r.y / r.x);
    if (flat_eye > 0.0) {
        let w = r.x * 1.18;
        let u = clamp((p.x + w) / (2.0 * w), 0.0, 1.0);
        let h = r.y * mix(1.05, 0.30, u);
        let sag = 0.10 * r.x * (u * 2.0 - 1.0) * (u * 2.0 - 1.0) * flat_eye;
        let q = vec2<f32>(max(-w - p.x + 0.15 * p.y, p.x - w), abs(p.y - sag) - h);
        d = mix(d, length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0), flat_eye);
    }
    // the lid's edge across the eye: slanting, and turned up a little outside
    let tilt = b.y * r.y / r.x * 0.5;
    let slope = tilt / (1.0 + 0.9 * abs(tilt));
    let out = max(p.x / r.x - 0.4, 0.0);
    let level = r.y * (1.0 - 2.0 * b.x);
    let edge = level + slope * p.x + 0.115 * r.x * out * out;
    let norm = inverseSqrt(1.0 + slope * slope);
    if (b.x > 0.001 || abs(b.y) > 0.001) {
        d = fig_smax(d, (p.y - edge) * norm, 0.0010);
    }
    let bend = 0.13 * r.x * smoothstep(0.05, 0.17, b.z);
    if (b.z > 0.001) {
        d = fig_smax(d, -(p.y + r.y * (1.0 - 2.0 * b.z)) + bend * (1.0 - p.x * p.x / (r.x * r.x)), 0.0012);
    }
    // a happy eye: the oval closes into an arch, a stroke open below, thinner at its ends
    if (b.w > 0.001) {
        let q = p + vec2<f32>(0.0, r.y * 0.34);
        let bow = vec2<f32>(r.x * 0.98, r.y * 0.62);
        let e = vec2<f32>(q.x, max(q.y, 0.0));
        let k = clamp(q.y / bow.y, 0.0, 1.0);
        let over = abs(fig_oval(e, bow)) - mix(0.0016, 0.0056, k);
        let ends = length(vec2<f32>(abs(q.x) - bow.x, q.y)) - 0.0016;
        d = mix(d, select(over, ends, q.y < 0.0), smoothstep(0.0, 1.0, b.w));
    }
    // hollow: a fine ring, a little heavier below
    let rim = mix(0.0040, 0.0064, smoothstep(0.1, 0.95, -p.y / r.y));
    d = mix(d, max(d, -(d + rim)), smoothstep(0.0, 1.0, c.x));
    // (so far away that the ring is thinner than a pixel it keeps its light)
    var lit = mix(1.0 - smoothstep(-aa, aa, d), fig_cover(d, rim * 0.5, aa), smoothstep(0.0, 1.0, c.x));
    var near = d;
    if (c.y > 0.01) {
        // the upper lid: a stroke of its own, a thick block cut square at the nose, thinner and
        // thinner across the eye and to a point behind it; heavier and longer in a rage
        let rage = smoothstep(0.25, 0.8, b.y);
        let x0 = -1.52 * r.x;
        let x1 = mix(1.72, 2.60, rage) * r.x;
        let u = clamp((p.x - x0) / (x1 - x0), 0.0, 1.0);
        let thick = c.y * (0.0008 + mix(0.0098, 0.0136, rage) * pow(1.0 - u, 1.35));
        // (lying on the eye it overlaps it, so that the two are one shape)
        let foot = edge - 0.0018 * c.y * (1.0 - u);
        let q = vec2<f32>(max(x0 - p.x + 0.12 * (p.y - foot), p.x - x1), abs(p.y - foot - thick * 0.5) * norm - thick * 0.5);
        let lid = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0);
        lit = max(lit, fig_cover(lid, thick * 0.5, aa));
        near = min(near, lid + (1.0 - c.y) * 0.004);
        // the brow over it, once the lid hangs low enough to leave it; in a rage they are one
        let brow = c.y * smoothstep(0.28, 0.42, b.x) * (1.0 - smoothstep(0.22, 0.50, abs(b.y)));
        if (brow > 0.01) {
            let w0 = -1.12 * r.x;
            let w1 = 1.42 * r.x;
            let k = clamp((p.x - w0) / (w1 - w0), 0.0, 1.0);
            let half = brow * 0.5 * mix(0.0082, 0.0012, smoothstep(0.30, 0.50, k) * (0.82 + 0.18 * k));
            let y = 0.76 * r.y + 0.6 * slope * p.x + half - 0.12 * r.x * max(k - 0.35, 0.0) * k;
            let e = vec2<f32>(max(w0 - p.x, p.x - w1), abs(p.y - y) - half);
            let stroke = length(max(e, vec2<f32>(0.0))) + min(max(e.x, e.y), 0.0);
            lit = max(lit, fig_cover(stroke, half, aa) * smoothstep(0.0, 0.3, brow));
            near = min(near, stroke + 0.0010 + (1.0 - brow) * 0.004);
        }
    }
    // the lower lid, where it comes up: a fine stroke under the cut, longer than the eye is wide
    let low = smoothstep(0.09, 0.17, b.z);
    if (low > 0.01) {
        let along = abs(p.x) / (1.50 * r.x);
        let half = low * 0.0015 * (1.0 - 0.80 * along * along);
        let y = -r.y * (1.0 - 2.0 * b.z) + bend * (1.0 - 2.25 * along * along) + 0.0004;
        let stroke = length(max(vec2<f32>(abs(p.y - y) - half, (along - 1.0) * 1.50 * r.x), vec2<f32>(0.0)));
        lit = max(lit, fig_cover(abs(p.y - y) - half, half, aa) * step(along, 1.0));
        near = min(near, stroke + 0.0010);
    }
    // strokes at the lower outer edge, bent like it: a single long one (startled, uneasy), or
    // three short ones, each less than the last (a shock, a rage). They hardly glow.
    if (c.z > 0.02) {
        let many = smoothstep(1.0, 2.0, c.z * 3.0);
        for (var k = 0; k < 3; k = k + 1) {
            let on = clamp(c.z * 3.0 - f32(k), 0.0, 1.0);
            if (on <= 0.0) {
                break;
            }
            let q = r + vec2<f32>(0.0058 + 0.0036 * f32(k));
            let mid = mix(-0.98, -0.90 + 0.06 * f32(k), many);
            let span = mix(0.52, 0.30 - 0.06 * f32(k), many);
            let th = clamp(atan2(p.y / q.y, p.x / q.x), mid - span, mid + span);
            let along = (th - mid) / span;
            let half = mix(0.00165, 0.00115, many) * on * (1.0 - 0.92 * along * along);
            let mark = length(p - q * vec2<f32>(cos(th), sin(th))) - half;
            lit = max(lit, 0.86 * fig_cover(mark, half, aa));
            near = min(near, mark + 0.0055);
        }
    }
    return vec4<f32>(lit, near, -near, clamp(-p.y / r.y, 0.0, 1.0));
}

fn fig_cross(p: vec2<f32>, half: vec2<f32>, thick: f32, grow: f32) -> f32 {
    let h = half * grow;
    let a = fig_segment(p, -h, h);
    let b = fig_segment(p, vec2<f32>(-h.x, h.y), vec2<f32>(h.x, -h.y));
    // (the strokes a little thicker in the middle)
    return min(a.x - thick * (1.0 - 0.35 * abs(a.y * 2.0 - 1.0)), b.x - thick * (1.0 - 0.35 * abs(b.y * 2.0 - 1.0)));
}

// The face's point (x to its right, y up, 0 between the eyes) behind a point of the glass.
// The visor's texture coordinates are laid on it from the front.
fn fig_face_point(uv: vec2<f32>) -> vec2<f32> {
    return vec2<f32>((uv.x - 0.5) * 0.30, 0.98 + (1.0 - uv.y) * 0.30 - 1.117);
}

// What the screen behind the glass shows: rgb its light (1: a white screen's, with what the
// glass scatters of it), a how much of the point is lit. `view` the way to the eye in the
// model's frame, `px` a pixel's width on the face, `spread` how much light the glass scatters.
fn fig_picture(uv: vec2<f32>, view: vec3<f32>, px: f32, spread: f32) -> vec4<f32> {
    let st = material.figure[0];
    if (st.y <= 0.001) {
        return vec4<f32>(0.0);
    }
    let fwd = material.figure[11].xyz;
    let up = material.figure[14].xyz;
    let right = cross(fwd, up);
    var p = fig_face_point(uv);
    // (the picture lies a few millimetres under the glass)
    let vn = max(dot(view, fwd), 0.3);
    p = p - vec2<f32>(dot(view, right), dot(view, up)) / vn * 0.0035;
    let t = st.x;
    // a glitch: rows of the picture slip sideways
    if (st.z > 0.001) {
        let row = floor(p.y * 130.0 + 40.0);
        let beat = floor(t * 17.0);
        let h = fig_hash(vec2<f32>(row, beat));
        let on = step(0.62, fig_hash(vec2<f32>(floor(row / 3.0) + 7.0, beat + 3.0)));
        p.x = p.x + (h - 0.5) * 0.055 * st.z * on;
    }
    let fx = material.figure[8];
    let eyes = 1.0 - smoothstep(0.0, 0.5, fx.x);
    // (wider than a pixel at any distance: from afar the eyes are two soft points)
    let aa = clamp(px * 0.75, 0.0003, 0.02);
    var d = 1e3;
    var eye = vec4<f32>(0.0, 1e3, -1e3, 0.0);
    if (eyes > 0.0 && fx.w < 0.5) {
        let l = fig_eye(p, -1.0, material.figure[2], material.figure[3], material.figure[4], aa);
        let r = fig_eye(p, 1.0, material.figure[5], material.figure[6], material.figure[7], aa);
        eye = select(r, l, l.y < r.y);
        eye.x = max(l.x, r.x) * eyes;
        eye.y = eye.y + (1.0 - eyes) * 0.03;
    }
    if (fx.w >= 0.5) {
        let g = smoothstep(0.5, 1.0, fx.w);
        let l = fig_cross(p - vec2<f32>(-EYE_X, 0.0) - material.figure[2].xy, vec2<f32>(0.020, 0.020), 0.0052, g);
        let r = fig_cross(p - vec2<f32>(EYE_X, 0.0) - material.figure[5].xy, vec2<f32>(0.020, 0.020), 0.0052, g);
        d = min(d, min(l, r));
    }
    if (fx.x > 0.02) {
        d = min(d, fig_cross(p - vec2<f32>(0.0, 0.004), vec2<f32>(0.076, 0.043), 0.0088, smoothstep(0.1, 1.0, fx.x)));
    }
    if (fx.y > 0.01) {
        // a drop of sweat, sliding down at the temple
        let slide = fract(t * 0.45);
        let q = p - vec2<f32>(0.092, 0.050 - 0.020 * slide);
        let s = 0.0085 * fx.y * smoothstep(0.0, 0.15, slide) * smoothstep(1.0, 0.8, slide);
        let neck = clamp((q.y + s * 0.2) / max(s * 2.4, 1e-4), 0.0, 1.0);
        d = min(d, length(vec2<f32>(q.x, q.y - clamp(q.y, 0.0, s * 2.0))) - s * (1.0 - 0.9 * neck));
    }
    if (fx.z > 0.01) {
        // a warning sign: a triangle with an exclamation mark, blinking
        let q = p - vec2<f32>(0.0, 0.052);
        let k = 0.013 * fx.z;
        let e = max(abs(q.x) * 0.866 + q.y * 0.5, -q.y) - k * 0.62;
        let mark = min(fig_segment(q, vec2<f32>(0.0, k * 0.42), vec2<f32>(0.0, -k * 0.10)).x - k * 0.13, length(q - vec2<f32>(0.0, -k * 0.40)) - k * 0.13);
        let on = step(0.35, fract(t * 2.6));
        d = min(d, max(e, -mark) + (1.0 - on));
    }
    let lit = max(1.0 - smoothstep(-aa, aa, d), eye.x);
    d = min(d, eye.y);
    // light scattered in the glass round what is lit: strong right at the edge, soon gone
    let o = max(d, 0.0);
    let halo = spread * (0.30 * exp(-o / 0.0030) + 0.070 * exp(-o / 0.0105));
    let col = material.figure[1].rgb;
    // nearly white and warm inside, a breath of salmon towards the lower end; the colour
    // itself is left at the very edge and in the halo
    let white = mix(mix(col, vec3<f32>(1.0), 0.62), vec3<f32>(1.0, 0.62, 0.40), 0.75 * eye.w * eye.w * step(eye.y, 0.0));
    let core = mix(mix(col, vec3<f32>(1.0), 0.30), white, smoothstep(0.0, 0.0016, -d));
    // a screen's fine rows and dots, seen from near only
    let near = 1.0 - smoothstep(0.0003, 0.0009, px);
    let cell = p / 0.0021;
    let dots = 0.5 - 0.5 * cos(cell * 2.0 * PI);
    let grid = mix(1.0, 0.90 + 0.16 * sqrt(max(dots.x * dots.y, 0.0)), near);
    // a slow brighter band running down, as on a filmed screen
    let band = 1.0 + 0.05 * smoothstep(0.86, 1.0, fract(p.y * 3.2 + t * 0.23)) + 0.015 * sin(t * 47.0);
    var rgb = core * lit * grid * band + col * vec3<f32>(0.95, 1.0, 1.6) * halo * (1.0 - lit);
    // the boot: a line runs down the dark screen, the picture stands above it
    let boot = material.figure[1].w;
    if (boot < 0.999) {
        let y = mix(0.085, -0.075, boot);
        let line = exp(-abs(p.y - y) / 0.0016) * smoothstep(0.125, 0.09, abs(p.x));
        rgb = rgb * smoothstep(y - 0.001, y + 0.004, p.y) + col * line * 0.9;
    }
    return vec4<f32>(rgb * st.w * st.y / 2.6, lit * st.y);
}

// The head's up in the world.
fn fig_up() -> vec3<f32> {
    let q = material.figure[9];
    return select(fig_rot(q, material.figure[14].xyz), material.figure[14].xyz, dot(q, q) < 0.5);
}

// The visor's normal (world) at `at` (model), taken as one smooth bowl round the head.
fn fig_bowl(at: vec3<f32>) -> vec3<f32> {
    let fwd = material.figure[11].xyz;
    let up = material.figure[14].xyz;
    let right = cross(fwd, up);
    let o = at - material.figure[15].xyz + fwd * 0.034;
    let bowl = right * dot(o, right) / 0.0289 + fwd * dot(o, fwd) / 0.0225 + up * dot(o, up) / 0.0320;
    let q = material.figure[9];
    return normalize(select(fig_rot(q, bowl), bowl, dot(q, q) < 0.5));
}

// What the visor mirrors of the street (radiance, for a sky of 1), by the reflection `r` in the
// world: lighter fronts and gaps of sky standing round it as upright strips with soft edges,
// the open sky above. They stand still in the world, so they slide over the glass as it or the
// eye moves. `px` as in `figure_screen`. (The sky probe has none of that: its even sky lay on
// the black glass as a grey film.)
//
// `at` the point (model), `n` and `v` the normal and the way to the eye (world). The strips go by
// the glass as one smooth bowl round the head - over the mesh's own normals, which jump a little
// from triangle to triangle, their edges ran in zigzags. Where the mesh turns up, close above the
// plate of the face, the glass mirrors the plate's white edge: a narrow shining rim.
fn fig_street(at: vec3<f32>, n: vec3<f32>, v: vec3<f32>, px: f32) -> f32 {
    let r = reflect(-v, fig_bowl(at));
    let turn = atan2(r.y, r.x) / (2.0 * PI) * 10.0;
    let soft = 0.022 + px * 45.0;
    var sum = 0.0;
    for (var k = -1; k < 2; k = k + 1) {
        let i = floor(turn) + f32(k);
        let h = fig_hash(vec2<f32>(i - 10.0 * floor(i / 10.0) + 3.0, 5.0));
        let g = fract(h * 57.31);
        // (a strip leans a little, as things do in a curved glass)
        let x = abs(turn - i - 0.30 - 0.40 * h + 0.10 * (g - 0.5) * r.z);
        let wide = 0.06 + 0.13 * g;
        let top = 0.28 + 0.38 * h;
        sum = sum + step(0.48, fract(h * 9.7)) * (0.40 + 0.60 * g) * (1.0 - smoothstep(wide - soft, wide + soft, x)) * smoothstep(top + 0.05 + soft, top - 0.05 - soft, r.z);
    }
    let above = smoothstep(-0.72 - soft, -0.45 + soft, r.z);
    return sum * above * mix(0.45, 1.0, smoothstep(-0.6, 0.3, r.z)) * (1.0 - smoothstep(0.10, 0.45, soft)) + 0.55 * smoothstep(0.36, 0.62, dot(n, fig_up()));
}

// The visor as it is seen: the picture behind the glass and what the glass mirrors, on the
// scale of `figure_scale` (which the light of the picture is not to follow: a screen that
// burns brighter the darker the street is flooded the whole face at night).
fn figure_screen(uv: vec2<f32>, view: vec3<f32>, px: f32) -> vec4<f32> {
    let night = clamp(camera.sun_color.w, 0.0, 1.0);
    let s = fig_picture(uv, view, px, mix(0.27, 0.27, night));
    var rgb = s.rgb * mix(4.4, 3.6, night);
    if (fig_seen) {
        let nv = clamp(dot(fig_n, fig_v), 0.0, 1.0);
        let fresnel = 0.045 + 0.60 * pow(1.0 - nv, 4.0);
        let sky = sh_irradiance(normalize(fig_n * vec3<f32>(1.0, 1.0, 0.0) + vec3<f32>(0.0, 0.0, 0.7))) / PI * enh.exposure.x;
        rgb = rgb + sky * fresnel * 3.8 * fig_street(fig_at, fig_n, fig_v, px) * (1.0 - s.a);
    }
    return vec4<f32>(rgb / figure_scale(), s.a);
}

// The light the figure's own eyes, lamps and syringe throw on a point of it (irradiance over
// pi, on the scale of `figure_screen`). `p` and `n` in the model's frame.
fn figure_own_light(p: vec3<f32>, n: vec3<f32>, kind: i32) -> vec3<f32> {
    if (kind == FIG_MOUTH) {
        return vec3<f32>(0.0);
    }
    // (paler than the picture itself: what is lit white behind the glass lights white)
    let col = mix(material.figure[1].rgb, vec3<f32>(1.0), 0.22);
    var e = vec3<f32>(0.0);
    let eyes = material.figure[10];
    if (eyes.w > 0.001) {
        let fwd = material.figure[11].xyz;
        let right = cross(fwd, material.figure[14].xyz);
        for (var k = 0; k < 2; k = k + 1) {
            let at = eyes.xyz + right * (f32(k) * 2.0 - 1.0) * 0.0616;
            let d = at - p;
            let d2 = max(dot(d, d), 1e-6);
            let l = d * inverseSqrt(d2);
            // (the screen shines forwards; hair in front of it is lit through from behind)
            let out = clamp(dot(-l, fwd) * 0.8 + 0.30, 0.0, 1.0);
            let on = select(clamp(dot(n, l) * 0.85 + 0.15, 0.0, 1.0), abs(dot(n, l)) * 0.35 + 0.2, kind == FIG_HAIR);
            e = e + col * (eyes.w * 0.0034 * out * on / (d2 + 0.0042));
        }
    }
    let lamps = material.figure[12];
    if (lamps.w > 0.001) {
        let d = lamps.xyz - p;
        let d2 = max(dot(d, d), 1e-6);
        e = e + col * (lamps.w * 0.0011 * clamp(dot(n, d * inverseSqrt(d2)) * 0.7 + 0.3, 0.0, 1.0) / (d2 + 0.006));
        if (kind == FIG_HAIR || kind == FIG_DARK) {
            // (the hair and the headband's own frame lie right at them: each of the five lamps
            // lights what is round it, as bright as it is itself)
            let fwd = material.figure[11].xyz;
            let up = material.figure[14].xyz;
            let right = cross(fwd, up);
            let each = floor(max(material.figure[1].w - 1.0, 0.0) + 0.5);
            var at = array<vec3<f32>, 5>(
                vec3<f32>(-0.207, -0.027, -0.0615), vec3<f32>(-0.127, 0.003, 0.0365), vec3<f32>(0.0, 0.016, 0.0835),
                vec3<f32>(0.127, 0.003, 0.0365), vec3<f32>(0.207, -0.027, -0.0615));
            var base = 1.0;
            for (var k = 0; k < 5; k = k + 1) {
                let digit = floor(each / base) - 25.0 * floor(each / (base * 25.0));
                base = base * 25.0;
                let level = select(lamps.w, digit * 0.136, each > 0.5);
                let o = lamps.xyz + right * at[k].x + fwd * at[k].y + up * at[k].z - p;
                let o2 = max(dot(o, o), 1e-6);
                let near = 0.0024 / (o2 + 0.0024);
                e = e + col * (level * 3.0 * near * near * clamp(dot(n, o * inverseSqrt(o2)) * 0.5 + 0.5, 0.0, 1.0));
            }
        }
    }
    let tip = material.figure[13];
    if (tip.w > 0.001) {
        let d = tip.xyz - p;
        let d2 = max(dot(d, d), 1e-6);
        e = e + col * (tip.w * 0.0016 * clamp(dot(n, d * inverseSqrt(d2)) * 0.8 + 0.2, 0.0, 1.0) / (d2 + 0.003));
    }
    // (in a black night the exposure would have it flood hair and clothes: the darker the street,
    // the less of that)
    e = e * mix(1.0, 0.8 / figure_scale(), 0.75) * select(1.0, 0.62, kind == FIG_HAIR);
    if (kind == FIG_DARK && fig_seen) {
        // (black and glossy: what it shows of a lamp beside it is a sheen, not its colour)
        e = e * 0.080 / max(fig_albedo.g, 0.002);
    }
    if (fig_seen && (kind == FIG_SHELL || kind == FIG_CLOTH)) {
        // the light from behind along the outline: the shell's satin takes it up broadly, the
        // cloth's fluff as a thin seam (irradiance, as the rest: over what the caller lays on it)
        let nv = clamp(dot(fig_n, fig_v), 0.0, 1.0);
        let rim = pow(1.0 - nv, 3.0) * select(0.30, 0.045, kind == FIG_CLOTH) + select(0.0, 0.006 * (1.0 - nv), kind == FIG_CLOTH);
        let back = sh_irradiance(normalize(fig_n - fig_v * 0.8 + vec3<f32>(0.0, 0.0, 0.25))) / PI * enh.exposure.x;
        e = e + back * rim / (max(fig_albedo, vec3<f32>(0.004)) * figure_scale() * 0.38);
    }
    return e;
}

// How much light the teeth see: behind shut lips hardly any, in an open mouth as much as the
// plate of the face, whose colour they have.
fn fig_teeth() -> f32 {
    return mix(0.10, 1.0, smoothstep(0.03, 0.22, material.figure[14].w));
}

struct FigSurface {
    albedo: vec3<f32>,
    rough: f32,
    n: vec3<f32>,
    f0: f32,
    // along the hair (world), 0 elsewhere
    tangent: vec3<f32>,
    // how much of the highlight a strand takes, and where along itself
    strand: f32,
    // how much of the highlight is left (none at a lock's very ends, where its few narrow
    // triangles each turn the strands their own way)
    gloss: f32,
};

// The surface of kind `kind` in place of what its texture and factors make it.
fn figure_surface(kind: i32, world: vec3<f32>, local: vec3<f32>, uv: vec2<f32>, n_in: vec3<f32>, v: vec3<f32>, albedo: vec3<f32>, rough: f32) -> FigSurface {
    var s: FigSurface;
    s.albedo = albedo;
    s.rough = rough;
    s.n = n_in;
    s.f0 = 0.04;
    s.tangent = vec3<f32>(0.0);
    s.strand = 0.0;
    s.gloss = 0.0;
    let nv = clamp(dot(n_in, v), 0.0, 1.0);
    if (kind == FIG_VISOR) {
        // deep black glass: what it mirrors is `fig_street`'s, of the plain sky only the rim
        s.albedo = vec3<f32>(0.0012, 0.0012, 0.0016);
        s.rough = 0.05;
        s.f0 = 0.012;
        // (the mesh's own normals waver by a few degrees, which a mirror shows as smudges)
        let edge = smoothstep(0.36, 0.62, dot(n_in, fig_up()));
        s.n = normalize(mix(fig_bowl(local), n_in, edge));
        s.rough = 0.05 + 0.25 * edge;
        // the finest scratches, seen from near and only where something shines in it
        let near = 1.0 - smoothstep(0.0004, 0.0012, length(fwidth(uv)));
        if (near > 0.0) {
            let a = uv * mat2x2<f32>(0.94, 0.34, -0.34, 0.94);
            let b = uv * mat2x2<f32>(0.42, -0.91, 0.91, 0.42);
            let line = max(smoothstep(0.93, 1.0, fig_noise(vec2<f32>(a.x * 900.0, a.y * 14.0))), smoothstep(0.94, 1.0, fig_noise(vec2<f32>(b.x * 1100.0, b.y * 17.0 + 5.0))));
            s.rough = s.rough + 0.10 * near * line;
        }
    } else if (kind == FIG_HAIR) {
        let dp1 = dpdx(world);
        let dp2 = dpdy(world);
        let d1 = dpdx(uv);
        let d2 = dpdy(uv);
        // along the lock: the way its texture's u runs over it
        let tu = (dp1 * d2.y - dp2 * d1.y) * sign(d1.x * d2.y - d1.y * d2.x + 1e-20);
        let flat_t = tu - n_in * dot(tu, n_in);
        s.tangent = flat_t * inverseSqrt(max(dot(flat_t, flat_t), 1e-20));
        // strands: fine grooves along it, each finer kind faded out before it shimmers (a unit
        // of v is some 18 cm of hair)
        let w = length(vec2<f32>(d1.y, d2.y));
        let wave = 1.2 * (fig_noise(vec2<f32>(uv.x * 2.3, 3.0)) - 0.5) * 0.02;
        // (mostly even, with thin dark lines between the strands)
        let a = smoothstep(0.05, 0.60, fig_noise(vec2<f32>((uv.y + wave) * 44.0, uv.x * 0.8))) - 0.75;
        let b = smoothstep(0.05, 0.60, fig_noise(vec2<f32>((uv.y + wave) * 104.0 + 9.0, uv.x * 1.1))) - 0.75;
        let c = smoothstep(0.05, 0.60, fig_noise(vec2<f32>((uv.y + wave) * 235.0 + 31.0, uv.x * 1.6))) - 0.75;
        s.strand = 0.20 * a * (1.0 - smoothstep(0.2, 0.8, w * 44.0))
            + 0.62 * b * (1.0 - smoothstep(0.25, 0.85, w * 104.0))
            + 0.62 * c * (1.0 - smoothstep(0.25, 0.85, w * 235.0));
        // (silver is not one grey: from strand to strand a trace warmer, a trace cooler)
        let hue = mix(vec3<f32>(0.965, 1.0, 1.050), vec3<f32>(1.035, 1.0, 0.960), smoothstep(0.25, 0.75, fig_noise(vec2<f32>(uv.y * 9.0 + 4.0, uv.x * 0.7))));
        // (a plain silver grey, neither blue nor white; of the texture nearly nothing: the
        // highlights painted on it stay where they are whatever the light does)
        let silver = vec3<f32>(0.375, 0.382, 0.400);
        // (darker where it comes out of the others, a little at the tips)
        let ends = mix(0.60, 1.0, smoothstep(0.0, 0.22, uv.x)) * mix(0.84, 1.0, smoothstep(1.0, 0.8, uv.x));
        // (each lock darker towards its sides, which sets it off from the next one)
        let round = mix(0.30, 1.0, smoothstep(0.05, 0.75, nv));
        // (and the layers next to the head darker than those over them)
        let under = mix(0.52, 1.0, smoothstep(0.140, 0.180, distance(local, material.figure[15].xyz)));
        s.albedo = silver * hue * ends * round * under * (0.94 + 0.06 * dot(albedo, vec3<f32>(0.9))) * (1.0 + 0.60 * s.strand);
        let side = cross(n_in, s.tangent);
        s.n = safe_normal(n_in + side * s.strand * 0.10);
        s.gloss = smoothstep(0.02, 0.30, uv.x) * smoothstep(1.0, 0.80, uv.x) * under;
        s.rough = 0.42;
        s.f0 = 0.040;
    } else if (kind == FIG_CLOTH) {
        // dull, dark cloth: hardly any shine, a weave seen from near only; its black is never
        // quite black, so that the folds stay to be seen in the shade
        s.albedo = max(albedo, vec3<f32>(0.0095, 0.0095, 0.0118));
        s.rough = max(rough, 0.86);
        s.f0 = 0.022;
        let w = length(fwidth(uv)) * 620.0;
        let seen = 1.0 - smoothstep(0.15, 0.50, w);
        if (seen > 0.0) {
            let q = fract(uv * 620.0) - vec2<f32>(0.5);
            let over = step(0.5, fract((floor(uv.x * 620.0) + floor(uv.y * 620.0)) * 0.5));
            let thread = 1.0 - 3.2 * mix(q.x * q.x, q.y * q.y, over);
            s.albedo = s.albedo * mix(1.0, 0.72 + 0.42 * thread, seen);
        }
    } else if (kind == FIG_SHELL) {
        // a satin white shell: a soft sheen, and shaded towards below as by the ground's and its
        // own shadow, a trace cooler there
        let down = smoothstep(0.35, -0.95, fig_to_model(n_in).z);
        s.albedo = albedo * mix(vec3<f32>(0.97, 0.97, 0.98), vec3<f32>(0.52, 0.54, 0.60), down);
        s.rough = 0.36;
        s.f0 = 0.045;
    } else if (kind == FIG_DARK) {
        // (the headband's frame, the bows, the cables: black, glossy where it is new)
        s.rough = 0.24;
        s.f0 = 0.045;
    } else if (kind == FIG_LAMP) {
        s.albedo = albedo * 0.35;
        s.rough = 0.16;
        s.f0 = 0.05;
    } else if (kind == FIG_MOUTH) {
        // (one even dark: hardly any light comes back out of it)
        s.albedo = vec3<f32>(0.0045, 0.0045, 0.0055);
        s.rough = 0.95;
        s.f0 = 0.0;
    } else if (kind == FIG_TEETH) {
        // behind shut lips they are the dark line between them
        s.albedo = albedo * fig_teeth();
        s.rough = 0.30;
    }
    fig_n = s.n;
    fig_v = v;
    fig_at = local;
    fig_albedo = s.albedo;
    fig_seen = true;
    return s;
}

// The hair's highlight under one light: a soft one in the hair's own colour on the ridge of
// each lock, and over it a narrower white one across the strands (Kajiya and Kay, shifted as
// Scheuermann has it). The way of the strands jumps a little from triangle to triangle, so
// most of the light goes by the normal, which does not.
fn figure_hair_light(t: vec3<f32>, n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, strand: f32, albedo: vec3<f32>) -> vec3<f32> {
    let h = normalize(l + v);
    let a = dot(normalize(t + n * (0.05 + 0.14 * strand)), h);
    let nh = max(dot(n, h), 0.0);
    let across = pow(max(1.0 - a * a, 0.0), 7.0) * nh * nh;
    let ridge = pow(nh, 5.0);
    let facing = clamp(dot(n, l) * 0.75 + 0.25, 0.0, 1.0);
    let streak = max(1.0 + 1.35 * strand, 0.0);
    return (vec3<f32>(0.120) * across * streak + albedo * 0.36 * ridge * streak) * facing;
}

// The highlight of the whole sky on the hair: the band that runs round the head across all
// the locks, as if a wide lamp stood above and a little in front.
fn figure_hair_sky(t: vec3<f32>, n: vec3<f32>, v: vec3<f32>, strand: f32, albedo: vec3<f32>) -> vec3<f32> {
    let l = normalize(vec3<f32>(v.x * 0.55, v.y * 0.55, 1.0));
    return figure_hair_light(t, n, v, l, strand, albedo);
}

// The normal the hair mirrors its surroundings by: turned from the surface's towards the one
// that faces the eye round the strand, so that the reflection stretches along the lock.
fn figure_hair_normal(t: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let across = cross(t, v);
    return safe_normal(mix(n, cross(across, t), 0.22));
}

// How strongly the figure's own light shows beside the day's: `figure_screen` holds its own
// against the metering as every display does, and by day throws little on what is round it.
fn figure_scale() -> f32 {
    return max(enh.exposure.z * 2.0, 0.8);
}

// How bright the headband's lamp at `local` is: each of the five by itself (`figure[1].w` has
// them, the left one first), out of what they are together.
fn figure_lamp_level(local: vec3<f32>) -> f32 {
    let all = material.figure[12];
    let each = floor(max(material.figure[1].w - 1.0, 0.0) + 0.5);
    if (each < 0.5) {
        return all.w;
    }
    let x = dot(local - all.xyz, cross(material.figure[11].xyz, material.figure[14].xyz));
    // (between the lamps' edges)
    let which = i32(x > -0.177) + i32(x > -0.069) + i32(x > 0.069) + i32(x > 0.177);
    var base = 1.0;
    var sum = 0.0;
    var own = 0.0;
    for (var k = 0; k < 5; k = k + 1) {
        let digit = floor(each / base) - 25.0 * floor(each / (base * 25.0));
        base = base * 25.0;
        sum = sum + digit;
        own = select(own, digit, k == which);
    }
    return all.w * own * 5.0 / max(sum, 1.0);
}

// The light of a lamp's own (kind FIG_LAMP): brighter where it is looked straight into.
fn figure_lamp(local: vec3<f32>, tex: vec3<f32>, nv: f32) -> vec3<f32> {
    return fig_lamp(local, tex, nv) * mix(1.85, 1.90, clamp(camera.sun_color.w, 0.0, 1.0)) / figure_scale();
}

fn fig_lamp(local: vec3<f32>, tex: vec3<f32>, nv: f32) -> vec3<f32> {
    let tip = material.figure[13];
    let at_tip = 1.0 - smoothstep(0.16, 0.22, distance(local, tip.xyz));
    let t = material.figure[0].x;
    // the syringe: its liquid moves
    let swirl = fig_noise(vec2<f32>(local.x * 60.0 + t * 0.9, dot(local, vec3<f32>(33.0, 41.0, 47.0)) - t * 0.6));
    let level = mix(figure_lamp_level(local), tip.w * (0.72 + 0.56 * swirl), at_tip);
    let col = material.figure[1].rgb;
    // (white where it is looked straight into, the colour itself left at its edge)
    let core = mix(col, vec3<f32>(1.0, 0.975, 0.83), smoothstep(0.02, 0.55, nv) * 0.94);
    return core * dot(tex, vec3<f32>(0.34)) * level * (0.45 + 0.75 * nv);
}

// The plain pictures' figure (09_vanilla.wgsl): the lit colour with the screen, the lamps and
// their light laid on, held at the screen's white.
fn figure_plain(kind: i32, in_local: vec3<f32>, uv: vec2<f32>, px: f32, n: vec3<f32>, v: vec3<f32>, lit: vec3<f32>, tex: vec3<f32>) -> vec3<f32> {
    let vm = fig_to_model(v);
    let nm = fig_to_model(n);
    let nv = clamp(dot(n, v), 0.0, 1.0);
    if (kind == FIG_VISOR) {
        let glass = camera.sky_color.rgb * (0.035 + 0.45 * pow(1.0 - nv, 4.0)) * fig_street(in_local, n, v, px);
        let s = fig_picture(uv, vm, px, 0.66);
        return min(vec3<f32>(0.002) + glass * (1.0 - s.a) + s.rgb * 1.36, vec3<f32>(1.0));
    }
    if (kind == FIG_LAMP) {
        return min(fig_lamp(in_local, tex, nv) * 0.95, vec3<f32>(1.0));
    }
    let night = clamp(camera.sun_color.w, 0.0, 1.0);
    let own = figure_own_light(in_local, nm, kind) * mix(0.25, 0.8, night);
    let rim = pow(1.0 - nv, 3.0) * 0.18 * camera.sky_color.rgb;
    let seen = select(1.0, fig_teeth(), kind == FIG_TEETH);
    return min((lit + tex * (own + rim)) * seen, vec3<f32>(1.0));
}
