// 第一遍：在 640×400 画布上画场景。
// 场景坐标以 ORIGIN 为原点，所以左边和上边会出现负数。
// 只算明暗（0 = 最暗，1 = 最亮），不管颜色。
const HORIZON = 178.0;
const DARK = 0.0;

fn hash(n: f32) -> f32 { return fract(sin(n * 127.1 + 11.7) * 43758.547); }
fn hash2(p: vec2f) -> f32 { return fract(sin(dot(p, vec2f(127.1, 311.7))) * 43758.547); }

fn noise(p: vec2f) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let s = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash2(i), hash2(i + vec2f(1.0, 0.0)), s.x),
        mix(hash2(i + vec2f(0.0, 1.0)), hash2(i + vec2f(1.0, 1.0)), s.x), s.y);
}
fn fbm(p: vec2f) -> f32 {
    return noise(p) * 0.55 + noise(p * 2.1 + 7.3) * 0.3 + noise(p * 4.3 + 3.1) * 0.15;
}

// 动画故意按 12 帧/秒跳动，更像手绘像素动画
fn step_time() -> f32 { return floor(u.time * 12.0) / 12.0; }

fn pine(p: vec2f, cx: f32, base: f32, h: f32) -> bool {
    let y = p.y - (base - h);
    if (y < 0.0 || p.y > base) { return false; }
    let width = y * 0.26 * (0.55 + 0.6 * fract(y / 6.0)) + 0.4;
    return abs(p.x - cx) <= width;
}

fn sky(p: vec2f, t: f32) -> f32 {
    let k = clamp(p.y / HORIZON, 0.0, 1.0);
    var l = mix(u.sky_top, u.sky_low, pow(k, 1.4));
    let d = distance(p, u.sun);
    l += 0.30 * exp(-max(d - u.sun_radius, 0.0) / 34.0) * (1.0 - u.moon * 0.5)
        * smoothstep(0.0, 14.0, u.sun_radius); // 雨天太阳缩小到 0，光晕也跟着消失

    // 星星
    let star = hash2(p);
    if (star > 0.994 && p.y < 130.0) {
        let twinkle = 0.72 + 0.28 * sin(t * 2.0 + hash2(p.yx) * 40.0);
        l = max(l, u.stars * twinkle);
    }

    // 太阳 / 弯月
    if (d < u.sun_radius) {
        let bite = distance(p, u.sun + vec2f(u.sun_radius * 0.55, -u.sun_radius * 0.3));
        if (u.moon < 0.5 || bite > u.sun_radius * 0.88) { l = 1.0; }
    }

    // 云：横向拉长的噪声，下沿较平，上沿受光
    let q = vec2f(p.x * 0.017 + t * 0.012, p.y * 0.052);
    let band = smoothstep(18.0, 60.0, p.y) * (1.0 - smoothstep(105.0, 150.0, p.y));
    let c = fbm(q + 20.0) * (0.6 + 0.4 * band) + u.clouds * 0.16;
    let edge = 0.66;
    if (c > edge && band > 0.05) {
        let above = fbm(q + 20.0 - vec2f(0.0, 0.22)) * (0.6 + 0.4 * band) + u.clouds * 0.16;
        let lit = select(0.12, 0.34, above < edge);
        l = min(l + lit * (1.0 - u.rain * 0.7), 0.98);
    }
    return l;
}

fn ridge(x: f32, cx: f32, h: f32, slope: f32, seed: f32) -> f32 {
    let rough = (noise(vec2f(x * 0.09, seed)) - 0.5) * 16.0 + (noise(vec2f(x * 0.35, seed)) - 0.5) * 5.0;
    return HORIZON - max(h - abs(x - cx) * slope + rough, 0.0);
}

// 光从一侧照来时的山：山脊把受光面和背光面分开，靠近山顶有雪
fn mountain_lit(p: vec2f, cx: f32, height: f32, base: f32, side: f32) -> f32 {
    let spine = cx + (noise(vec2f(p.y * 0.08, cx)) - 0.5) * 26.0;
    let facing = (p.x - spine) * side > 0.0;
    let gully = noise(vec2f(p.x * 0.13 + p.y * 0.10 * side, p.y * 0.05 + cx));
    var l = base + select(-0.12, 0.10, facing) + (gully - 0.5) * 0.28;
    // 雪线按海拔算，边缘用噪声打碎，沿沟壑往下垂
    let snowline = HORIZON - height * 0.62 + (noise(vec2f(p.x * 0.24, cx)) - 0.5) * 34.0;
    if (p.y < snowline) { l += select(0.10, 0.36, facing); }
    // 越靠近水面越淡：空气透视
    return mix(l, u.sky_low, smoothstep(40.0, HORIZON, p.y) * 0.45);
}

// 太阳越过山顶时，两侧光照平滑交接，不会突然翻转
fn mountain(p: vec2f, cx: f32, height: f32, base: f32) -> f32 {
    let k = smoothstep(cx - 45.0, cx + 45.0, u.sun.x);
    return mix(mountain_lit(p, cx, height, base, -1.0), mountain_lit(p, cx, height, base, 1.0), k);
}

