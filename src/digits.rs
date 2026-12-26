//! 会“像素化重组”的大号数字。
//!
//! 每个数字由许多小方块拼成。数字变化时，共用的方块不动，
//! 其余方块从旧位置飞到新位置，拼成新的数字。

use crate::overlay::Overlay;
use std::f32::consts::PI;

const BLOCK: i32 = 3; // 一个方块占 3×3 画布像素
/// 这块小画布的大小，放得下 “10:00” 和飞散的方块
pub const SIZE: [u32; 2] = [122, 56];
const RIGHT: i32 = 112; // 数字右对齐的位置
const TOP: i32 = 10;
const FLIGHT: f32 = 0.38; // 单个方块飞行多少秒
const STAGGER: f32 = 0.14; // 方块之间最多错开多少秒

type Point = (i32, i32);

struct Block {
    from: Point,
    to: Point,
    delay: f32,
    /// 飞行途中往旁边偏多少，让轨迹散开
    drift: f32,
}

impl Block {
    fn at(&self, age: f32, spread: f32) -> Point {
        let k = ((age - self.delay) / FLIGHT).clamp(0.0, 1.0);
        let ease = k * k * (3.0 - 2.0 * k); // 慢 → 快 → 慢
        let hop = if self.from == self.to { 0.0 } else { (k * PI).sin() };
        let mix = |a: i32, b: i32| a as f32 + (b - a) as f32 * ease;
        (
            (mix(self.from.0, self.to.0) + hop * self.drift * spread).round() as i32,
            (mix(self.from.1, self.to.1) - hop * 5.0 * spread).round() as i32,
        )
    }
}

/// 一组会飞散重组的方块：一个数字，或一个按钮图标
pub struct Slot {
    blocks: Vec<Block>,
    age: f32,
    /// 飞散的幅度
    spread: f32,
}

impl Slot {
    pub fn new(spread: f32) -> Self {
        Self { blocks: Vec::new(), age: 0.0, spread }
    }

    pub fn tick(&mut self, dt: f32) {
        self.age += dt;
    }

    pub fn moving(&self) -> bool {
        self.age < FLIGHT + STAGGER
    }

    pub fn points(&self) -> Vec<Point> {
        self.blocks.iter().map(|b| b.at(self.age, self.spread)).collect()
    }

    pub fn assemble(&mut self, targets: &[Point]) {
        // 从方块此刻的位置出发，所以动画中途再次变化也不会跳
        let mut old = self.points();
        let mut blocks = Vec::with_capacity(targets.len());
        let mut missing = Vec::new();

        for &to in targets {
            match old.iter().position(|&from| from == to) {
                Some(i) => blocks.push(Block { from: old.swap_remove(i), to, delay: 0.0, drift: 0.0 }),
                None => missing.push(to),
            }
        }

        // 多出来的旧方块飞去并入新数字；不够时从已有方块里分裂
        for i in 0..missing.len().max(old.len()) {
            let to = match missing.get(i) {
                Some(&to) => to,
                None => targets[i * 7 % targets.len()],
            };
            let from = match old.get(i) {
                Some(&from) => from,
                None if !blocks.is_empty() => blocks[i * 5 % blocks.len()].from,
                None => (to.0, to.1 - 14), // 第一次出现：从上方落下
            };
            let scatter = (i * 37 % 11) as f32 / 10.0;
            blocks.push(Block { from, to, delay: scatter * STAGGER, drift: (scatter - 0.5) * 16.0 });
        }
        self.blocks = blocks;
        self.age = 0.0;
    }
}

#[derive(Default)]
pub struct Digits {
    text: String,
    slots: Vec<Slot>, // 从右往左存，位数变化时个位仍对应个位
}

impl Digits {
    pub fn show(&mut self, text: &str) {
        if self.text == text {
            return;
        }
        let shown: Vec<char> = self.text.chars().rev().collect();
        self.slots.resize_with(text.len(), || Slot::new(1.0));

        let mut right = RIGHT;
        for (i, c) in text.chars().rev().enumerate() {
            let rows = glyph(c);
            right -= rows[0].len() as i32 * BLOCK;
            if shown.get(i) != Some(&c) {
                self.slots[i].assemble(&cells(rows, right));
            }
            right -= BLOCK + 1; // 字间距
        }
        self.text = text.to_string();
    }

