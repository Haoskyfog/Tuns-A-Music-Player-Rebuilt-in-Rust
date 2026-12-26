// 第三遍：把磨砂背景、面板、场景、波形和文字合成到窗口，过渡动画都在这里
struct Frame {
    window: vec4f, // 宽, 高, dpi, 展开程度 k
    panel: vec4f,  // x, y, 宽, 高
    bar: vec4f,
    scene: vec4f,  // 放大倍数, 裁剪起点 x, y, 显示到第几行
    wave: vec4f,   // x, y, 放大倍数
    digits: vec4f, // x, y, 放大倍数, 显现程度
    text: vec4f,   // 退场程度：歌单页, 正在播放页, 离场的歌单, 进场的歌单
    home: vec4f,   // 两页文字排版时，面板左边缘的位置
    style: vec4f,  // 0 = 像素风 1 = 磨砂风, 歌单页头部的高度, 歌词的退场程度
};
@group(0) @binding(1) var<uniform> f: Frame;
@group(0) @binding(2) var smooth_sampler: sampler;
@group(0) @binding(3) var canvas: texture_2d<f32>;
@group(0) @binding(4) var backdrop: texture_2d<f32>;
@group(0) @binding(5) var wave: texture_2d<u32>;
@group(0) @binding(6) var digits: texture_2d<u32>;
@group(0) @binding(7) var library_text: texture_2d<f32>;
@group(0) @binding(8) var playing_text: texture_2d<f32>;
@group(0) @binding(9) var bar_text: texture_2d<f32>;
@group(0) @binding(10) var leaving_text: texture_2d<f32>;
@group(0) @binding(11) var entering_text: texture_2d<f32>;
@group(0) @binding(12) var haze: texture_2d<f32>; // 极度模糊的封面
@group(0) @binding(13) var pixel_words: texture_2d<f32>;   // 像素风歌词，一个点就是一个大像素
@group(0) @binding(14) var frosted_words: texture_2d<f32>; // 磨砂风歌词

const DISSOLVE = 36.0;

// 到圆角矩形边缘的距离，负数在里面
fn edge_distance(p: vec2f, area: vec4f, radius: f32) -> f32 {
    let half = area.zw * 0.5;
    let q = abs(p - area.xy - half) - half + radius;
    return length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - radius;
}

// 取一层文字。gone：0 = 完全显示，1 = 完全退场。
// 从上到下错开一点，退场时边模糊、边淡出、边移动
fn text_layer(layer: texture_2d<f32>, pos: vec2f, gone: f32, home_x: f32, drift: f32) -> vec4f {
    if (gone >= 1.0) { return vec4f(0.0); }
    var p = pos;
    // 面板移动时，面板里的文字跟着走
    if (pos.x >= f.panel.x) { p.x -= f.panel.x - home_x; }
    let away = clamp(gone * 1.5 - p.y / f.window.y * 0.5, 0.0, 1.0);
    if (away <= 0.0) { return textureSampleLevel(layer, smooth_sampler, p / f.window.xy, 0.0); }

    let eased = away * away * (3.0 - 2.0 * away);
    p.y += eased * drift * f.window.z;
    return blurred(layer, p, eased * 2.6 * f.window.z) * (1.0 - eased);
}

// 模糊取样；spread 是取样点的间距
fn blurred(layer: texture_2d<f32>, p: vec2f, spread: f32) -> vec4f {
    if (spread < 0.05) { return textureSampleLevel(layer, smooth_sampler, p / f.window.xy, 0.0); }
    var sum = vec4f(0.0);
    var total = 0.0;
    for (var y = -4; y <= 4; y++) {
        for (var x = -4; x <= 4; x++) {
            let d = vec2f(f32(x), f32(y));
            let w = exp(-dot(d, d) / 9.0);
            sum += textureSampleLevel(layer, smooth_sampler, (p + d * spread) / f.window.xy, 0.0) * w;
            total += w;
        }
    }
    return sum / total;
}

// 像素风歌词：整个大像素要么有要么没有，边缘留两档过渡；出现和消失都用点阵
fn words_in_pixels(color: vec3f, p: vec2f) -> vec3f {
    let cell = floor(p / f.wave.z);
    if (1.0 - f.style.z <= bayer(cell)) { return color; }
    let last = vec2f(textureDimensions(pixel_words)) - 1.0;
    let at = clamp(cell, vec2f(0.0), last);
    let ink = floor(textureLoad(pixel_words, vec2i(at), 0) * 3.0 + 0.5) / 3.0;
    let shade = textureLoad(pixel_words, vec2i(max(at - 1.0, vec2f(0.0))), 0).a; // 右下方一格的硬投影
    return mix(mix(color, u.palette[0].rgb, floor(shade * 3.0 + 0.5) / 3.0 * 0.85), u.palette[5].rgb, ink.a);
}

// 磨砂风歌词：离中间越远越淡、越模糊
fn words_in_glass(color: vec3f, p: vec2f) -> vec3f {
    let gone = f.style.z;
    if (gone >= 1.0 || p.x < f.panel.x || p.x > f.panel.x + f.panel.z) { return color; }
    let middle = f.panel.y + f.panel.w * 0.5 + 36.0 * f.window.z;
    let far = clamp(abs(p.y - middle) / (f.panel.w * 0.5), 0.0, 1.0);
    let spread = (max(far - 0.16, 0.0) * 1.1 + gone * 2.6) * f.window.z;
    let shift = vec2f(0.0, gone * 22.0 * f.window.z);
    let ink = blurred(frosted_words, p - shift, spread) * (1.0 - gone) * (1.0 - far * far);
    return over(color, ink);
}

