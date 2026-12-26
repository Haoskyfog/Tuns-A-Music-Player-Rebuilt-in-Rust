//! 由 CPU 逐像素画好、再传给显卡的小画布，用来画波形和大号数字。

/// 每个像素存 0 = 透明，1~6 = 调色板第 0~5 档
pub struct Overlay {
    pub size: [u32; 2],
    pixels: Vec<u8>,
}

impl Overlay {
    pub fn new(size: [u32; 2]) -> Self {
        Self { size, pixels: vec![0; (size[0] * size[1]) as usize] }
    }

    pub fn clear(&mut self) {
        self.pixels.fill(0);
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    /// `level`：0 最暗，5 最亮。画到边界外会被忽略
    pub fn set(&mut self, x: i32, y: i32, level: u8) {
        let [w, h] = self.size.map(|n| n as i32);
        if (0..w).contains(&x) && (0..h).contains(&y) {
            self.pixels[(y * w + x) as usize] = level + 1;
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, width: i32, height: i32, level: u8) {
        for py in y..y + height {
            for px in x..x + width {
                self.set(px, py, level);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drawing_outside_is_ignored() {
        let mut overlay = Overlay::new([32, 20]);
        overlay.rect(-5, 18, 10, 10, 5);
        assert_eq!(overlay.pixels().iter().filter(|&&p| p == 6).count(), 10);
    }
}
