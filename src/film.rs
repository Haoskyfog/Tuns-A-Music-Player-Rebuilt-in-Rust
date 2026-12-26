//! 宣传片摄影棚：`sh scripts/film.sh`
//!
//! 不是录屏。这里用软件自己的界面和渲染引擎，按固定帧率一帧一帧地画：
//! 虚拟鼠标真的去点按钮，所以片子里每个动画都是软件的真实反应；
//! 画好的窗口再交给一台虚拟摄影机，做推拉、倾斜和景深。

use crate::{
    covers::Covers,
    geometry::Geometry,
    layers::{Inputs, Layer, blank_input},
    library::{Library, Playlist, Song},
    lyrics::{Line, Lyrics},
    perform,
    renderer::{Renderer, bind, extent, pipeline, texture, view},
    timeline,
    ui,
    view::View,
    world::{Link, World},
};
use egui::{Color32, Event, Painter, PointerButton, Pos2, Rect, Shape, Stroke, pos2, vec2};
use std::{io::Write, process::{Command, Stdio}};
use wgpu::*;

/// 每分钟几拍。所有镜头和点击都按拍子写，换音乐时改这个就能重新对上：`--bpm 96`
pub fn bpm() -> f32 {
    static BPM: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *BPM.get_or_init(|| {
        let args: Vec<String> = std::env::args().collect();
        args.iter().position(|arg| arg == "--bpm").and_then(|at| args.get(at + 1)?.parse().ok()).unwrap_or(140.0)
    })
}
pub const BEATS: f32 = 142.0;
const FPS: f32 = 60.0;
/// 窗口大小（逻辑像素）和渲染精度。精度高，镜头推近了才清楚
const WINDOW: [f32; 2] = [1220.0, 780.0];
const DPI: f32 = 3.0;
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

/// 摄影机关键位置：第几拍、对准窗口的哪一点、放大多少、左右转、上下仰、倾斜
struct Shot(f32, [f32; 2], f32, [f32; 3]);

const WIDE: [f32; 2] = [610.0, 390.0];

