//! 播放、切歌、收藏按钮的动画。两种风格各有一套画法，节奏相同：
//! 像素风由小方块飞散重组，磨砂风由图形平滑变形。

use crate::{digits::Slot, motion::Spring, player::Mode};
use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2, pos2, vec2};
use std::f32::consts::{PI, TAU};

/// 像素风里一个小方块的边长，和波形一致
const CELL: f32 = 2.0;

#[derive(Clone, Copy)]
pub enum Tap {
    Toggle,
    Previous,
    Next,
    Like,
}

pub struct Controls {
    /// 0 = 三角形（可播放），1 = 两竖（可暂停）
    pub icon: Spring,
    cells: Slot,
    playing: Option<bool>,
    mode: Option<Mode>,
    mode_cells: Slot,
    /// 换模式后过了多久
    mode_age: f32,
    /// 每个按钮上次按下后过了多久
    since: [f32; 4],
}

const REST: f32 = 9.0;

impl Controls {
    pub fn new() -> Self {
        Self { icon: Spring::new(0.0, 14.0), cells: Slot::new(0.3), playing: None, mode: None, mode_cells: Slot::new(0.35), mode_age: REST, since: [REST; 4] }
    }

    /// 静止的播放图标，给不是当前歌单的播放按钮用
    pub fn new_still() -> Self {
        let mut controls = Self::new();
        controls.tick(REST, false, Mode::List);
        controls
    }

    pub fn tap(&mut self, tap: Tap) {
        self.since[tap as usize] = 0.0;
    }

    pub fn tick(&mut self, dt: f32, playing: bool, mode: Mode) {
        self.mode_age = (self.mode_age + dt).min(REST);
        if self.mode != Some(mode) {
            self.mode_cells.assemble(&mode_cells(mode));
            self.mode_age = 0.0;
            if self.mode.is_none() {
                self.mode_cells.tick(REST);
                self.mode_age = REST;
            }
            self.mode = Some(mode);
        }
        self.mode_cells.tick(dt);
        self.since.iter_mut().for_each(|t| *t = (*t + dt).min(REST));
        self.icon.target = playing as u8 as f32;
        self.icon.tick(dt);
        if self.playing != Some(playing) {
            self.cells.assemble(&icon_cells(playing));
            if self.playing.is_none() {
                self.cells.tick(REST); // 刚打开时直接就位
                self.icon.value = self.icon.target;
            }
            self.playing = Some(playing);
        }
        self.cells.tick(dt);
    }

    pub fn moving(&self) -> bool {
        self.icon.moving() || self.cells.moving() || self.mode_age < 0.7 || self.since.iter().any(|&t| t < 0.7)
    }

    fn since(&self, tap: Tap) -> f32 {
        self.since[tap as usize]
    }

    /// 播放按钮。`style`：0 = 像素风，1 = 磨砂风
    pub fn play_button(&self, painter: &Painter, at: Pos2, radius: f32, style: f32, face: Color32, icon: Color32) {
        let age = self.since(Tap::Toggle);
        if style < 1.0 {
            let fade = 1.0 - style;
            let press = if age < 0.10 { 1.0 } else { 0.0 };
            pixel_disc(painter, at, radius - press * CELL, face.gamma_multiply(fade));
            pixel_burst(painter, at, radius, age, face.gamma_multiply(fade));
            for (x, y) in self.cells.points() {
                let corner = at + vec2(x as f32 - 4.5, y as f32 - 4.5) * CELL;
                painter.rect_filled(Rect::from_min_size(corner, Vec2::splat(CELL)), 0.0, icon.gamma_multiply(fade));
            }
        }
        if style > 0.0 {
            // 按下时缩一下再弹回来，同时荡开一圈涟漪
            let scale = 1.0 - 0.16 * (-9.0 * age).exp() * (20.0 * age).cos();
            painter.circle_filled(at, radius * scale, face.gamma_multiply(style));
            ripple(painter, at, radius, age, face.gamma_multiply(style));
            morph(painter, at, radius * 0.40 * scale, self.icon.value, icon.gamma_multiply(style));
        }
    }

