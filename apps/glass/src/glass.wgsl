// One full-window pass: the moving colour field and every glass panel on top of it.
// The panels come from the UI each frame (position, shape, tint), so glass and text never drift apart.

struct Panels {
    // x: time, y: panel count, zw: window size in points
    frame: vec4<f32>,
    // x: blur radius, y: refraction, z: rim light, w: 1 = dark mode
    optics: vec4<f32>,
    // xy: pointer, z: 1 while pressed, w: aurora energy
    pointer: vec4<f32>,
    accent: vec4<f32>,
    palette: array<vec4<f32>, 4>,
    // x, y, width, height
    rects: array<vec4<f32>, 64>,
    // x: corner radius, y: tint strength, z: opacity, w: pointer glow
    shape: array<vec4<f32>, 64>,
    // rgb: tint, a: kind (0 glass, 1 dim layer)
    tint: array<vec4<f32>, 64>,
    // min x, min y, max x, max y
    clip: array<vec4<f32>, 64>,
}

@group(2) @binding(0) var<uniform> u: Panels;

struct FragmentInput {
    @builtin(position) position: vec4<f32>,
    @location(2) uv: vec2<f32>,
}

fn hash(n: f32) -> f32 {
    return fract(sin(n * 127.1) * 43758.5453);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return pow(max(c, vec3(0.0)), vec3(2.2));
}

// The colour field at point p (in points). Smooth flows plus soft lights that the glass can bend.
fn aurora(p: vec2<f32>) -> vec3<f32> {
    let size = u.frame.zw;
    let t = u.frame.x;
    let q = p / size;
    let dark = u.optics.w;
    var col = mix(vec3(0.90, 0.93, 1.0), vec3(0.025, 0.03, 0.075), dark);
    // Four big colour clouds on slow orbits.
    for (var i = 0; i < 4; i++) {
        let f = f32(i);
        let c = vec2(0.5 + 0.42 * sin(t * (0.11 + 0.03 * f) + f * 1.9), 0.5 + 0.40 * cos(t * (0.09 + 0.025 * f) + f * 2.7));
        let d = (q - c) * vec2(size.x / size.y, 1.0);
        let w = exp(-dot(d, d) * (2.2 + 0.5 * f));
        col = mix(col, u.palette[i].rgb, w * mix(0.85, 0.80, dark));
    }
    // The section accent, breathing in one corner.
    let a = (q - vec2(0.82 + 0.06 * sin(t * 0.21), 0.12 + 0.05 * cos(t * 0.17))) * vec2(size.x / size.y, 1.0);
    col = mix(col, u.accent.rgb, exp(-dot(a, a) * 3.0) * 0.75);
    // Silk bands: gentle structure, so refraction at glass edges has something to bend.
    let band = sin(q.x * 9.0 + sin(q.y * 5.0 + t * 0.25) * 1.8 + t * 0.12) * sin(q.y * 7.0 - t * 0.1 + q.x * 3.0);
    col += band * mix(0.035, 0.05, dark) * u.pointer.w;
    // Drifting bokeh lights.
    for (var i = 0; i < 10; i++) {
        let f = f32(i);
        let c = vec2(hash(f + 1.0) + 0.06 * sin(t * (0.2 + hash(f + 7.0) * 0.3) + f), hash(f + 3.0) + 0.07 * cos(t * (0.17 + hash(f + 9.0) * 0.3) + f * 2.0)) * size;
        let r = mix(26.0, 110.0, hash(f + 5.0));
        let d = length(p - c);
        let disc = smoothstep(r, r * 0.9, d) * (0.7 + 0.3 * smoothstep(r * 0.55, r * 0.95, d));
        let tone = mix(u.palette[i % 4].rgb, vec3(1.0), 0.5);
        col += tone * disc * mix(0.12, 0.11, dark) * u.pointer.w;
    }
    return col;
}