fn headland(x: f32) -> f32 {
    return HORIZON + 1.0 - 15.0 * smoothstep(206.0, 262.0, x) - noise(vec2f(x * 0.12, 4.0)) * 4.0 * smoothstep(200.0, 220.0, x);
}

const LAMP = vec2f(244.0, 103.0);

// 灯塔；返回 -1 表示这个像素不属于灯塔
fn lighthouse(p: vec2f) -> f32 {
    let x = p.x - LAMP.x;
    let y = p.y - LAMP.y;
    if (y < -6.0 || y > 70.0) { return -1.0; }
    if (y < -3.0) { return select(-1.0, DARK, abs(x) <= y + 7.0); }       // 顶
    if (y < 4.0) {                                                         // 灯室
        if (abs(x) > 4.0) { return -1.0; }
        return select(max(0.4, u.lamp), DARK, abs(x) > 3.0);
    }
    if (y < 6.0) { return select(-1.0, DARK, abs(x) <= 7.0); }             // 围栏平台
    let half = 4.5 + (y - 6.0) * 0.065;
    if (abs(x) > half) { return -1.0; }
    if (abs(x) < 1.5 && (abs(y - 26.0) < 2.0 || abs(y - 44.0) < 2.0)) { return DARK; }
    let stripe = (i32(floor((y - 6.0) / 11.0)) & 1) == 1;
    let shade = select(0.0, -0.2, x > half * 0.3);
    return select(0.98, 0.42, stripe) + shade;
}

// 水面以上的一切。水里的倒影也调用它，只是把 y 翻过来
fn world(p: vec2f, t: f32) -> f32 {
    var l = sky(p, t);

    // 飞鸟
    for (var i = 0; i < 5; i++) {
        let f = f32(i);
        let b = vec2f((140.0 + f * 11.0 + t * 5.0) % 660.0 - 140.0, 74.0 + hash(f) * 16.0 + sin(t + f) * 2.0);
        let d = p - floor(b);
        let flap = round(sin(t * 7.0 + f * 2.0));
        if (abs(d.x) <= 3.0 && d.y == -floor(abs(d.x) * 0.5) * flap && u.rain + u.stars < 0.5) { l = DARK + 0.2; }
    }

    let far = HORIZON - 18.0 - fbm(vec2f(p.x * 0.022, 9.0)) * 46.0;
    if (p.y > far) { l = mix(u.sky_low, 0.42, 0.55) + (noise(p * vec2f(0.12, 0.2)) - 0.5) * 0.10; }
    let m2 = ridge(p.x, 186.0, 74.0, 0.80, 3.0);
    if (p.y > m2) { l = mountain(p, 186.0, 74.0, 0.46); }
    let m1 = ridge(p.x, 112.0, 108.0, 1.02, 1.0);
    if (p.y > m1) { l = mountain(p, 112.0, 108.0, 0.42); }

    // 湖面薄雾
    let fog = u.mist * smoothstep(HORIZON - 46.0, HORIZON - 6.0, p.y)
        * smoothstep(0.25, 0.7, fbm(vec2f(p.x * 0.014 - t * 0.02, p.y * 0.06)));
    l = mix(l, 0.80, fog * 0.75);

    // 灯塔光束：左右缓慢扫动
    let ray = p - LAMP;
    let sweep = cos(t * 0.6);
    if (ray.x * sweep > 0.0) {
        let reach = 190.0 * abs(sweep);
        let along = abs(ray.x);
        if (abs(ray.y + along * 0.06) < 1.5 + along * 0.10 && along < reach) {
            l += 0.30 * u.lamp * (1.0 - along / reach);
        }
    }

    // 对岸树林
    let bank = HORIZON - 3.0 - noise(vec2f(p.x * 0.08, 2.0)) * 5.0;
    if (p.y > bank && p.x < 214.0) { l = 0.2; }
    for (var i = -16; i < 26; i++) {
        let f = f32(i);
        let cx = f * 8.3 + hash(f) * 7.0;
        let h = 8.0 + hash(f + 40.0) * 13.0 + 10.0 * smoothstep(60.0, 0.0, cx);
        if (pine(p, floor(cx), HORIZON, h)) { l = 0.2; }
    }

    // 右侧岬角：灯塔 + 松树
    let tower = lighthouse(p);
    if (tower >= 0.0) { l = tower; }
    let ground = headland(p.x);
    if (p.y > ground && p.x > 204.0) { l = select(DARK, 0.2, p.y < ground + 2.0); }
    for (var i = 0; i < 42; i++) {
        let f = f32(i);
        let cx = floor(260.0 + f * 6.2 + hash(f + 9.0) * 4.0);
        if (pine(p, cx, headland(cx) + 3.0, 26.0 + hash(f + 70.0) * 36.0)) {
            l = select(DARK, 0.2, p.x < cx && hash2(p) > 0.6);
        }
    }
    return l;
}