    /// 上一首（side = -1）、下一首（side = 1）
    pub fn skip_button(&self, painter: &Painter, at: Pos2, side: f32, style: f32, color: Color32) {
        let age = self.since(if side < 0.0 { Tap::Previous } else { Tap::Next });
        let nudge = 6.0 * (-8.0 * age).exp() * (14.0 * age).sin().max(-0.4) * side;
        if style < 1.0 {
            let color = color.gamma_multiply(1.0 - style);
            let at = at + vec2((nudge / CELL).round() * CELL, 0.0);
            for column in 0..5 {
                let half = 4 - column;
                let x = at.x + (column as f32 - 2.5) * CELL * side - if side < 0.0 { CELL } else { 0.0 };
                let height = (half * 2 + 1) as f32 * CELL;
                painter.rect_filled(Rect::from_min_size(pos2(x, at.y - height * 0.5), vec2(CELL, height)), 0.0, color);
            }
            let x = at.x + 3.0 * CELL * side - if side < 0.0 { CELL } else { 0.0 };
            painter.rect_filled(Rect::from_min_size(pos2(x, at.y - 4.5 * CELL), vec2(CELL, 9.0 * CELL)), 0.0, color);
        }
        if style > 0.0 {
            let color = color.gamma_multiply(style);
            // 两个三角形：前一个滑走变淡，后一个补上来
            let t = (age / 0.35).clamp(0.0, 1.0);
            let slide = t * t * (3.0 - 2.0 * t);
            let triangle = |shift: f32, size: f32, color: Color32| {
                let center = at + vec2(shift * side, 0.0);
                let mut points = vec![center + vec2(-4.5 * side, -7.0) * size, center + vec2(5.5 * side, 0.0) * size, center + vec2(-4.5 * side, 7.0) * size];
                if side < 0.0 {
                    points.reverse();
                }
                painter.add(Shape::convex_polygon(points, color, Stroke::NONE));
            };
            if slide < 1.0 {
                triangle(-5.0 - 10.0 * (1.0 - slide), slide, color.gamma_multiply(slide));
                triangle(-5.0 + 10.0 * slide, 1.0, color);
                triangle(5.0 + 8.0 * slide, 1.0 - slide, color.gamma_multiply(1.0 - slide));
            } else {
                triangle(-5.0, 1.0, color);
                triangle(5.0, 1.0, color);
            }
        }
    }

    /// 播放模式图标。像素风由方块重新拼成新图标；磨砂风旧的转出去、新的转进来
    pub fn mode_button(&self, painter: &Painter, at: Pos2, style: f32, color: Color32) {
        if style < 1.0 {
            for (x, y) in self.mode_cells.points() {
                let corner = at + vec2(x as f32 - 5.5, y as f32 - 4.5) * CELL;
                painter.rect_filled(Rect::from_min_size(corner, Vec2::splat(CELL)), 0.0, color.gamma_multiply(1.0 - style));
            }
        }
        if let Some(mode) = self.mode.filter(|_| style > 0.0) {
            let t = (self.mode_age / 0.4).clamp(0.0, 1.0);
            let left = (1.0 - t).powi(3);
            let color = color.gamma_multiply(style * (1.0 - left));
            smooth_mode(painter, at, mode, 0.7 + 0.3 * (1.0 - left), -left * 1.6, color);
        }
    }

    pub fn heart(&self, painter: &Painter, at: Pos2, liked: bool, style: f32, color: Color32) {
        let age = self.since(Tap::Like);
        let pop = 1.0 + 0.45 * (-7.0 * age).exp() * (16.0 * age).sin();
        heart(painter, at, pop, liked, style, color);
        if liked && age < 0.6 {
            if style < 1.0 {
                pixel_burst(painter, at, 8.0, age, color.gamma_multiply(1.0 - style));
            }
            if style > 0.0 {
                ripple(painter, at, 9.0, age, color.gamma_multiply(style));
            }
        }
    }
}

