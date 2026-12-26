// 磨砂背景分两步做：先缩小，再模糊

@group(0) @binding(1) var source: texture_2d<f32>;

// 缩小到 80×50：每个像素正好是 8×8 画布像素的平均值，
// 和抖动点阵的周期一致，点阵被完全抹平，不会留下条纹
@fragment
fn shrink(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let corner = vec2i(floor(pos.xy)) * 8;
    var sum = vec3f(0.0);
    for (var i = 0; i < 64; i++) {
        let level = textureLoad(source, corner + vec2i(i % 8, i / 8), 0).r;
        sum += u.palette[u32(round(level * 5.0))].rgb;
    }
    return vec4f(sum / 64.0, 1.0);
}

@fragment
fn blur(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let last = vec2i(textureDimensions(source)) - 1;
    var sum = vec3f(0.0);
    var total = 0.0;
    for (var y = -14; y <= 14; y++) {
        for (var x = -14; x <= 14; x++) {
            let w = exp(-f32(x * x + y * y) / 70.0);
            sum += textureLoad(source, clamp(vec2i(pos.xy) + vec2i(x, y), vec2i(0), last), 0).rgb * w;
            total += w;
        }
    }
    return vec4f(sum / total, 1.0);
}