fn sd_round_rect(p: vec2<f32>, half: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half + vec2(r);
    return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

@fragment
fn fragment(in: FragmentInput) -> @location(0) vec4<f32> {
    let size = u.frame.zw;
    let p = in.uv * size;
    let dark = u.optics.w;
    var col = aurora(p);
    // How solid the window is here: the open background takes the setting, glass is more solid.
    let window = u.palette[0].a;
    var alpha = window;
    let count = i32(u.frame.y);

    for (var i = 0; i < count; i++) {
        let rect = u.rects[i];
        let shape = u.shape[i];
        let opacity = shape.z;
        if (opacity <= 0.001) { continue; }
        let clip = u.clip[i];
        // How deep the point is inside the panel's clip area. Glass fades out at that edge.
        let inside = min(min(p.x - clip.x, p.y - clip.y), min(clip.z - p.x, clip.w - p.y));
        if (inside < 0.0) { continue; }
        let kind = u.tint[i].a;
        if (kind > 0.5) {
            // A dim layer under a dialog.
            col = mix(col, col * mix(0.75, 0.35, dark), opacity);
            alpha = mix(alpha, 1.0, 0.5 * opacity);
            continue;
        }
        let half = rect.zw * 0.5;
        let center = rect.xy + half;
        let radius = min(shape.x, min(half.x, half.y));
        let d = sd_round_rect(p - center, half, radius);

        if (d > 0.0) {
            // Soft shadow under the glass, a little lower than the panel.
            let ds = sd_round_rect(p - center - vec2(0.0, 7.0), half, radius);
            col *= 1.0 - mix(0.10, 0.30, dark) * exp(-max(ds, 0.0) / 14.0) * opacity * smoothstep(40.0, 0.0, d) * smoothstep(0.0, 26.0, inside);
            continue;
        }

        // Surface normal from the distance field.
        let e = vec2(1.0, 0.0);
        let n = normalize(vec2(
            sd_round_rect(p - center + e.xy, half, radius) - sd_round_rect(p - center - e.xy, half, radius),
            sd_round_rect(p - center + e.yx, half, radius) - sd_round_rect(p - center - e.yx, half, radius)) + vec2(1e-5));
        // The bezel: the last points before the edge act as a lens.
        let bezel = min(22.0, min(half.x, half.y) * 0.8);
        let lens = pow(smoothstep(-bezel, 0.0, d), 2.2);
        let bent = p - n * lens * u.optics.y;

        // Frosted background: a small disc of samples around the bent point.
        var back = vec3(0.0);
        let blur = u.optics.x * (1.0 - 0.6 * lens);
        for (var k = 0; k < 9; k++) {
            let ang = f32(k) * 2.399963;
            let rad = sqrt(f32(k) / 8.0) * blur;
            back += aurora(bent + vec2(cos(ang), sin(ang)) * rad);
        }
        back /= 9.0;
        // Edge dispersion: red and blue split a little where the lens is strong.
        let split = lens * u.optics.y * 0.35;
        back.r = mix(back.r, aurora(bent - n * split).r, 0.6 * lens);
        back.b = mix(back.b, aurora(bent + n * split).b, 0.6 * lens);

        // Glass body.
        let body = mix(vec3(1.0), vec3(0.03, 0.035, 0.07), dark);
        var glass = mix(back, body, u.accent.a);
        let luma = dot(glass, vec3(0.299, 0.587, 0.114));
        glass = mix(vec3(luma), glass, 1.25);
        glass = mix(glass, u.tint[i].rgb, shape.y);

        // Light: a bright rim from the top left, a softer one from the bottom right, a sheen across the top.
        let light = normalize(vec2(-0.6, -0.8));
        let rim = smoothstep(-1.6, -0.2, d);
        let facing = dot(n, light);
        glass += rim * (0.14 + 0.75 * pow(max(facing, 0.0), 1.5) + 0.30 * pow(max(-facing, 0.0), 1.5)) * u.optics.z;
        glass += pow(smoothstep(-bezel * 1.3, 0.0, d), 1.6) * (0.05 + 0.07 * max(facing, 0.0)) * u.optics.z;
        // A soft top-to-bottom falloff, as if lit from above.
        glass *= 1.06 - 0.10 * clamp((p.y - (center.y - half.y)) / max(rect.w, 1.0), 0.0, 1.0);
        let sheen = smoothstep(center.y - half.y + min(half.y, 46.0), center.y - half.y, p.y);
        glass += sheen * 0.035 * u.optics.z;
        // Inner shade at the far edge gives the slab some thickness.
        glass *= 1.0 - 0.10 * lens * max(-facing, 0.0);

        // The pointer leaves a soft pool of light on glass that reacts to it.
        if (shape.w > 0.0) {
            let dp = length(p - u.pointer.xy);
            glass += exp(-dp * dp / 9000.0) * 0.10 * shape.w * (1.0 + 0.6 * u.pointer.z);
        }

        let edge = smoothstep(0.0, -1.2, d);
        let cover = edge * opacity * smoothstep(0.0, 8.0, inside);
        col = mix(col, glass, cover);
        // A pane keeps more of itself than the open background, so text stays easy to read.
        // Coloured glass (a chosen pill, a button) stays nearly solid: its label is white.
        let solid = mix(mix(window, 1.0, 0.55 + 0.35 * u.accent.a), 1.0, shape.y);
        alpha = mix(alpha, max(alpha, solid), cover);
    }

    // A whisper of grain keeps large gradients from banding.
    col += (hash(dot(p, vec2(12.9898, 78.233)) + u.frame.x) - 0.5) * 0.012;
    col = clamp(col, vec3(0.0), vec3(1.0));
    return vec4(to_linear(col), alpha);
}