/// 不带动画的心形，列表里用
pub fn heart(painter: &Painter, at: Pos2, size: f32, liked: bool, style: f32, color: Color32) {
    if style < 1.0 {
        const FULL: [&str; 6] = [".##.##.", "#######", "#######", ".#####.", "..###..", "...#..."];
        const EMPTY: [&str; 6] = [".##.##.", "#..#..#", "#.....#", ".#...#.", "..#.#..", "...#..."];
        let cell = if size > 1.15 { CELL * 1.5 } else { CELL };
        for (y, row) in (if liked { FULL } else { EMPTY }).iter().enumerate() {
            for (x, c) in row.chars().enumerate().filter(|(_, c)| *c == '#') {
                let _ = c;
                let corner = at + vec2(x as f32 - 3.5, y as f32 - 3.0) * cell;
                painter.rect_filled(Rect::from_min_size(corner, Vec2::splat(cell)), 0.0, color.gamma_multiply(1.0 - style));
            }
        }
    }
    if style > 0.0 {
        let color = color.gamma_multiply(style);
        let point = |i: usize| {
            let t = (i as f32 + 0.5) / 40.0 * TAU; // 错开半格，避开底部的尖点
            let x = 16.0 * t.sin().powi(3);
            let y = 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos();
            at + vec2(x, -y - 2.0) * 0.46 * size
        };
        let outline: Vec<Pos2> = (0..40).map(point).collect();
        if liked {
            // 心形有凹口，不是凸多边形，所以拆成一圈三角形来填
            let middle = at + vec2(0.0, 1.0) * size;
            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(middle, color);
            outline.iter().for_each(|&p| mesh.colored_vertex(p, color));
            (0..40).for_each(|i| mesh.add_triangle(0, 1 + i, 1 + (i + 1) % 40));
            painter.add(mesh);
        } else {
            painter.add(Shape::closed_line(outline, Stroke::new(1.4, color)));
        }
    }
}

/// 模式图标的小方块位置，11×9 格
#[rustfmt::skip]
fn mode_cells(mode: Mode) -> Vec<(i32, i32)> {
    let rows: [&str; 9] = match mode {
        Mode::List => [
            "...........",
            "########...",
            "...........",
            "...........",
            "########...",
            "........#..",
            ".........#.",
            "###########",
            ".........#.",
        ],
        Mode::LoopAll => [
            ".......#...",
            "........#..",
            ".#########.",
            "#.......#..",
            "#......#..#",
            "...#......#",
            "..#.......#",
            ".#########.",
            "..#........",
        ],
        Mode::LoopOne => [
            ".......#...",
            "........#..",
            ".#########.",
            "#....#..#..",
            "#...##.#..#",
            "...#.#....#",
            "..#..#....#",
            ".####.####.",
            "..#........",
        ],
        Mode::Shuffle => [
            ".........#.",
            "###....####",
            "...#..#..#.",
            "....##.....",
            "....##.....",
            "....##.....",
            "...#..#..#.",
            "###....####",
            ".........#.",
        ],
    };
    let cells = rows.into_iter().enumerate().flat_map(|(y, row)| row.chars().enumerate().map(move |(x, c)| (x as i32, y as i32, c)));
    cells.filter(|(_, _, c)| *c == '#').map(|(x, y, _)| (x, y)).collect()
}

fn smooth_mode(painter: &Painter, at: Pos2, mode: Mode, size: f32, turn: f32, color: Color32) {
    let (sin, cos) = turn.sin_cos();
    let place = |(x, y): (f32, f32)| at + vec2(x * cos - y * sin, x * sin + y * cos) * size;
    let stroke = Stroke::new(1.7, color);
    let line = |points: &[(f32, f32)]| {
        painter.add(Shape::line(points.iter().copied().map(place).collect(), stroke));
    };
    match mode {
        Mode::List => {
            line(&[(-9.0, -6.0), (5.0, -6.0)]);
            line(&[(-9.0, 0.0), (3.0, 0.0)]);
            line(&[(-9.0, 6.0), (8.0, 6.0)]);
            line(&[(4.5, 2.5), (8.0, 6.0), (4.5, 9.5)]);
        }
        Mode::LoopAll | Mode::LoopOne => {
            // 上下两段弧线，首尾各一个箭头
            line(&[(-9.0, 0.5), (-9.0, -2.0), (-8.2, -4.2), (-6.0, -5.0), (7.5, -5.0)]);
            line(&[(4.5, -8.0), (7.5, -5.0), (4.5, -2.0)]);
            line(&[(9.0, -0.5), (9.0, 2.0), (8.2, 4.2), (6.0, 5.0), (-7.5, 5.0)]);
            line(&[(-4.5, 8.0), (-7.5, 5.0), (-4.5, 2.0)]);
            if mode == Mode::LoopOne {
                line(&[(-1.4, -1.6), (0.4, -2.8), (0.4, 2.8)]);
            }
        }
        Mode::Shuffle => {
            line(&[(-9.0, -5.0), (-5.0, -5.0), (3.0, 5.0), (8.5, 5.0)]);
            line(&[(-9.0, 5.0), (-5.0, 5.0), (3.0, -5.0), (8.5, -5.0)]);
            line(&[(5.5, 2.0), (8.5, 5.0), (5.5, 8.0)]);
            line(&[(5.5, -8.0), (8.5, -5.0), (5.5, -2.0)]);
        }
    }
}