fn water(p: vec2f, t: f32) -> f32 {
    let depth = p.y - HORIZON;
    // 倒影按行左右错开，越近错得越多
    let sway = sin(p.y * 0.95 + t * 2.2) * (0.6 + depth * 0.045) + (noise(vec2f(p.y * 0.6, t * 1.2)) - 0.5) * depth * 0.08;
    let mirror = vec2f(floor(p.x + sway), floor(HORIZON - depth * 1.25));
    var l = world(mirror, t) * 0.80 + 0.02;

    // 横向波纹
    let wave = noise(vec2f(p.x * 0.05 + t * 0.25, p.y * 0.75 - t * 0.5));
    l += (wave - 0.5) * 0.30;

    // 日光（月光）在水面拉出的光带
    let spread = 5.0 + depth * 0.24;
    let off = abs(p.x - u.sun.x + sway * 1.5) / spread;
    let spark = noise(vec2f(p.x * 0.13 + t * 0.4, p.y * 0.9 + t * 1.1));
    if (spark > 0.30 + off * 0.42 && u.rain < 0.6) { l = 1.0 - u.moon * 0.1; }

    // 雨滴涟漪：每格一圈，不断扩散再重来
    if (u.rain > 0.05) {
        let cell = vec2f(38.0, 13.0);
        let id = floor(p / cell);
        let cycle = t * 0.9 + hash2(id) * 9.0;
        let age = fract(cycle);
        let seed = id + floor(cycle) * 3.7;
        let c = (id + 0.3 + 0.4 * vec2f(hash2(seed), hash2(seed + 5.0))) * cell;
        let r = length((p - c) * vec2f(1.0, 2.8));
        if (abs(r - age * 13.0) < 1.0 && hash2(seed + 8.0) < u.rain * 0.75) { l = mix(0.85, l, age * 0.7); }
    }
    return l;
}

// 小帆船；返回 -1 表示不是船
fn boat(p: vec2f, t: f32) -> f32 {
    let c = vec2f(floor(150.0 + sin(t * 0.09) * 34.0), 205.0 + round(sin(t * 1.3) * 0.6));
    let d = p - c;
    if (d.y >= 0.0 && d.y <= 3.0 && abs(d.x) <= 10.0 - d.y * 1.5) { return DARK; }
    if (d.x == 0.0 && d.y < 0.0 && d.y > -23.0) { return DARK; }
    if (d.x > 0.0 && d.y < -2.0 && d.y > -22.0 && d.x < (d.y + 22.0) * 0.45) { return 0.95; }
    if (d.x < 0.0 && d.y < -2.0 && d.y > -17.0 && -d.x < (d.y + 17.0) * 0.45) { return 0.75; }
    return -1.0;
}

// 前景草丛与香蒲
fn foreground(p: vec2f, t: f32) -> bool {
    let side = min(pow(abs(p.x - 160.0) / 200.0, 2.0), 1.6);
    let ground = 258.0 - side * 14.0 - noise(vec2f(p.x * 0.05, 8.0)) * 6.0;
    if (p.y > ground - hash(p.x) * 9.0) { return true; }
    if (p.y < 176.0) { return false; }
    for (var i = 0; i < 30; i++) {
        let f = f32(i);
        let r = hash(f + 3.0);
        let x0 = select(385.0 - r * r * 110.0, r * r * 130.0 - 60.0, i < 18);
        let h = 22.0 + hash(f + 21.0) * 42.0;
        let k = (ground - p.y) / h;
        if (k < 0.0 || k > 1.0) { continue; }
        let lean = (hash(f + 50.0) - 0.5) * 16.0 + sin(t * 1.1 + f) * 2.5;
        let d = abs(p.x - floor(x0 + lean * k * k));
        let head = hash(f + 33.0) > 0.45 && k > 0.76 && k < 0.95;
        if (d <= select(0.5, 1.5, head)) { return true; }
    }
    return false;
}

fn rain(p: vec2f) -> bool {
    let q = vec2f(p.x + p.y * 0.28, p.y - floor(u.time * 30.0) * 8.0);
    let col = floor(q.x / 5.0);
    let y = q.y + hash(col) * 400.0;
    let id = vec2f(col, floor(y / 46.0));
    let len = 6.0 + hash2(id + 3.0) * 9.0;
    return floor(q.x) - col * 5.0 == 2.0 && y - id.y * 46.0 < len && hash2(id) < u.rain * 0.62;
}

@fragment
fn fs(@builtin(position) pos: vec4f) -> @location(0) vec4f {
    let p = floor(pos.xy) - ORIGIN;
    let t = step_time();
    var l: f32;
    if (p.y < HORIZON) { l = world(p, t); } else { l = water(p, t); }
    let b = boat(p, t);
    if (b >= 0.0) { l = b; }
    if (u.rain > 0.02 && rain(p)) { l = max(l, 0.82); }
    if (foreground(p, t)) { l = DARK; }

    // 抖动：把连续明暗压成 6 档
    let level = clamp(floor(l * 5.0 + bayer(pos.xy) + 0.001), 0.0, 5.0);
    return vec4f(level / 5.0, 0.0, 0.0, 1.0);
}
