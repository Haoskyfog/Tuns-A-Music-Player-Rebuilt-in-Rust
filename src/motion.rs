//! 弹簧动画。和固定时长的动画不同，它随时可以改目标：
//! 中途反悔时会带着当前速度平滑折返，不会跳一下。

pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    /// 越大越快；8 大约 0.6 秒走完
    speed: f32,
}

impl Spring {
    pub fn new(value: f32, speed: f32) -> Self {
        Self { value, target: value, velocity: 0.0, speed }
    }

    /// 临界阻尼弹簧的精确解：最快到达，又不会来回晃
    pub fn tick(&mut self, dt: f32) {
        let offset = self.value - self.target;
        let push = (self.velocity + self.speed * offset) * dt;
        let decay = (-self.speed * dt).exp();
        self.value = self.target + (offset + push) * decay;
        self.velocity = (self.velocity - self.speed * push) * decay;
        if !self.moving() {
            (self.value, self.velocity) = (self.target, 0.0);
        }
    }

    /// 把 0→1 的进度掉个头，速度一起反向：用于“反悔”
    pub fn reverse(&mut self) {
        self.value = 1.0 - self.value;
        self.velocity = -self.velocity;
    }

    pub fn moving(&self) -> bool {
        (self.value - self.target).abs() > 0.0005 || self.velocity.abs() > 0.005
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrives_without_overshoot() {
        let mut spring = Spring::new(0.0, 8.0);
        spring.target = 1.0;
        for _ in 0..180 {
            spring.tick(1.0 / 60.0);
            assert!((0.0..=1.0).contains(&spring.value));
        }
        assert_eq!(spring.value, 1.0);
    }

    #[test]
    fn reversing_midway_is_continuous() {
        let mut spring = Spring::new(0.0, 8.0);
        spring.target = 1.0;
        (0..10).for_each(|_| spring.tick(1.0 / 60.0));
        let before = spring.value;
        spring.target = 0.0;
        spring.tick(1.0 / 60.0);
        assert!((spring.value - before).abs() < 0.06);
        (0..180).for_each(|_| spring.tick(1.0 / 60.0));
        assert_eq!(spring.value, 0.0);
    }
}
