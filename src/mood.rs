//! “氛围”：一套调色板 + 一组天气参数。
//! 以后换歌时，调色板会改为从专辑封面提取。

/// 0xRRGGBB → 着色器要的 [r, g, b, a]，每项 0.0 ~ 1.0
const fn rgb(hex: u32) -> [f32; 4] {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
        1.0,
    ]
}

/// 直接传给显卡的数据。`repr(C)` 固定内存布局，
/// 字段顺序和大小必须与 WGSL 里的 `Params` 完全一致。
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Params {
    /// 从最暗到最亮的 6 种颜色
    pub palette: [[f32; 4]; 6],
    /// 内容面板的底色，也用来给磨砂背景提亮（或压暗）
    pub panel: [f32; 4],
    /// 文字颜色
    pub ink: [f32; 4],
    /// 太阳（或月亮）中心，画布像素坐标。由播放进度决定，氛围里填的值不生效
    pub sun: [f32; 2],
    pub sun_radius: f32,
    /// 0 = 太阳，1 = 弯月
    pub moon: f32,
    /// 天空顶部 / 地平线的明暗
    pub sky_top: f32,
    pub sky_low: f32,
    pub clouds: f32,
    pub rain: f32,
    pub stars: f32,
    pub mist: f32,
    /// 灯塔灯光强度
    pub lamp: f32,
    pub time: f32,
}

impl Params {
    /// 颜色是否已经（肉眼看来）变到位
    pub fn settled(&self, target: &Params) -> bool {
        let pairs = self.palette.iter().flatten().zip(target.palette.iter().flatten());
        pairs.into_iter().all(|(a, b)| (a - b).abs() < 0.004)
    }

    /// 朝目标靠近一小步；amount 为 0 不动，为 1 直接到达。
    pub fn approach(&mut self, target: &Params, amount: f32) {
        let time = self.time;
        // Params 全是 f32，所以可以当成一串数字统一做插值
        let from: &mut [f32] = bytemuck::cast_slice_mut(std::slice::from_mut(self));
        let to: &[f32] = bytemuck::cast_slice(std::slice::from_ref(target));
        for (a, b) in from.iter_mut().zip(to) {
            *a += (b - *a) * amount;
        }
        self.time = time;
    }
}

pub struct Mood {
    pub params: Params,
}

pub const MOODS: [Mood; 5] = [
    Mood {
        // 清晨
        params: Params {
            palette: [rgb(0x2b2d4f), rgb(0x6a4266), rgb(0xbd5b68), rgb(0xe88e72), rgb(0xf8bf90), rgb(0xfff0cc)],
            panel: rgb(0xf7efe2),
            ink: rgb(0x2b2a3a),
            sun: [0.0; 2], sun_radius: 21.0, moon: 0.0,
            sky_top: 0.40, sky_low: 0.80, clouds: 0.45,
            rain: 0.0, stars: 0.0, mist: 0.8, lamp: 0.3, time: 0.0,
        },
    },
    Mood {
        // 正午
        params: Params {
            palette: [rgb(0x0f2f52), rgb(0x1b5785), rgb(0x2d86b3), rgb(0x6db7d0), rgb(0xb8dfe3), rgb(0xfffbe6)],
            panel: rgb(0xf1f4ee),
            ink: rgb(0x12304e),
            sun: [0.0; 2], sun_radius: 16.0, moon: 0.0,
            sky_top: 0.38, sky_low: 0.68, clouds: 1.0,
            rain: 0.0, stars: 0.0, mist: 0.1, lamp: 0.0, time: 0.0,
        },
    },
    Mood {
        // 雨天
        params: Params {
            palette: [rgb(0x14262d), rgb(0x27424a), rgb(0x416168), rgb(0x6a8a8b), rgb(0x9bb3ac), rgb(0xe9f1e2)],
            panel: rgb(0xdfe6df),
            ink: rgb(0x1a2c32),
            sun: [0.0; 2], sun_radius: 0.0, moon: 0.0,
            sky_top: 0.20, sky_low: 0.56, clouds: 0.75,
            rain: 1.0, stars: 0.0, mist: 0.6, lamp: 1.0, time: 0.0,
        },
    },
    Mood {
        // 日落
        params: Params {
            palette: [rgb(0x2a1220), rgb(0x6e202c), rgb(0xb83b2d), rgb(0xe6702d), rgb(0xf8ae4c), rgb(0xffeba8)],
            panel: rgb(0xfbeed6),
            ink: rgb(0x2e1722),
            sun: [0.0; 2], sun_radius: 23.0, moon: 0.0,
            sky_top: 0.30, sky_low: 0.80, clouds: 0.7,
            rain: 0.0, stars: 0.0, mist: 0.2, lamp: 0.7, time: 0.0,
        },
    },
    Mood {
        // 夜晚
        params: Params {
            palette: [rgb(0x0b1030), rgb(0x1b2257), rgb(0x35408a), rgb(0x5f6dbb), rgb(0x9fb0e6), rgb(0xf9f4d4)],
            panel: rgb(0x171c40),
            ink: rgb(0xdfe3fb),
            sun: [0.0; 2], sun_radius: 17.0, moon: 1.0,
            sky_top: 0.08, sky_low: 0.44, clouds: 0.25,
            rain: 0.0, stars: 1.0, mist: 0.3, lamp: 1.0, time: 0.0,
        },
    },
];
