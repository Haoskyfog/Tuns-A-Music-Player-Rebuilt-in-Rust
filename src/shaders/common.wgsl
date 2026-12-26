// 几个着色器共用的部分（Rust 会把它拼在前面）
struct Params {
    palette: array<vec4f, 6>,
    panel: vec4f,
    ink: vec4f,
    sun: vec2f,
    sun_radius: f32,
    moon: f32,
    sky_top: f32,
    sky_low: f32,
    clouds: f32,
    rain: f32,
    stars: f32,
    mist: f32,
    lamp: f32,
    time: f32,
};
@group(0) @binding(0) var<uniform> u: Params;

const CANVAS = vec2f(640.0, 400.0); // 画布大小，与 geometry.rs 里的 CANVAS 一致
const ORIGIN = vec2f(130.0, 80.0);  // 场景坐标原点在画布里的位置

// 用一个超大三角形盖住整个画面，之后每个像素都会运行一次 fs
@vertex
fn vs(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
    let xy = vec2f(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4f(xy * 2.0 - 1.0, 0.0, 1.0);
}

// 8×8 Bayer 矩阵：每个像素一个固定阈值，渐变因此变成规则的点阵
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