/// 图标的小方块位置，9×9 格
fn icon_cells(playing: bool) -> Vec<(i32, i32)> {
    let filled = |x: i32, y: i32| {
        if playing { !(3..6).contains(&x) } else { x >= 1 && (y - 4).abs() <= 4 - (x - 1) / 2 }
    };
    (0..81).map(|i| (i % 9, i / 9)).filter(|&(x, y)| filled(x, y)).collect()
}

fn pixel_disc(painter: &Painter, at: Pos2, radius: f32, color: Color32) {
    let rows = (radius / CELL).round();
    let mut y = -rows;
    while y < rows {
        let half = (rows * rows - (y + 0.5).powi(2)).max(0.0).sqrt().round();
        let corner = at + vec2(-half, y) * CELL;
        painter.rect_filled(Rect::from_min_size(corner, vec2(half * 2.0, 1.0) * CELL), 0.0, color);
        y += 1.0;
    }
}

/// 一圈小方块向外飞散
fn pixel_burst(painter: &Painter, at: Pos2, radius: f32, age: f32, color: Color32) {
    let t = age / 0.5;
    if t >= 1.0 {
        return;
    }
    for i in 0..12 {
        let angle = i as f32 / 12.0 * TAU + 0.2;
        let reach = radius + 2.0 + (1.0 - (1.0 - t).powi(3)) * if i % 2 == 0 { 16.0 } else { 10.0 };
        let snap = |v: f32| (v / CELL).round() * CELL;
        let corner = at + vec2(snap(angle.cos() * reach), snap(angle.sin() * reach));
        let size = if t < 0.45 { CELL * 1.5 } else { CELL };
        painter.rect_filled(Rect::from_center_size(corner, Vec2::splat(size)), 0.0, color.gamma_multiply(1.0 - t));
    }
}

fn ripple(painter: &Painter, at: Pos2, radius: f32, age: f32, color: Color32) {
    let t = age / 0.6;
    if t < 1.0 {
        let grown = radius * (1.0 + 0.75 * (1.0 - (1.0 - t).powi(3)));
        painter.circle_stroke(at, grown, Stroke::new(2.5 * (1.0 - t), color.gamma_multiply(0.7 * (1.0 - t))));
    }
}

/// 三角形平滑变成两竖：左右各半边，各自变形
fn morph(painter: &Painter, at: Pos2, size: f32, k: f32, color: Color32) {
    let turn = (k * PI).sin() * 0.45;
    let (sin, cos) = turn.sin_cos();
    let halves = [
        ([(-0.62, -0.95), (0.22, -0.48), (0.22, 0.48), (-0.62, 0.95)], [(-0.75, -0.88), (-0.24, -0.88), (-0.24, 0.88), (-0.75, 0.88)]),
        ([(0.20, -0.49), (1.05, 0.0), (1.05, 0.0), (0.20, 0.49)], [(0.24, -0.88), (0.75, -0.88), (0.75, 0.88), (0.24, 0.88)]),
    ];
    for (play, pause) in halves {
        let points = play.into_iter().zip(pause).map(|((ax, ay), (bx, by)): ((f32, f32), (f32, f32))| {
            let (x, y) = (ax + (bx - ax) * k, ay + (by - ay) * k);
            at + vec2(x * cos - y * sin, x * sin + y * cos) * size
        });
        painter.add(Shape::convex_polygon(points.collect(), color, Stroke::NONE));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_follows_the_player_and_comes_to_rest() {
        let mut controls = Controls::new();
        controls.tick(0.016, false, Mode::List);
        assert!(!controls.moving()); // 刚打开时不该自己动
        controls.tap(Tap::Toggle);
        controls.tick(0.016, true, Mode::List);
        assert!(controls.moving());
        (0..120).for_each(|_| controls.tick(0.016, true, Mode::List));
        assert!(!controls.moving());
        assert_eq!(controls.icon.value, 1.0);
        let mut cells = controls.cells.points();
        cells.sort();
        cells.dedup();
        let mut expected = icon_cells(true);
        expected.sort();
        assert_eq!(cells, expected);
    }
}