    pub fn tick(&mut self, dt: f32) {
        for slot in &mut self.slots {
            slot.tick(dt);
        }
    }

    pub fn moving(&self) -> bool {
        self.slots.iter().any(Slot::moving)
    }

    pub fn draw(&self, overlay: &mut Overlay) {
        let points: Vec<Point> = self.slots.iter().flat_map(Slot::points).collect();
        // 先画完所有投影再画方块，投影才不会压在邻近方块上
        for &(x, y) in &points {
            overlay.rect(x + 2, y + 2, BLOCK, BLOCK, 0);
        }
        for &(x, y) in &points {
            overlay.rect(x, y, BLOCK, BLOCK, 5);
        }
    }
}

fn cells(rows: &[&str], left: i32) -> Vec<Point> {
    let mut points = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.chars().enumerate() {
            if c == '#' {
                points.push((left + x as i32 * BLOCK, TOP + y as i32 * BLOCK));
            }
        }
    }
    points
}

#[rustfmt::skip]
fn glyph(c: char) -> &'static [&'static str] {
    match c {
        '0' => &[".#####.", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", ".#####."],
        '1' => &["..##...", ".###...", "####...", "..##...", "..##...", "..##...", "..##...", "..##...", "..##...", "..##...", "######."],
        '2' => &[".#####.", "##...##", "##...##", ".....##", "....##.", "...##..", "..##...", ".##....", "##.....", "##...##", "#######"],
        '3' => &[".#####.", "##...##", ".....##", ".....##", ".....##", "..####.", ".....##", ".....##", ".....##", "##...##", ".#####."],
        '4' => &["....##.", "...###.", "..####.", ".##.##.", "##..##.", "##..##.", "#######", "....##.", "....##.", "....##.", "...####"],
        '5' => &["#######", "##...##", "##.....", "##.....", "######.", ".....##", ".....##", ".....##", ".....##", "##...##", ".#####."],
        '6' => &[".#####.", "##...##", "##.....", "##.....", "######.", "##...##", "##...##", "##...##", "##...##", "##...##", ".#####."],
        '7' => &["#######", "##...##", ".....##", ".....##", "....##.", "....##.", "...##..", "...##..", "..##...", "..##...", "..##..."],
        '8' => &[".#####.", "##...##", "##...##", "##...##", "##...##", ".#####.", "##...##", "##...##", "##...##", "##...##", ".#####."],
        '9' => &[".#####.", "##...##", "##...##", "##...##", "##...##", "##...##", ".######", ".....##", ".....##", "##...##", ".#####."],
        _   => &["..", "..", "..", "##", "##", "..", "..", "##", "##", "..", ".."], // 冒号
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(digits: &Digits) -> Vec<u8> {
        let mut overlay = Overlay::new(SIZE);
        digits.draw(&mut overlay);
        overlay.pixels().to_vec()
    }

    fn settled(text: &str) -> Vec<u8> {
        let mut digits = Digits::default();
        digits.show(text);
        digits.tick(10.0);
        picture(&digits)
    }

    #[test]
    fn every_glyph_is_rectangular() {
        for c in "0123456789:".chars() {
            let rows = glyph(c);
            assert_eq!(rows.len(), 11, "{c}");
            assert!(rows.iter().all(|row| row.len() == rows[0].len()), "{c}");
        }
    }

    /// 快速拖动会在动画中途不断换数字，停下后必须仍是正确的数字
    #[test]
    fn interrupted_changes_settle_on_the_right_digits() {
        let mut digits = Digits::default();
        for text in ["3:45", "3:44", "1:08", "10:00", "0:59", "2:17"] {
            digits.show(text);
            digits.tick(0.1);
        }
        assert!(digits.moving());
        digits.tick(10.0);
        assert!(!digits.moving());
        assert!(picture(&digits) == settled("2:17"));
    }

    #[test]
    fn changing_text_does_not_jump() {
        let mut digits = Digits::default();
        digits.show("3:45");
        digits.tick(10.0);
        let before = picture(&digits);
        digits.show("3:44");
        assert!(picture(&digits) == before);
    }
}