/// 音乐：140 拍/分钟，从歌曲的 30.357 秒开始。
/// 第 4 拍人声段进入，第 35 拍起几乎静音，第 41 拍鼓点回来，**第 46 拍（50.07 秒）副歌**，
/// 之后每 32 拍一段：第 78、110 拍。
#[rustfmt::skip]
const CAMERA: &[Shot] = &[
    // 从雨中的湖面极近处拉开
    Shot(  0.0, [560.0, 380.0], 9.0, [0.0, 0.0, 0.0]),
    Shot(  7.0, [560.0, 380.0], 8.0, [0.0, 0.0, 2.0]),
    Shot( 10.4, [640.0, 400.0], 3.0, [-10.0, 5.0, 0.5]),
    Shot( 13.2, WIDE,           1.5, [0.0, 0.0, 0.0]),
    // 换歌
    Shot( 14.4, [394.0, 700.0], 3.8, [12.0, -6.0, 0.0]),
    Shot( 16.8, [650.0, 395.0], 1.6, [-13.0, 4.0, 0.0]),
    Shot( 18.8, [880.0, 480.0], 2.5, [-6.0, 7.0, 0.0]),
    Shot( 21.2, [860.0, 460.0], 2.3, [-2.0, 6.0, 0.0]),
    Shot( 23.4, [720.0, 290.0], 2.1, [11.0, -6.0, -1.0]),
    Shot( 25.6, WIDE,           1.52, [8.0, 3.0, 0.0]),
    // 歌单和搜索
    Shot( 27.6, [520.0, 420.0], 1.9, [18.0, 7.0, 0.0]),
    Shot( 29.6, [560.0, 420.0], 1.85, [10.0, 7.0, 0.0]),
    Shot( 31.2, [180.0, 110.0], 4.4, [9.0, -3.0, 0.0]),
    Shot( 32.6, [230.0, 130.0], 3.6, [6.0, -2.0, 0.0]),
    Shot( 34.2, [560.0, 380.0], 1.7, [-6.0, 3.0, 0.0]),
    // 静音里插播：右键，分支长出来
    Shot( 36.2, [420.0, 400.0], 1.9, [6.0, 0.0, 0.0]),
    Shot( 38.4, [185.0, 215.0], 3.6, [18.0, 4.0, 0.0]),
    Shot( 40.4, [185.0, 260.0], 3.6, [14.0, 3.0, 0.0]),
    Shot( 42.2, [185.0, 365.0], 3.8, [16.0, 3.0, 0.0]),
    Shot( 44.4, [190.0, 400.0], 3.6, [10.0, 1.0, 0.0]),
    Shot( 45.8, [394.0, 690.0], 4.6, [4.0, -6.0, 0.0]),
    // 副歌：主打歌回来，一下子拉开
    Shot( 47.6, WIDE,           1.5, [0.0, 0.0, 0.0]),
    Shot( 50.4, [680.0, 400.0], 1.7, [-9.0, 3.0, 0.0]),
    Shot( 52.8, [735.0, 560.0], 2.9, [-5.0, -7.0, 0.0]),
    Shot( 57.0, [735.0, 545.0], 2.6, [5.0, -5.0, 0.0]),
    Shot( 58.6, WIDE,           1.52, [0.0, 0.0, 0.0]),
    Shot( 60.4, WIDE,           1.6, [-3.0, 0.0, 0.0]),
    Shot( 62.4, [900.0, 390.0], 2.4, [-11.0, 3.0, 0.0]),
    Shot( 65.2, [900.0, 390.0], 2.3, [-7.0, 2.0, 0.0]),
    Shot( 67.6, [735.0, 520.0], 2.3, [7.0, -5.0, 0.0]),
    Shot( 70.6, WIDE,           1.6, [-13.0, 4.0, 0.0]),
    Shot( 74.6, WIDE,           1.5, [13.0, 5.0, 0.0]),
    Shot( 77.6, [600.0, 480.0], 1.8, [4.0, 2.0, 0.0]),
    // 按钮特写
    Shot( 79.6, [346.0, 724.0], 7.0, [-5.0, 4.0, 0.0]),
    Shot( 83.0, [346.0, 724.0], 6.4, [-2.0, 3.0, 0.0]),
    Shot( 85.8, [346.0, 724.0], 7.4, [6.0, 4.0, 0.0]),
    Shot( 88.4, [346.0, 724.0], 7.0, [3.0, 3.0, 0.0]),
    Shot( 89.8, [440.0, 724.0], 8.0, [-6.0, 4.0, 0.0]),
    Shot( 95.2, [440.0, 724.0], 7.2, [-2.0, 2.0, 0.0]),
    // 跟着太阳
    Shot( 97.4, WIDE,           1.6, [0.0, 0.0, 0.0]),
    Shot( 99.4, [600.0, 690.0], 2.9, [0.0, -8.0, 0.0]),
    Shot(101.4, [740.0, 462.0], 1.75, [-5.0, -3.0, 0.0]),
    Shot(104.8, [820.0, 462.0], 1.72, [-9.0, -2.0, 0.0]),
    // 封面取色
    Shot(106.8, WIDE,           1.5, [0.0, 0.0, 0.0]),
    Shot(109.0, [560.0, 410.0], 1.65, [-6.0, 5.0, 0.0]),
    Shot(111.4, [700.0, 395.0], 1.8, [6.0, 2.0, 0.0]),
    Shot(114.2, [720.0, 390.0], 1.9, [13.0, 4.0, 0.0]),
    Shot(118.0, [700.0, 392.0], 1.75, [-13.0, 3.0, 0.0]),
    Shot(120.4, [500.0, 420.0], 1.9, [6.0, 3.0, 0.0]),
    // 点时间线，跳回主打歌
    Shot(122.2, [185.0, 440.0], 3.2, [18.0, 2.0, 0.0]),
    Shot(124.8, [185.0, 390.0], 3.1, [20.0, 2.0, 0.0]),
    Shot(127.0, WIDE,           1.5, [0.0, 0.0, 0.0]),
    Shot(130.4, WIDE,           1.3, [10.0, 4.0, 0.0]),
    Shot(133.0, WIDE,           1.0, [0.0, 0.0, 0.0]),
    Shot(142.0, WIDE,           0.9, [0.0, 0.0, 0.0]),
];

