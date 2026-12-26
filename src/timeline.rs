//! 底部的波形进度条：画法，以及鼠标点在哪里对应哪个进度。

use crate::{overlay::Overlay, player::{BARS, Player}};

/// 这块小画布的大小
pub const SIZE: [u32; 2] = [290, 42];
pub const LEFT: i32 = 6;
pub const STEP: i32 = 5; // 柱宽 3 + 间隔 2
const WIDTH: f32 = (BARS as i32 * STEP - 2) as f32;
pub const BASE: i32 = 36;
pub const TALLEST: f32 = 27.0;

/// 播放头的样子，跟着氛围变
#[derive(Clone, Copy, PartialEq)]
pub enum Head {
    Sun,
    Moon,
    Drop,
}

pub struct Look {
    pub head: Head,
    /// 正在显示的进度（带缓动，可能略落后于真实进度）
    pub progress: f32,
    /// 鼠标在这块画布上的 x 坐标；不在进度条上时为 None
    pub hover: Option<f32>,
    /// 播放头放大程度，0.0 ~ 1.0，按住时变大
    pub grip: f32,
    /// 是否显示播放头上的时间（暂停时闪烁）
    pub label: bool,
}

/// 鼠标是否在进度条上。范围比看到的稍大，容易点中
pub fn contains(x: f32, y: f32) -> bool {
    (0.0..=SIZE[0] as f32).contains(&x) && (4.0..=SIZE[1] as f32).contains(&y)
}

pub fn progress_at(x: f32) -> f32 {
    ((x - LEFT as f32) / WIDTH).clamp(0.0, 1.0)
}

pub fn x_at(progress: f32) -> f32 {
    LEFT as f32 + progress * WIDTH
}

pub fn draw(overlay: &mut Overlay, player: &Player, look: &Look) {
    let head_x = x_at(look.progress);
    let radius = 6.5 + look.grip * 2.0;

    for (i, &loudness) in player.waveform.iter().enumerate() {
        let x = LEFT + i as i32 * STEP;
        let center = x as f32 + 1.5;
        // 播放头附近的柱子让开位置
        let near = ((center - head_x).abs() - radius) / 14.0;
        let height = (loudness * TALLEST * near.clamp(0.0, 1.0)).round().max(1.0) as i32;
        let hovered = look.hover.is_some_and(|hover| (hover - center).abs() <= STEP as f32 * 0.5);
        let level = match (hovered, center <= head_x) {
            (true, _) => 5,
            (_, true) => 4,
            _ => 2,
        };
        overlay.rect(x, BASE - height, 3, height, level);
    }

    let center = (head_x.round(), BASE as f32 - radius.round());
    draw_head(overlay, look.head, center, radius);
    if look.label {
        draw_label(overlay, &player.elapsed(), center.0 as i32, (center.1 - radius) as i32 - 9);
    }
}

fn draw_head(overlay: &mut Overlay, head: Head, (cx, cy): (f32, f32), radius: f32) {
    for y in -14..=10 {
        for x in -10..=10 {
            let (dx, dy) = (x as f32, y as f32);
            let disc = dx.hypot(dy) <= radius;
            let filled = match head {
                Head::Sun => disc,
                Head::Moon => disc && (dx - radius * 0.55).hypot(dy + radius * 0.3) > radius * 0.88,
                // 水滴：下半是圆，上半收成尖角
                Head::Drop => {
                    let tip = -radius * 1.4;
                    (disc && dy >= 0.0) || (dy < 0.0 && dy >= tip && dx.abs() <= radius * (1.0 - dy / tip).powf(0.7))
                }
            };
            if filled {
                overlay.set(cx as i32 + x, cy as i32 + y, 5);
            }
        }
    }
}

fn draw_label(overlay: &mut Overlay, text: &str, center: i32, top: i32) {
    let width = text.chars().map(|c| if c == ':' { 2 } else { 5 }).sum::<i32>() - 1;
    let mut x = center - width / 2;
    for c in text.chars() {
        for (row, bits) in small_glyph(c).iter().enumerate() {
            for column in 0..4 {
                if bits >> (3 - column) & 1 == 1 {
                    overlay.set(x + column, top + row as i32, 5);
                }
            }
        }
        x += if c == ':' { 2 } else { 5 };
    }
}

/// 4×7 小数字，每行用 4 个二进制位表示
#[rustfmt::skip]
fn small_glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [0b0110, 0b1001, 0b1001, 0b1001, 0b1001, 0b1001, 0b0110],
        '1' => [0b0010, 0b0110, 0b0010, 0b0010, 0b0010, 0b0010, 0b0111],
        '2' => [0b0110, 0b1001, 0b0001, 0b0010, 0b0100, 0b1000, 0b1111],
        '3' => [0b1110, 0b0001, 0b0001, 0b0110, 0b0001, 0b0001, 0b1110],
        '4' => [0b1001, 0b1001, 0b1001, 0b1111, 0b0001, 0b0001, 0b0001],
        '5' => [0b1111, 0b1000, 0b1110, 0b0001, 0b0001, 0b1001, 0b0110],
        '6' => [0b0110, 0b1000, 0b1110, 0b1001, 0b1001, 0b1001, 0b0110],
        '7' => [0b1111, 0b0001, 0b0010, 0b0010, 0b0100, 0b0100, 0b0100],
        '8' => [0b0110, 0b1001, 0b1001, 0b0110, 0b1001, 0b1001, 0b0110],
        '9' => [0b0110, 0b1001, 0b1001, 0b0111, 0b0001, 0b0001, 0b0110],
        _   => [0, 0, 0b1000, 0, 0b1000, 0, 0],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_position_round_trips() {
        for progress in [0.0, 0.25, 0.5, 1.0] {
            assert!((progress_at(x_at(progress)) - progress).abs() < 1e-5);
        }
        assert_eq!(progress_at(-500.0), 0.0);
        assert_eq!(progress_at(9999.0), 1.0);
    }

    #[test]
    fn only_the_waveform_is_draggable() {
        assert!(contains(160.0, 25.0));
        assert!(!contains(160.0, -30.0));
        assert!(!contains(-9.0, 25.0));
    }
}
