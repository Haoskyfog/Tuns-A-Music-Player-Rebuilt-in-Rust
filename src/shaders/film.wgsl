// 宣传片的摄影机：把软件窗口当作空间里的一块板，加上背景、投影和景深
struct Film {
    inverse: mat3x3f,  // 画面坐标 → 窗口坐标（逻辑像素）
    frame: vec4f,      // 画面宽高, 时间, 像素风 0 / 磨砂风 1
    window: vec4f,     // 窗口宽高（逻辑像素）, 圆角, 景深强度
    light: vec4f,      // （未用）, 闪光, 片头片尾底色的程度, 窗口显现程度
    back_dark: vec4f,
    back_light: vec4f,
    paper: vec4f,
};
@group(0) @binding(0) var<uniform> film: Film;
@group(0) @binding(1) var app: texture_2d<f32>;
@group(0) @binding(2) var words: texture_2d<f32>;
@group(0) @binding(3) var smooth_sampler: sampler;

@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
}

fn bayer(p: vec2f) -> f32 {
    var x = u32(p.x) & 7u;
    var y = u32(p.y) & 7u;
    var v = 0u;
    for (var i = 0u; i < 3u; i++) {
        v = (v << 2u) | ((((x ^ y) & 1u) << 1u) | (y & 1u));
        x >>= 1u;
        y >>= 1u;
    }
    return (f32(v) + 0.5) / 64.0;
}

fn to_window(p: vec2f) -> vec3f {
    let q = film.inverse * vec3f(p, 1.0);
    return vec3f(q.xy / q.z, q.z);
}

fn edge(q: vec2f, grow: f32) -> f32 {
    let half = film.window.xy * 0.5;
    let d = abs(q - half) - half + film.window.z;
    return length(max(d, vec2f(0.0))) + min(max(d.x, d.y), 0.0) - film.window.z - grow;
}

fn background(p: vec2f) -> vec3f {
    let uv = p / film.frame.xy;
    let t = film.frame.z;
    let drift = 0.5 + 0.32 * sin(uv.x * 2.6 + t * 0.23) + 0.28 * cos(uv.y * 3.1 - t * 0.19 + uv.x);
    let glow = clamp(drift - length(uv - 0.5) * 0.75, 0.0, 1.0);
    let soft = mix(film.back_dark.rgb, film.back_light.rgb, glow);
    // 像素风：大颗粒点阵
    let cell = floor(p / 8.0);
    let level = floor(glow * 5.0 + bayer(cell)) / 5.0;
    let chunky = mix(film.back_dark.rgb, film.back_light.rgb, level);
    return select(chunky, soft, film.frame.w > bayer(floor(p / 16.0)));
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = pos.xy;
    var color = background(p);

    let center = to_window(p);
    if (center.z > 0.0 && film.light.w > bayer(floor(p / 12.0))) {
        // 一个画面像素对应多大一块窗口
        let step_x = to_window(p + vec2f(1.0, 0.0)).xy - center.xy;
        let step_y = to_window(p + vec2f(0.0, 1.0)).xy - center.xy;
        let pixel = max(length(step_x), length(step_y));

        // 投影
        let fall = edge(center.xy - vec2f(0.0, 26.0), 0.0);
        color *= 1.0 - 0.5 * exp(-max(fall, 0.0) / 46.0);

        // 景深：离画面中心越远越虚
        let from_center = length((p - film.frame.xy * 0.5) / film.frame.y);
        let blur = 1.0 + film.window.w * pow(max(from_center - 0.28, 0.0), 1.5);
        let distance = edge(center.xy, 0.0);
        if (distance < pixel * (blur + 1.0)) {
            var sum = vec3f(0.0);
            var cover = 0.0;
            // 5×5 取样：清晰时用来抗锯齿，虚化时散开
            for (var y = -2; y <= 2; y++) {
                for (var x = -2; x <= 2; x++) {
                    let q = center.xy + (step_x * f32(x) + step_y * f32(y)) * 0.2 * blur;
                    let hit = clamp(0.5 - edge(q, 0.0) / pixel, 0.0, 1.0);
                    var c = textureSampleLevel(app, smooth_sampler, q / film.window.xy, 0.0).rgb;
                    // 窗口左上角的三个按钮
                    for (var i = 0; i < 3; i++) {
                        let dot_edge = length(q - vec2f(20.0 + 20.0 * f32(i), 20.0)) - 6.0;
                        let tone = array<vec3f, 3>(vec3f(1.0, 0.37, 0.34), vec3f(1.0, 0.74, 0.18), vec3f(0.16, 0.78, 0.25))[i];
                        c = mix(c, tone, clamp(0.5 - dot_edge / pixel, 0.0, 1.0));
                    }
                    sum += c * hit;
                    cover += hit;
                }
            }
            if (cover > 0.0) { color = mix(color, sum / cover, cover / 25.0); }
        }
    }

    // 暗角
    let uv = p / film.frame.xy;
    color *= 1.0 - 0.38 * pow(length(uv - 0.5) * 1.32, 3.0);
    color = mix(color, vec3f(1.0), film.light.y);

    // 片头片尾的米色底，用大颗粒点阵溶进溶出
    if (film.light.z > bayer(floor(p / 20.0))) { color = film.paper.rgb; }

    let ink = textureSampleLevel(words, smooth_sampler, uv, 0.0);
    return vec4f(color * (1.0 - ink.a) + ink.rgb, 1.0);
}