enum Step {
    /// 鼠标出现或消失
    Pointer(bool),
    /// 用几拍的时间移到某处
    Move(f32, f32, f32),
    Click,
    RightClick,
    Type(&'static str),
    /// 按住播放头，用几拍拖到某个进度
    Drag(f32, f32),
    Seek(f32),
    /// 回到主打歌此刻应该唱到的位置，和配乐对齐
    Resume,
    Sing,
}
use Step::*;

#[rustfmt::skip]
const SCRIPT: &[(f32, Step)] = &[
    ( 12.4, Pointer(true)),
    ( 12.5, Move(394.0, 726.0, 1.3)),
    ( 14.0, Click), (14.25, Seek(0.48)),
    ( 18.0, Click), (18.25, Seek(0.30)),
    ( 22.0, Click), (22.25, Seek(0.62)),
    ( 23.8, Move(1178.0, 726.0, 1.6)),
    ( 26.0, Click), (26.3, Move(100.0, 159.0, 0.9)),
    ( 27.4, Click), (27.7, Move(100.0, 255.0, 0.9)),
    ( 29.0, Click), (29.2, Move(100.0, 58.0, 0.9)),
    ( 30.4, Click),
    ( 31.0, Type("m")), (31.4, Type("o")), (31.8, Type("o")), (32.2, Type("n")),
    ( 32.8, Move(54.0, 726.0, 1.3)),
    ( 34.4, Click), (35.0, Move(150.0, 156.0, 2.2)),
    ( 38.0, RightClick), (38.6, Move(196.0, 174.0, 1.0)),
    ( 40.8, Click), (42.4, Move(394.0, 726.0, 2.8)),
    ( 46.0, Click), (46.25, Resume),
    ( 47.8, Move(1136.0, 726.0, 1.8)),
    ( 50.0, Click), (50.4, Sing),
    ( 54.0, Move(147.0, 655.0, 3.0)),
    ( 58.0, Click),
    ( 60.0, Move(57.0, 655.0, 3.0)),
    ( 66.0, Click), (66.6, Move(147.0, 655.0, 1.6)),
    ( 70.0, Click), (70.3, Move(57.0, 655.0, 1.2)),
    ( 72.0, Click), (72.3, Move(147.0, 655.0, 1.2)),
    ( 74.0, Click), (75.0, Move(346.0, 726.0, 2.4)),
    ( 80.0, Click), (82.0, Click), (82.3, Move(57.0, 655.0, 1.0)),
    ( 84.0, Click), (84.2, Move(346.0, 726.0, 1.0)),
    ( 86.0, Click), (88.0, Click), (88.4, Move(440.0, 726.0, 0.9)),
    ( 90.0, Click), (91.5, Click), (93.0, Click), (94.5, Click),
    ( 94.8, Move(1136.0, 726.0, 1.0)),
    ( 96.0, Click), (96.2, Move(394.0, 726.0, 1.1)),
    ( 97.6, Click), (97.85, Seek(0.12)), (98.0, Move(577.0, 742.0, 1.2)),
    ( 99.6, Drag(0.92, 4.6)),
    (104.5, Move(147.0, 655.0, 1.2)),
    (106.0, Click), (106.4, Move(54.0, 726.0, 1.2)),
    (108.0, Click), (110.0, Click), (110.4, Move(394.0, 726.0, 1.3)),
    (112.0, Click), (112.25, Seek(0.4)),
    (115.0, Click), (115.25, Seek(0.2)),
    (118.0, Click), (118.25, Seek(0.7)),
    (118.8, Move(150.0, 516.0, 2.6)),
    (122.8, Click), (123.05, Resume), (123.8, Move(57.0, 655.0, 2.4)),
    (127.0, Click), (127.2, Move(147.0, 655.0, 1.2)),
    (129.0, Click), (129.2, Move(57.0, 655.0, 1.2)),
    (131.0, Click),
    (131.8, Pointer(false)),
];

/// 换风格的时刻，画面闪一下
const FLIPS: [f32; 10] = [58.0, 66.0, 70.0, 72.0, 74.0, 84.0, 106.0, 127.0, 129.0, 131.0];
/// 副歌第一拍
const DROP: f32 = 46.0;

pub fn seconds(beat: f32) -> f32 {
    beat * 60.0 / bpm()
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

struct Camera {
    focus: [f32; 2],
    zoom: f32,
    turn: [f32; 3],
}

fn camera(beat: f32, time: f32) -> Camera {
    let next = CAMERA.iter().position(|shot| shot.0 > beat).unwrap_or(CAMERA.len() - 1).max(1);
    let (Shot(from, a, zoom_a, turn_a), Shot(to, b, zoom_b, turn_b)) = (&CAMERA[next - 1], &CAMERA[next]);
    let k = ease((beat - from) / (to - from));
    // 放大倍数按比例变化，推拉的速度才均匀；对焦点跟着放大倍数走，画面不会先飘走再推近
    let zoom = (zoom_a.ln() + (zoom_b.ln() - zoom_a.ln()) * k).exp();
    // 副歌里，镜头随着重拍（每两拍一下）轻轻一震
    let pulse = if (DROP..131.0).contains(&beat) { 0.014 * (-(beat % 2.0) * 3.0).exp() } else { 0.0 };
    let slide = if (zoom_a / zoom_b - 1.0).abs() < 0.05 { k } else { (1.0 / zoom - 1.0 / zoom_a) / (1.0 / zoom_b - 1.0 / zoom_a) };
    // 一点点手持的呼吸感
    let sway = |speed: f32, phase: f32| (time * speed + phase).sin();
    Camera {
        focus: [lerp(a[0], b[0], slide) + sway(0.7, 0.0) * 5.0 / zoom, lerp(a[1], b[1], slide) + sway(0.9, 1.3) * 4.0 / zoom],
        zoom: zoom * (1.0 + pulse),
        turn: [
            lerp(turn_a[0], turn_b[0], k) + sway(0.55, 2.0) * 0.9,
            lerp(turn_a[1], turn_b[1], k) + sway(0.47, 0.6) * 0.7,
            lerp(turn_a[2], turn_b[2], k) + sway(0.38, 1.0) * 0.25,
        ],
    }
}

type Matrix = [[f32; 3]; 3];

impl Camera {
    /// 窗口坐标 → 画面坐标（齐次）。`size` 是画面大小
    fn matrix(&self, size: [f32; 2]) -> Matrix {
        let scale = size[1] / 1440.0;
        let zoom = self.zoom * scale;
        let distance = 2400.0 * scale;
        let [yaw, pitch, roll] = self.turn.map(f32::to_radians);
        let (sy, cy) = yaw.sin_cos();
        let (sx, cx) = pitch.sin_cos();
        let (sr, cr) = roll.sin_cos();
        // 先倾斜，再左右转，再上下仰；窗口是平面，所以只需要前两列
        let turn = |x: f32, y: f32| {
            let (x, y) = (x * cr - y * sr, x * sr + y * cr);
            let (x, z) = (x * cy, x * sy);
            [x, y * cx - z * sx, y * sx + z * cx]
        };
        let (u, v) = (turn(zoom, 0.0), turn(0.0, zoom));
        let origin = [0, 1, 2].map(|i| -u[i] * self.focus[0] - v[i] * self.focus[1]);
        let (mx, my) = (size[0] * 0.5, size[1] * 0.5);
        let row = |c: [f32; 3], w: f32| [distance * c[0] + mx * (c[2] + w), distance * c[1] + my * (c[2] + w), c[2] + w];
        let columns = [row(u, 0.0), row(v, 0.0), row(origin, distance)];
        [0, 1, 2].map(|r| [0, 1, 2].map(|c| columns[c][r]))
    }
}

fn apply(m: &Matrix, p: [f32; 2]) -> [f32; 2] {
    let row = |r: usize| m[r][0] * p[0] + m[r][1] * p[1] + m[r][2];
    [row(0) / row(2), row(1) / row(2)]
}

fn invert(m: &Matrix) -> Matrix {
    let minor = |r: usize, c: usize| {
        let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let whole = (0..3).map(|c| m[0][c] * minor(0, c)).sum::<f32>();
    [0, 1, 2].map(|r| [0, 1, 2].map(|c| minor(c, r) / whole))
}

/// 主打歌在第一个歌单里排第几（从 0 数），以及从第几秒放起
const MAIN: usize = 5;
const START: f32 = 30.357;
const SEARCH: &str = "moon";

/// 用户自己的歌单，由 scripts/film-library.js 事先记下来
fn library() -> Library {
    let text = std::fs::read_to_string("target/film/library.json").expect("先运行 sh scripts/film.sh");
    let lists: serde_json::Value = serde_json::from_str(&text).expect("歌单文件坏了");
    let mut library = Library::default();
    for list in lists.as_array().unwrap() {
        let words = |name: &str, i: usize| list[name][i].as_str().unwrap_or_default().to_string();
        let song = |i: usize| Song {
            db: list["db"][i].as_i64().unwrap_or(0),
            title: words("title", i),
            artist: words("artist", i),
            album: words("album", i),
            seconds: list["seconds"][i].as_f64().unwrap_or(0.0) as u32,
            liked: list["liked"][i].as_bool().unwrap_or(false),
        };
        let id = list["id"].as_str().unwrap().to_string();
        library.playlists.push(Playlist::empty(id.clone(), list["name"].as_str().unwrap().into()));
        library.fill(&id, (0..list["db"].as_array().unwrap().len()).map(song).collect());
    }
    library
}

/// 开拍前把会入镜的封面都读好，不然拍到一半才冒出来
fn load_covers(world: &World) {
    let library = &world.library;
    let first = |songs: &[usize]| songs.iter().copied().take(10).collect::<Vec<_>>();
    let mut wanted: Vec<usize> = library.playlists.iter().flat_map(|list| first(&list.songs)).collect();
    for end in 1..=SEARCH.len() {
        wanted.extend(first(&library.search(&SEARCH[..end])));
    }
    for &song in &wanted {
        world.covers.song(library, song);
    }
    let start = std::time::Instant::now();
    while world.covers.waiting() && start.elapsed().as_secs() < 40 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // 大图只留最近几张，按出场先后读，主打歌最后读
    for &song in first(&library.playlists[0].songs).iter().take(3).chain([&library.playlists[0].songs[9], &library.playlists[0].songs[MAIN]]) {
        world.covers.big(library, song);
    }
    while world.covers.waiting() && start.elapsed().as_secs() < 50 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

/// 演到哪儿了
struct Stage {
    world: World,
    view: View,
    next: usize,
    pointer: Pos2,
    shown: bool,
    /// 起点、终点、开始的拍子、几拍
    path: (Pos2, Pos2, f32, f32),
    drag: Option<(f32, f32, f32, f32)>,
    pressed_at: f32,
    events: Vec<Vec<Event>>,
}

impl Stage {
    fn new() -> Self {
        let mut world = World::demo();
        world.library = library();
        world.covers = Covers::new(true);
        load_covers(&world);
        world.link = Link::Ready;
        world.player = Default::default();
        world.player.play(&world.library, 0, MAIN);
        world.player.scrub(START / world.player.seconds as f32);
        let mut view = View::new();
        view.set_expanded(true);
        view.expand.value = 1.0;
        for _ in 0..240 {
            view.tick(&world, 1.0 / FPS); // 先让配色就位
        }
        view.params.time = 8.0;
        let start = pos2(760.0, 600.0);
        Self {
            world,
            view,
            next: 0,
            pointer: start,
            shown: false,
            path: (start, start, 0.0, 1.0),
            drag: None,
            pressed_at: -99.0,
            events: Vec::new(),
        }
    }

    fn head(progress: f32) -> f32 {
        let g = Geometry::new((WINDOW[0] * DPI) as u32, (WINDOW[1] * DPI) as u32, DPI, 1.0);
        (g.wave.x + timeline::x_at(progress) * g.wave_scale) / DPI
    }

    fn advance(&mut self, beat: f32) {
        let dt = 1.0 / FPS;
        while let Some((_, step)) = SCRIPT.get(self.next).filter(|(at, _)| *at <= beat) {
            self.next += 1;
            let button = |button, pressed| Event::PointerButton { pos: self.pointer, button, pressed, modifiers: Default::default() };
            match *step {
                Pointer(shown) => self.shown = shown,
                Move(x, y, beats) => self.path = (self.pointer, pos2(x, y), beat, beats),
                Click | RightClick => {
                    let which = if matches!(step, Click) { PointerButton::Primary } else { PointerButton::Secondary };
                    self.pressed_at = beat;
                    self.events = vec![vec![button(which, true)], vec![], vec![button(which, false)]];
                }
                Type(text) => self.events.push(vec![Event::Text(text.into())]),
                Drag(to, beats) => {
                    self.pressed_at = beat;
                    self.drag = Some((self.world.player.progress(), to, beat, beats));
                }
                Seek(progress) => self.world.player.scrub(progress),
                Resume => {
                    let song = self.world.player.seconds as f32;
                    self.world.player.scrub((START + seconds(beat)) / song);
                }
                Sing => {
                    self.world.book.enabled = true;
                    self.world.book.tick(self.world.player.song(&self.world.library));
                    // 使用本地逐句歌词，保留歌曲原始时间轴。
                    let text = std::fs::read_to_string("target/film/lyrics.json").expect("缺少宣传片同步歌词");
                    let lines: Vec<(f32, String)> = serde_json::from_str(&text).expect("歌词文件格式应为 [[秒数, 歌词], ...]");
                    self.world.book.lyrics = Lyrics::Synced(lines.into_iter().map(|(at, text)| Line { at, text }).collect());
                }
            }
        }

        let (from, to, start, beats) = self.path;
        let k = ease((beat - start) / beats);
        // 稍微带点弧线，像人手移动
        let bow = (k * std::f32::consts::PI).sin() * (to - from).length() * 0.05;
        self.pointer = from + (to - from) * k + vec2(0.0, -bow);
        if let Some((from, to, start, beats)) = self.drag {
            let k = ease((beat - start) / beats);
            let progress = lerp(from, to, k);
            self.world.player.scrub(progress);
            self.pointer.x = Self::head(progress);
            self.path = (self.pointer, self.pointer, beat, 1.0);
            if k >= 1.0 {
                self.drag = None;
            }
        }
        self.view.dragging = self.drag.is_some();
        self.world.tick(dt, self.view.dragging);
        self.view.tick(&self.world, dt);
    }

    /// 画一帧软件界面，并执行鼠标点出来的操作
    fn draw(&mut self, renderer: &mut Renderer, target: &TextureView, time: f32) {
        let g = Geometry::new((WINDOW[0] * DPI) as u32, (WINDOW[1] * DPI) as u32, DPI, self.view.expand.value);
        self.view.paint(&self.world.player, &g);
        let mut events = if self.shown { vec![Event::PointerMoved(self.pointer)] } else { vec![Event::PointerGone] };
        if !self.events.is_empty() {
            events.extend(self.events.remove(0));
        }
        let input = || {
            let mut input = blank_input(&g);
            input.time = Some(time as f64);
            input.focused = true;
            input.events = events.clone();
            input
        };
        let outcome = renderer.draw(&self.world, &self.view, &g, Inputs { library: input(), playing: input(), bar: input() }, target);
        if let Some(scroll) = outcome.scroll {
            self.view.browse.set_scroll(scroll);
        }
        if let Some(action) = outcome.action {
            perform(&mut self.world, &mut self.view, &action);
        }
    }
}

pub fn shoot() {
    let args: Vec<String> = std::env::args().collect();
    let option = |name: &str| args.iter().position(|arg| arg == name).and_then(|at| args.get(at + 1)).cloned();

    let size: [u32; 2] = match option("--size") {
        Some(text) => {
            let (w, h) = text.split_once('x').expect("--size 要写成 2560x1440");
            [w.parse().unwrap(), h.parse().unwrap()]
        }
        None => [2560, 1440],
    };
    assert!((size[0] * 4).is_multiple_of(256), "宽度要是 64 的倍数");
    let stills: Option<Vec<f32>> = option("--stills").map(|text| text.split(',').map(|b| b.parse().unwrap()).collect());
    let to = option("--to").map_or(BEATS, |b| b.parse().unwrap());
    let from = option("--from").map_or(0.0, |b| b.parse().unwrap());
    let out = option("--out").unwrap_or_else(|| "dist/film-silent.mp4".into());

    let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions::default())).expect("找不到显卡");
    let mut renderer = Renderer::new(&adapter, FORMAT);
    let (device, queue) = (renderer.device.clone(), renderer.queue.clone());
    let drawn = TextureUsages::RENDER_ATTACHMENT;
    let app = view(&texture(&device, "app", WINDOW.map(|n| (n * DPI) as u32), FORMAT, drawn));
    let words = view(&texture(&device, "words", size, FORMAT, drawn));
    let output = texture(&device, "frame", size, FORMAT, drawn | TextureUsages::COPY_SRC);
    let output_view = view(&output);
    let uniform = device.create_buffer(&BufferDescriptor {
        label: Some("film"),
        size: size_of::<[[f32; 4]; 9]>() as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let sampler = device.create_sampler(&SamplerDescriptor { mag_filter: FilterMode::Linear, min_filter: FilterMode::Linear, ..Default::default() });
    let lens = pipeline(&device, "fs", &[include_str!("shaders/film.wgsl")], FORMAT);
    let lens_bind = bind(&device, &lens, &[
        (0, uniform.as_entire_binding()),
        (1, BindingResource::TextureView(&app)),
        (2, BindingResource::TextureView(&words)),
        (3, BindingResource::Sampler(&sampler)),
    ]);
    let mut titles = Layer::new(&device, &ui::fonts());
    let mascot = Mascot::load();

    let mut encoder = stills.is_none().then(|| {
        Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "rgba", "-s", &format!("{}x{}", size[0], size[1]), "-r", "60", "-i", "-"])
            .args(["-c:v", "libx264", "-preset", "fast", "-crf", "17", "-vf", "scale=out_color_matrix=bt709:out_range=tv", "-pix_fmt", "yuv420p"])
            .args(["-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-movflags", "+faststart", &out])
            .stdin(Stdio::piped())
            .spawn()
            .expect("需要先安装 ffmpeg")
    });

    let mut stage = Stage::new();
    // 分段渲染时首尾相接，不多不少
    let first = (seconds(from) * FPS).round() as usize;
    let last = (seconds(to) * FPS).round() as usize;
    for frame in 0..last {
        let time = frame as f32 / FPS;
        let beat = time * bpm() / 60.0;
        stage.advance(beat);
        // 试拍时只画需要的那几帧；有点击的帧也得画，界面才会有反应
        let near = |b: f32| (0.0..0.12).contains(&(b - beat));
        let wanted = match &stills {
            Some(list) => list.iter().any(|&b| near(b)),
            None => frame >= first,
        };
        if wanted || stage.shown || !stage.events.is_empty() {
            stage.draw(&mut renderer, &app, time);
        }
        let print = match &stills {
            Some(list) => list.iter().find(|&&b| beat <= b && b < beat + bpm() / 60.0 / FPS).copied(),
            None => wanted.then_some(beat),
        };
        let Some(label) = print else { continue };

        let size_f = size.map(|n| n as f32);
        let lens_now = camera(beat, time);
        let matrix = lens_now.matrix(size_f);
        let inverse = invert(&matrix);
        let screen = egui::Rect::from_min_size(Pos2::ZERO, vec2(size_f[0], size_f[1]));
        let mut input = egui::RawInput { screen_rect: Some(screen), time: Some(time as f64), ..Default::default() };
        input.viewports.entry(egui::ViewportId::ROOT).or_default().native_pixels_per_point = Some(1.0);
        titles.always((&device, &queue), &words, input, size, |ui| {
            let painter = ui.painter();
            draw_pointer(painter, &stage, &matrix, lens_now.zoom, beat, size_f);
            mascot.draw(painter, beat, size_f);
        });

        let palette = stage.view.params.palette;
        let style = stage.view.style.value;
        let paper = if beat < 60.0 { 1.0 - ((beat - 6.6) / 1.8).clamp(0.0, 1.0) } else { ((beat - 131.8) / 2.0).clamp(0.0, 1.0) };
        let flash = 0.55 * if beat >= DROP { (-(beat - DROP) * 2.2).exp() } else { 0.0 } + FLIPS.iter().map(|b| if beat >= *b { 0.22 * (-(beat - b) * 5.0).exp() } else { 0.0 }).sum::<f32>();
        let focus_depth = 2.2 + 2.6 * ((lens_now.zoom - 1.5) / 4.0).clamp(0.0, 1.0);
        let column = |c: usize| [inverse[0][c], inverse[1][c], inverse[2][c], 0.0];
        let data = [
            column(0),
            column(1),
            column(2),
            [size_f[0], size_f[1], time, style],
            [WINDOW[0], WINDOW[1], 12.0, focus_depth],
            [0.0, flash, paper, 1.0],
            palette[0].map(|c| c * 0.62),
            palette[2].map(|c| c * 0.92),
            PAPER.map(|c| c as f32 / 255.0),
        ];
        queue.write_buffer(&uniform, 0, bytemuck::bytes_of(&data));

        let buffer = device.create_buffer(&BufferDescriptor {
            label: Some("readback"),
            size: (size[0] * size[1] * 4) as u64,
            usage: BufferUsages::COPY_DST | BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut commands = device.create_command_encoder(&CommandEncoderDescriptor::default());
        crate::renderer::fullscreen_pass(&mut commands, &output_view, &lens, &lens_bind);
        commands.copy_texture_to_buffer(
            output.as_image_copy(),
            TexelCopyBufferInfo { buffer: &buffer, layout: TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(size[0] * 4), rows_per_image: None } },
            extent(size[0], size[1]),
        );
        queue.submit([commands.finish()]);
        buffer.map_async(MapMode::Read, .., |result| result.expect("读取画面失败"));
        device.poll(PollType::wait_indefinitely()).expect("等待显卡失败");
        let pixels = buffer.get_mapped_range(..).expect("读取画面失败");
        match &mut encoder {
            Some(ffmpeg) => ffmpeg.stdin.as_mut().unwrap().write_all(&pixels).expect("写入 ffmpeg 失败"),
            None => {
                std::fs::create_dir_all("shots").unwrap();
                let path = format!("shots/film-{label:05.1}.png");
                image::save_buffer(&path, &pixels, size[0], size[1], image::ColorType::Rgba8).unwrap();
                println!("{path}");
            }
        }
        if stills.is_none() && frame % 600 == 0 {
            println!("{:.0}%", frame as f32 / last as f32 * 100.0);
        }
    }
    if let Some(mut ffmpeg) = encoder {
        drop(ffmpeg.stdin.take());
        assert!(ffmpeg.wait().unwrap().success(), "ffmpeg 出错了");
        println!("完成：{out}");
    }
}

const PAPER: [u8; 4] = [0xfc, 0xeb, 0xd1, 255];
const INK: Color32 = Color32::from_rgb(0x2a, 0x28, 0x38);

fn draw_pointer(painter: &Painter, stage: &Stage, matrix: &Matrix, zoom: f32, beat: f32, size: [f32; 2]) {
    if !stage.shown {
        return;
    }
    let [x, y] = apply(matrix, [stage.pointer.x, stage.pointer.y]);
    let at = pos2(x, y);
    let scale = (0.9 + zoom * 0.42).min(2.6) * size[1] / 1440.0;
    let age = beat - stage.pressed_at;
    let held = age < 0.12 || stage.view.dragging;
    if age < 0.9 {
        let t = age / 0.9;
        let color = Color32::WHITE.gamma_multiply(0.8 * (1.0 - t));
        painter.circle_stroke(at, (10.0 + 40.0 * (1.0 - (1.0 - t).powi(3))) * scale, Stroke::new(3.0 * scale * (1.0 - t), color));
    }
    let scale = if held { scale * 0.86 } else { scale };
    if stage.view.style.value < 0.5 {
        // 像素箭头
        const ROWS: [&str; 13] = ["#..........", "##.........", "#o#........", "#oo#.......", "#ooo#......", "#oooo#.....", "#ooooo#....", "#oooooo#...", "#ooooo###..", "#oo#oo#....", "#.##oo#....", "....#oo#...", "....###...."];
        let cell = (2.6 * scale).max(2.0);
        for (r, row) in ROWS.iter().enumerate() {
            for (c, kind) in row.chars().enumerate().filter(|(_, kind)| *kind != '.') {
                let area = Rect::from_min_size(at + vec2(c as f32, r as f32) * cell, vec2(cell + 0.6, cell + 0.6));
                painter.rect_filled(area, 0.0, if kind == '#' { INK } else { Color32::WHITE });
            }
        }
    } else {
        let point = |x: f32, y: f32| at + vec2(x, y) * scale * 1.5;
        let left = vec![point(0.0, 0.0), point(5.2, 16.0), point(0.0, 19.0)];
        let right = vec![point(0.0, 0.0), point(13.6, 13.4), point(5.6, 13.9)];
        let outline = vec![point(0.0, 0.0), point(0.0, 19.0), point(5.4, 14.2), point(13.6, 13.4)];
        painter.add(Shape::closed_line(outline, Stroke::new(3.4 * scale, INK)));
        painter.add(Shape::convex_polygon(vec![left[0], right[1], point(5.4, 14.2)], Color32::WHITE, Stroke::NONE));
        painter.add(Shape::convex_polygon(vec![left[0], point(5.4, 14.2), left[2]], Color32::WHITE, Stroke::NONE));
    }
}

/// 片头片尾的小猫：由图标上的 64×64 个色块拼成
struct Mascot {
    cells: Vec<(i32, i32, Color32)>,
}

impl Mascot {
    fn load() -> Self {
        let image = image::load_from_memory(include_bytes!("../assets/icon.png")).expect("图标读不出来").to_rgb8();
        let step = image.width() / 64;
        let mut cells = Vec::new();
        for y in 0..64 {
            for x in 0..64 {
                let [r, g, b] = image.get_pixel(x * step + step / 2, y * step + step / 2).0;
                let gap = [r, g, b].iter().zip(PAPER).map(|(a, b)| (*a as i32 - b as i32).abs()).max().unwrap();
                // 肚皮等处和底色接近，但被轮廓包着；只丢掉外面的底色
                if gap > 14 || (18..45).contains(&x) && (17..52).contains(&y) {
                    cells.push((x as i32, y as i32, Color32::from_rgb(r, g, b)));
                }
            }
        }
        Self { cells }
    }

    fn draw(&self, painter: &Painter, beat: f32, size: [f32; 2]) {
        let intro = beat < 60.0;
        let (start, end) = if intro { (0.1, 6.4) } else { (133.4, 999.0) };
        if beat < start || beat > end + 2.2 {
            return;
        }
        let scale = size[1] / 1440.0;
        let cell = 15.0 * scale;
        let center = pos2(size[0] * 0.5, 575.0 * scale);
        let noise = |a: i32, b: i32| {
            let v = (a as f32 * 12.9898 + b as f32 * 78.233).sin() * 43758.547;
            v - v.floor()
        };
        // 跟着拍子点头
        let settled = beat > start + 2.8;
        let nod = if settled && beat % 2.0 < 0.6 { 1.0 } else { 0.0 };
        let block = |home: Pos2, seed: (i32, i32), delay: f32, side: f32, color: Color32| {
            let n = noise(seed.0, seed.1);
            let t = ((beat - start - delay - n * 0.8) / 1.8).clamp(0.0, 1.0);
            if t <= 0.0 {
                return;
            }
            // 从四周飞来，略微冲过头再弹回
            let back = 1.0 + 1.9 * (t - 1.0).powi(3) + 0.9 * (t - 1.0).powi(2);
            let angle = n * 40.0;
            let far = vec2(angle.cos(), angle.sin()) * (500.0 + 700.0 * noise(seed.1, seed.0)) * scale;
            let mut at = home + far * (1.0 - back);
            let mut side = side * (0.4 + 0.6 * t);
            // 片头结束时整只冲向镜头散开
            let leave = ((beat - end - n * 0.3) / 1.7).clamp(0.0, 1.0);
            if leave > 0.0 {
                let push = leave.powi(2);
                at += (home - center) * push * 5.0 + far * push * 0.6;
                side *= 1.0 + push * 3.0;
                if leave >= 1.0 {
                    return;
                }
            }
            painter.rect_filled(Rect::from_min_size(at, vec2(side + 0.7, side + 0.7)), 0.0, color);
        };
        for &(x, y, color) in &self.cells {
            let note = x >= 46 && y < 30;
            let shift = if note {
                -((beat * std::f32::consts::PI * 0.5 + x as f32 * 0.12).sin() * 1.4).round()
            } else if y < 36 {
                nod
            } else {
                0.0
            };
            let home = center + vec2(x as f32 - 32.0, y as f32 - 33.0 + if settled { shift } else { 0.0 }) * cell;
            block(home, (x, y), 0.0, cell, color);
        }

        #[rustfmt::skip]
        const NAME: [[&str; 9]; 4] = [
            ["#######", "#######", "..###..", "..###..", "..###..", "..###..", "..###..", "..###..", "..###.."],
            [".......", ".......", "##...##", "##...##", "##...##", "##...##", "##...##", "#######", ".####.#"],
            [".......", ".......", "#.####.", "#######", "##...##", "##...##", "##...##", "##...##", "##...##"],
            [".......", ".......", ".######", "##.....", "##.....", ".#####.", ".....##", ".....##", "######."],
        ];
        let big = 17.0 * scale;
        let left = size[0] * 0.5 - (4.0 * 7.0 + 3.0 * 1.6) * big * 0.5;
        for (i, letter) in NAME.iter().enumerate() {
            for (y, row) in letter.iter().enumerate() {
                for (x, _) in row.chars().enumerate().filter(|(_, c)| *c == '#') {
                    let home = pos2(left + (i as f32 * 8.6 + x as f32) * big, 965.0 * scale + y as f32 * big);
                    let color = if i % 2 == 0 { INK } else { Color32::from_rgb(0x3f, 0x93, 0x9d) };
                    block(home, (i as i32 * 9 + x as i32, y as i32 + 70), 1.7 + i as f32 * 0.2, big, color);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_keeps_its_focus_in_the_middle() {
        let lens = Camera { focus: [300.0, 200.0], zoom: 3.0, turn: [20.0, -8.0, 3.0] };
        let matrix = lens.matrix([2560.0, 1440.0]);
        let [x, y] = apply(&matrix, [300.0, 200.0]);
        assert!((x - 1280.0).abs() < 0.1 && (y - 720.0).abs() < 0.1);
        let back = apply(&invert(&matrix), apply(&matrix, [450.0, 90.0]));
        assert!((back[0] - 450.0).abs() < 0.1 && (back[1] - 90.0).abs() < 0.1);
    }

    #[test]
    fn script_is_in_order() {
        assert!(SCRIPT.windows(2).all(|pair| pair[0].0 <= pair[1].0));
        assert!(CAMERA.windows(2).all(|pair| pair[0].0 < pair[1].0));
        assert_eq!(CAMERA.last().unwrap().0, BEATS);
    }
}