fn over(base: vec3f, top: vec4f) -> vec3f { return base * (1.0 - top.a) + top.rgb; }

// 像素风的界面内容
fn pixel_style(p: vec2f, panel: f32, bar: f32) -> vec3f {
    // 背景：模糊后的场景，再打成细密的点阵
    let cell = floor(p / f.wave.z);
    var color = textureSampleLevel(backdrop, smooth_sampler, (cell + 0.5) * f.wave.z / f.window.xy, 0.0).rgb;
    color = mix(color, u.panel.rgb, 0.42);
    color = floor(color * 16.0 + bayer(cell)) / 16.0;
    color *= 1.0 - 0.08 * smoothstep(24.0 * f.window.z, 0.0, panel);

    if (panel < 0.5) {
        let q = floor((p - f.panel.xy) / f.scene.x);
        var inside = u.panel.rgb;
        // 越往下，越多像素变成面板底色
        let dissolve = clamp((q.y - f.scene.w + DISSOLVE) / DISSOLVE, 0.0, 1.0);
        if (dissolve <= bayer(max(q, vec2f(0.0)))) {
            let level = textureLoad(canvas, vec2i(clamp(q + f.scene.yz, vec2f(0.0), CANVAS - 1.0)), 0).r;
            inside = u.palette[u32(round(level * 5.0))].rgb;
        }
        let d = floor((p - f.digits.xy) / f.digits.z);
        if (all(d >= vec2f(0.0)) && all(d < vec2f(textureDimensions(digits)))) {
            let ui = textureLoad(digits, vec2i(d), 0).r;
            // 大号数字也用点阵显现
            if (ui > 0u && f.digits.w > bayer(d)) { inside = u.palette[ui - 1u].rgb; }
        }
        color = mix(color, inside, clamp(0.5 - panel, 0.0, 1.0));
    }
    if (bar < 0.5) {
        var inside = u.palette[0].rgb;
        let d = floor((p - f.wave.xy) / f.wave.z);
        if (all(d >= vec2f(0.0)) && all(d < vec2f(textureDimensions(wave)))) {
            let ui = textureLoad(wave, vec2i(d), 0).r;
            if (ui > 0u) { inside = u.palette[ui - 1u].rgb; }
        }
        color = mix(color, inside, clamp(0.5 - bar, 0.0, 1.0));
    }
    return color;
}

// 磨砂风的界面内容：颜色全部来自封面
fn frosted_style(p: vec2f, panel: f32, bar: f32) -> vec3f {
    let uv = p / f.window.xy;
    let t = u.time;
    // 缓慢流动
    let flow = uv + 0.07 * vec2f(sin(t * 0.21 + uv.y * 4.0), cos(t * 0.17 + uv.x * 5.0));
    let glow = textureSampleLevel(haze, smooth_sampler, flow, 0.0).rgb;
    let grain = (hash_noise(p) - 0.5) / 90.0; // 磨砂颗粒，也避免渐变出现条纹

    var color = mix(glow, u.panel.rgb, 0.42);
    color *= 1.0 - 0.10 * smoothstep(30.0 * f.window.z, 0.0, panel);
    if (panel < 0.5) {
        // 顶部透出封面的颜色，往下渐变成干净的面板；展开后整块都更通透
        let down = smoothstep(0.0, f.style.y * 1.15, (p.y - f.panel.y) / f.window.z);
        let cover = mix(mix(0.38, 0.86, down), 0.58, f.window.w);
        var inside = mix(glow, u.panel.rgb, cover);
        inside = mix(inside, vec3f(1.0), 0.22 * smoothstep(-1.6 * f.window.z, 0.0, panel)); // 玻璃边缘的亮线
        color = mix(color, inside, clamp(0.5 - panel, 0.0, 1.0));
    }
    if (bar < 0.5) {
        var inside = mix(glow, u.panel.rgb, 0.74);
        inside = mix(inside, vec3f(1.0), 0.22 * smoothstep(-1.6 * f.window.z, 0.0, bar));
        color = mix(color, inside, clamp(0.5 - bar, 0.0, 1.0));
    }
    return color + grain;
}

fn hash_noise(p: vec2f) -> f32 { return fract(sin(dot(floor(p), vec2f(12.9898, 78.233))) * 43758.547); }

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = pos.xy;
    let dpi = f.window.z;
    let panel = edge_distance(p, f.panel, 14.0 * dpi);
    let bar = edge_distance(p, f.bar, 14.0 * dpi);

    // 换风格时，一格一格地翻过去
    // 歌词和背景用同一张翻转图，所以两种歌词也是一格一格互相替换
    var color: vec3f;
    if (f.style.x > bayer(floor(p / (4.0 * dpi)))) {
        color = words_in_glass(frosted_style(p, panel, bar), p);
    } else {
        color = words_in_pixels(pixel_style(p, panel, bar), p);
    }

    // 文字
    color = over(color, text_layer(leaving_text, p, f.text.z, f.home.x, -14.0));
    color = over(color, text_layer(entering_text, p, f.text.w, f.home.x, 14.0));
    color = over(color, text_layer(library_text, p, f.text.x, f.home.x, -26.0));
    color = over(color, text_layer(playing_text, p, f.text.y, f.home.y, 26.0));
    color = over(color, textureSampleLevel(bar_text, smooth_sampler, p / f.window.xy, 0.0));
    return vec4f(color, 1.0);
}
