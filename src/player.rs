//! 播放队列和播放状态。
//!
//! 连着 Apple Music 时，声音由它播放。它没有“插到下一首”的接口，
//! 所以队列由这里管理：一首快放完时，如果它接下来要放的和队列不一致，
//! 就提前一点点告诉它该放哪首。没连时自己计时演示。

use crate::{apple::{Now, Order}, library::{Library, Song}};

pub const BARS: usize = 56;
/// 离结束还有多少秒时接管
const HANDOVER: f32 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Mode {
    /// 顺序播放，放完停下
    #[default]
    List,
    LoopAll,
    LoopOne,
    Shuffle,
}

impl Mode {
    pub const ALL: [Mode; 4] = [Mode::List, Mode::LoopAll, Mode::LoopOne, Mode::Shuffle];

    pub fn name(self) -> &'static str {
        match self {
            Mode::List => "顺序播放",
            Mode::LoopAll => "列表循环",
            Mode::LoopOne => "单曲循环",
            Mode::Shuffle => "随机播放",
        }
    }

    pub fn following(self) -> Mode {
        Self::ALL[(self as usize + 1) % 4]
    }
}

/// 队列里的一项
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    /// 不会重复的编号，时间线靠它认出“同一项换了位置”
    pub id: u64,
    pub song: usize,
    /// 在 Apple Music 的哪个歌单、第几首；电台歌曲没有
    pub place: Option<(String, usize)>,
    /// 手动插进来的，时间线上会岔出分支
    pub inserted: bool,
}

pub struct Player {
    /// 正在放的歌单；电台或单曲没有歌单
    pub playlist: Option<usize>,
    pub queue: Vec<Item>,
    /// 放到队列里第几首
    pub index: usize,
    pub mode: Mode,
    /// 队列每变一次加一；整条换掉时 `resets` 也加一
    pub stamp: u32,
    pub resets: u32,
    pub position: f32,
    pub playing: bool,
    /// 每根波形柱的高度，0.0 ~ 1.0
    pub waveform: Vec<f32>,
    pub seconds: u32,
    /// 精确时长
    length: f32,
    /// 是否由 Apple Music 播放
    pub remote: bool,
    /// 等着发给 Apple Music 的操作
    pub orders: Vec<Order>,
    /// 刚操作完的一小会儿里，它报告的可能还是旧状态，先不理会
    hold: f32,
    /// 刚点的歌，以及最多再等它多少秒。网络慢时 Music 要过一会儿才真正换歌
    awaiting: Option<(i64, f32)>,
    /// 上次在这里选的歌单。一首歌在好几个歌单里、Music 又不说是哪个时，用它判断
    pub hint: Option<String>,
    /// 用户在这里点过歌、改过队列或模式。没有的话只跟随，不干预它
    touched: bool,
    /// 它自己的循环和随机设置，用来推断它接下来会放什么
    native: (String, bool),
    /// 推断错过一次后就不再相信，每首都由这里接管
    predictable: bool,
    /// 队列现在是不是打乱的
    mixed: bool,
    next_id: u64,
    seed: u64,
}

impl Default for Player {
    fn default() -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.as_nanos() as u64);
        Self {
            playlist: None,
            queue: Vec::new(),
            index: 0,
            mode: Mode::default(),
            stamp: 0,
            resets: 0,
            position: 0.0,
            playing: false,
            waveform: Vec::new(),
            seconds: 0,
            length: 0.0,
            remote: false,
            orders: Vec::new(),
            hold: 0.0,
            awaiting: None,
            hint: None,
            touched: false,
            native: ("off".into(), false),
            predictable: true,
            mixed: false,
            next_id: 0,
            seed: seed | 1,
        }
    }
}

impl Player {
    /// 由 Apple Music 播放
    pub fn remote() -> Self {
        Self { remote: true, ..Default::default() }
    }

    pub fn current(&self) -> Option<usize> {
        self.queue.get(self.index).map(|item| item.song)
    }

    pub fn song<'a>(&self, library: &'a Library) -> Option<&'a Song> {
        library.songs.get(self.current()?)
    }

    fn load(&mut self, library: &Library) {
        self.position = 0.0;
        if let Some(song) = self.song(library) {
            self.seconds = song.seconds;
            self.length = song.seconds as f32;
            self.waveform = made_up_waveform(song.db as u32);
        }
    }

    pub fn order(&mut self, order: Order) {
        if self.remote {
            self.orders.push(order);
            self.hold = 1.2;
        }
    }

    fn item(&mut self, song: usize, place: Option<(String, usize)>, inserted: bool) -> Item {
        self.next_id += 1;
        Item { id: self.next_id, song, place, inserted }
    }

    fn items(&mut self, library: &Library, playlist: usize) -> Vec<Item> {
        let list = &library.playlists[playlist];
        list.songs.iter().enumerate().map(|(i, &song)| self.item(song, Some((list.id.clone(), i)), false)).collect()
    }

    fn replace_queue(&mut self, playlist: Option<usize>, queue: Vec<Item>, index: usize) {
        (self.playlist, self.queue, self.index) = (playlist, queue, index);
        self.stamp += 1;
        self.resets += 1;
        self.mixed = false;
    }

    /// 还没放到的插播歌曲
    fn waiting(&self) -> Vec<Item> {
        self.queue.iter().skip(self.index + 1).filter(|item| item.inserted).cloned().collect()
    }

    /// 播放某个歌单里的第几首
    pub fn play(&mut self, library: &Library, playlist: usize, index: usize) {
        let Some(list) = library.playlists.get(playlist).filter(|list| index < list.songs.len()) else { return };
        let place = Some((list.id.clone(), index));
        // 还是同一个歌单：队列不动，直接跳过去，插播的歌也都还在
        if self.playlist == Some(playlist)
            && let Some(at) = self.queue.iter().position(|item| !item.inserted && item.place == place)
        {
            return self.jump(library, at);
        }
        let waiting = self.waiting();
        let mut queue = self.items(library, playlist);
        let mut at = index;
        let mixed = self.mode == Mode::Shuffle;
        if mixed {
            queue.swap(0, index);
            self.shuffle(&mut queue[1..]);
            at = 0;
        }
        queue.splice(at + 1..at + 1, waiting);
        self.replace_queue(Some(playlist), queue, at);
        self.mixed = mixed;
        self.start(library);
    }

    /// 跳到队列里的第几首
    pub fn jump(&mut self, library: &Library, mut at: usize) {
        if at >= self.queue.len() {
            return;
        }
        // 随机播放时，把选中的歌提到前面，免得中间的歌全被跳过
        if self.mode == Mode::Shuffle && at > self.index + 1 {
            let item = self.queue.remove(at);
            at = self.index + 1;
            self.queue.insert(at, item);
            self.stamp += 1;
        }
        self.index = at;
        self.start(library);
    }

    /// 从头播放 `index` 指着的歌
    fn start(&mut self, library: &Library) {
        self.touched = true;
        self.playing = true;
        self.mix();
        self.load(library);
        if let Some((playlist, index)) = self.queue[self.index].place.clone() {
            let db = library.songs[self.queue[self.index].song].db;
            self.order(Order::Play { playlist, index, db });
            self.awaiting = Some((db, 8.0));
        }
    }

    /// 随机模式下，如果队列还没打乱过，现在打乱：正在放的排第一，插播的紧随其后
    fn mix(&mut self) {
        if self.mode != Mode::Shuffle || self.mixed || self.queue.is_empty() {
            return;
        }
        let waiting = self.waiting();
        let now = self.queue.remove(self.index);
        let mut rest: Vec<Item> = self.queue.drain(..).filter(|item| !item.inserted).collect();
        self.shuffle(&mut rest);
        self.queue = std::iter::once(now).chain(waiting).chain(rest).collect();
        self.index = 0;
        self.mixed = true;
        self.stamp += 1;
    }

    /// 插到下一首
    pub fn play_next(&mut self, library: &Library, song: usize) {
        self.insert(library, song, self.index + 1);
    }

    /// 加到队尾
    pub fn play_later(&mut self, library: &Library, song: usize) {
        self.insert(library, song, self.queue.len());
    }

    fn insert(&mut self, library: &Library, song: usize, at: usize) {
        let Some((id, index)) = library.locate(song).map(|(id, index)| (id.to_string(), index)) else { return };
        if self.queue.is_empty() {
            if let Some(playlist) = library.find(&id) {
                self.play(library, playlist, index);
            }
            return;
        }
        let item = self.item(song, Some((id, index)), true);
        self.queue.insert(at.min(self.queue.len()), item);
        self.touched = true;
        self.stamp += 1;
    }

    /// 从队列里拿掉；正在放的不能拿
    pub fn remove(&mut self, at: usize) {
        if at == self.index || at >= self.queue.len() {
            return;
        }
        self.queue.remove(at);
        if at < self.index {
            self.index -= 1;
        }
        self.touched = true;
        self.stamp += 1;
    }

    pub fn set_mode(&mut self, mode: Mode) {
        let was = std::mem::replace(&mut self.mode, mode);
        self.touched = true;
        if self.queue.is_empty() || (was == Mode::Shuffle) == (mode == Mode::Shuffle) {
            return;
        }
        let waiting = self.waiting();
        if mode == Mode::Shuffle {
            // 听过的不动，插播的仍排最前，其余打乱
            let rest = self.queue.split_off(self.index + 1);
            let mut rest: Vec<Item> = rest.into_iter().filter(|item| !item.inserted).collect();
            self.shuffle(&mut rest);
            self.queue.extend(waiting);
            self.queue.extend(rest);
            self.mixed = true;
        } else {
            // 恢复歌单原来的顺序，从正在放的歌（或它之前的那首）接着走
            let now = self.queue[self.index].clone();
            let anchor = self.queue[..=self.index].iter().rev().find(|item| !item.inserted).map(|item| item.id);
            let mut queue: Vec<Item> = self.queue.iter().filter(|item| !item.inserted).cloned().collect();
            queue.sort_by_key(|item| item.place.as_ref().map(|(_, index)| *index));
            let mut at = queue.iter().position(|item| Some(item.id) == anchor).map_or(0, |at| at + 1);
            if now.inserted {
                queue.insert(at, now);
                at += 1;
            }
            self.index = at.saturating_sub(1);
            queue.splice(at..at, waiting);
            self.queue = queue;
            self.mixed = false;
        }
        self.stamp += 1;
    }

    fn shuffle(&mut self, items: &mut [Item]) {
        for i in (1..items.len()).rev() {
            // xorshift：简单的伪随机数，用来洗牌足够了
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 7;
            self.seed ^= self.seed << 17;
            items.swap(i, (self.seed % (i as u64 + 1)) as usize);
        }
    }

    /// 这一首自然放完后，接着放队列里第几首
    fn upcoming(&self) -> Option<usize> {
        match self.mode {
            _ if self.queue.is_empty() => None, // 刚启动，还不知道在放什么
            Mode::LoopOne => Some(self.index),
            _ if self.index + 1 < self.queue.len() => Some(self.index + 1),
            Mode::List => None,
            _ => self.queue.iter().position(|item| !item.inserted).or(Some(0)),
        }
    }

    pub fn next(&mut self, library: &Library) {
        if self.lonely() {
            // 电台之类：不知道下一首是什么，等 Apple Music 告诉我们
            self.order(Order::Next);
            (self.hold, self.awaiting) = (0.0, None);
        } else if self.index + 1 < self.queue.len() {
            // 按队列顺序走，不用 `jump`：那是给“挑一首歌”用的
            self.index += 1;
            self.start(library);
        } else {
            self.wrap(library);
        }
    }

    /// 刚开头时回到上一首，否则回到本首开头（和常见播放器一致）
    pub fn previous(&mut self, library: &Library) {
        if self.position > 3.0 {
            self.seek(0.0);
        } else if self.lonely() {
            self.order(Order::Previous);
            (self.hold, self.awaiting) = (0.0, None);
        } else if !self.queue.is_empty() {
            self.index = self.index.checked_sub(1).unwrap_or(self.queue.len() - 1);
            self.start(library);
        }
    }

    fn lonely(&self) -> bool {
        self.queue.len() == 1 && self.queue[0].place.is_none()
    }

    /// 从头再来一轮。插播的只放一次；随机播放重新洗牌
    fn wrap(&mut self, library: &Library) {
        if self.queue.iter().any(|item| !item.inserted) {
            self.queue.retain(|item| !item.inserted);
        }
        if self.queue.is_empty() {
            return;
        }
        if self.mode == Mode::Shuffle {
            let mut queue = std::mem::take(&mut self.queue);
            self.shuffle(&mut queue);
            self.queue = queue;
            self.mixed = true;
        }
        self.index = 0;
        self.stamp += 1;
        self.start(library);
    }

    /// 一首放完了
    fn finish(&mut self, library: &Library) {
        if self.mode == Mode::LoopOne {
            self.position = 0.0;
            self.order(Order::Seek(0.0));
        } else if self.upcoming().is_some() {
            self.next(library);
        } else {
            self.playing = false;
            self.position = self.length;
            self.order(Order::Pause);
        }
    }

    /// Apple Music 自己接下来要放的，是不是正好就是队列里的下一首
    fn agrees(&self, library: &Library) -> bool {
        let (repeat, shuffled) = &self.native;
        let Some((id, index)) = self.queue.get(self.index).and_then(|item| item.place.clone()) else { return false };
        if *shuffled || !self.predictable {
            return false;
        }
        let songs = library.find(&id).map_or(&[][..], |list| &library.playlists[list].songs);
        if songs.get(index) != Some(&self.queue[self.index].song) {
            return false; // 歌单变动过，序号错位了
        }
        let count = songs.len();
        let native = match repeat.as_str() {
            "one" => Some((id, index)),
            _ if index + 1 < count => Some((id, index + 1)),
            "all" => Some((id, 0)),
            _ => None,
        };
        let ours = self.upcoming().and_then(|at| self.queue[at].place.clone());
        native == ours
    }

    pub fn toggle(&mut self) {
        if self.queue.is_empty() {
            return;
        }
        self.playing = !self.playing;
        self.order(if self.playing { Order::Resume } else { Order::Pause });
    }

    /// 拖动时调用：只移动画面，松手后再用 `settle` 真正跳转
    pub fn scrub(&mut self, progress: f32) {
        self.position = progress.clamp(0.0, 1.0) * self.seconds as f32;
        self.hold = 1.2;
    }

    pub fn settle(&mut self) {
        self.order(Order::Seek(self.position));
    }

    pub fn seek(&mut self, seconds: f32) {
        self.position = seconds.clamp(0.0, self.seconds as f32);
        self.settle();
    }

    pub fn skip(&mut self, seconds: f32) {
        self.seek(self.position + seconds);
    }

    pub fn remaining_seconds(&self) -> f32 {
        self.length - self.position
    }

    /// 时间前进 dt 秒
    pub fn tick(&mut self, library: &Library, dt: f32) {
        self.hold = (self.hold - dt).max(0.0);
        self.awaiting = self.awaiting.map(|(db, left)| (db, left - dt)).filter(|(_, left)| *left > 0.0);
        if !self.playing || self.queue.is_empty() {
            return;
        }
        self.position += dt;
        if self.remote {
            // 队列和它一致时让它自然接上，一点声音都不会少
            if self.touched && self.hold == 0.0 && self.remaining_seconds() <= HANDOVER && !self.agrees(library) {
                self.finish(library);
            }
            self.position = self.position.min(self.length);
        } else if self.remaining_seconds() <= 0.0 {
            self.finish(library);
        }
    }

    /// 按 Apple Music 报告的真实状态校准
    pub fn sync(&mut self, library: &mut Library, now: Option<Now>) {
        if self.hold > 0.0 {
            return;
        }
        // 点的歌还没放出来，报告的仍是上一首：别被拉回去
        if self.awaiting.is_some_and(|(db, _)| now.as_ref().is_none_or(|now| now.song.db != db)) {
            return;
        }
        self.awaiting = None;
        // 这首刚好放完，正等着接下一首
        let ending = self.touched && self.playing && self.remaining_seconds() < 2.0 && self.upcoming().is_some();
        let Some(now) = now else {
            if ending {
                self.predictable = false; // 它停住了，没有自己接上
                self.finish(library);
            } else {
                self.playing = false;
            }
            return;
        };
        self.native = (now.repeat, now.shuffle);
        // 它报告的歌可能不在任何歌单里，先收下
        let song = library.adopt(now.song);
        // 它明确说在放另一个歌单
        let elsewhere = now.playlist.as_deref().and_then(|id| library.find(id)).is_some_and(|p| self.playlist != Some(p));
        let changed = self.current() != Some(song);
        if changed {
            let expected = self.upcoming().map(|at| self.queue[at].song);
            if ending && expected != Some(song) {
                self.predictable = false; // 它接了别的歌，立刻换成队列里的
                self.finish(library);
                return;
            }
            // 先从当前位置往后找，再从头找
            let ahead = (self.index + 1..self.queue.len()).chain(0..self.index.min(self.queue.len()));
            let ours = !elsewhere || expected == Some(song);
            match ahead.into_iter().find(|&at| ours && self.queue[at].song == song) {
                Some(at) => self.index = at,
                None => self.follow(library, song, now.playlist.as_deref(), now.index),
            }
            self.load(library);
        } else if self.playlist.is_none() || (!self.touched && elsewhere) {
            // 歌单刚读取完，或者用户在 Music 里换了歌单
            self.follow(library, song, now.playlist.as_deref(), now.index);
        }
        self.length = now.length;
        self.playing = now.playing;
        // 差得不多时慢慢靠拢，避免播放头抖动
        let gap = now.position - self.position;
        self.position += if gap.abs() > 1.0 { gap } else { gap * 0.3 };
    }

    /// 用户在 Music 里放了别的歌：换成那首歌所在歌单的队列
    fn follow(&mut self, library: &Library, song: usize, playlist: Option<&str>, index: usize) {
        // Apple Music 经常只说在放“资料库”。这时只在有把握时认定歌单，
        // 不随便挑一个：依次看正在听的、唯一有这首歌的、上次选的
        let has = |p: &usize| library.playlists.get(*p).is_some_and(|list| list.songs.contains(&song));
        let playlist = playlist
            .and_then(|id| library.find(id))
            .or(self.playlist.filter(has))
            .or_else(|| library.only_home(song))
            .or_else(|| self.hint.as_deref().and_then(|id| library.find(id)).filter(has));
        // 用编号核对位置：歌单里可能有重复的歌，报告的序号也未必准
        let place = playlist.and_then(|p| {
            let songs = &library.playlists[p].songs;
            let index = if songs.get(index) == Some(&song) { Some(index) } else { songs.iter().position(|&s| s == song) };
            Some((p, index?))
        });
        match place {
            Some((playlist, index)) => {
                let queue = self.items(library, playlist);
                self.replace_queue(Some(playlist), queue, index);
                if self.touched {
                    self.mix(); // 没动过的话，Music 自己按它的顺序放，这里照实显示
                }
            }
            None if self.lonely() && self.current() == Some(song) => {}
            None => {
                let item = self.item(song, None, false);
                self.replace_queue(None, vec![item], 0);
            }
        }
    }

    pub fn progress(&self) -> f32 {
        if self.seconds == 0 { 0.0 } else { (self.position / self.seconds as f32).clamp(0.0, 1.0) }
    }

    pub fn elapsed(&self) -> String {
        clock(self.position as u32)
    }

    /// 总时长减去已显示的秒数，这样两个时间相加总等于总时长
    pub fn remaining(&self) -> String {
        clock(self.seconds.saturating_sub(self.position as u32))
    }
}

pub fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// 装饰用的波形。Apple Music 不提供音频数据，所以按歌曲编号编一段：
/// 同一首歌每次都一样，但和真实音量无关
fn made_up_waveform(seed: u32) -> Vec<f32> {
    let seed = seed.wrapping_mul(2654435761) >> 16;
    let shift = (seed % 7) as f32 * 0.02 - 0.06;
    let phase = (seed % 97) as f32 * 0.37;
    let bar = |i: usize| {
        let x = i as f32 / BARS as f32;
        let section = match x + shift {
            x if x < 0.10 => 0.30,
            x if x < 0.32 => 0.55,
            x if x < 0.50 => 0.92,
            x if x < 0.62 => 0.50,
            x if x < 0.70 => 0.32,
            x if x < 0.90 => 1.00,
            _ => 0.35,
        };
        let wobble = (i as f32 * 1.7 + phase).sin() * 0.5 + (i as f32 * 0.63 + 1.0 + phase).sin() * 0.5;
        (section * (0.78 + 0.22 * wobble)).clamp(0.08, 1.0)
    };
    (0..BARS).map(bar).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn demo() -> (Library, Player) {
        let library = Library::demo();
        let mut player = Player::default();
        player.play(&library, 0, 1);
        (library, player)
    }

    fn titles<'a>(library: &'a Library, player: &Player, range: std::ops::Range<usize>) -> Vec<&'a str> {
        player.queue[range].iter().map(|item| library.songs[item.song].title.as_str()).collect()
    }

    fn report(library: &Library, song: usize, playlist: Option<&str>, position: f32) -> Option<Now> {
        let song = library.songs[song].clone();
        let length = song.seconds as f32;
        Some(Now { playing: true, position, length, song, playlist: playlist.map(Into::into), index: 0, repeat: "off".into(), shuffle: false })
    }

    #[test]
    fn play_next_turns_a_c_into_a_b_c() {
        let (library, mut player) = demo();
        assert_eq!(titles(&library, &player, 1..3), ["灯塔来信", "正午的风"]);
        player.play_next(&library, 12);
        assert_eq!(titles(&library, &player, 1..4), ["灯塔来信", "编译中", "正午的风"]);
        assert!(player.queue[2].inserted);
        // 后选的排在最前面，确实是“下一首”
        player.play_next(&library, 14);
        assert_eq!(titles(&library, &player, 1..5), ["灯塔来信", "白噪音", "编译中", "正午的风"]);
        player.next(&library);
        assert_eq!(player.song(&library).unwrap().title, "白噪音");
        player.remove(3);
        assert_eq!(titles(&library, &player, 1..4), ["灯塔来信", "白噪音", "正午的风"]);
        player.remove(player.index); // 正在放的拿不掉
        assert_eq!(player.song(&library).unwrap().title, "白噪音");
    }

    #[test]
    fn picking_another_song_keeps_what_was_inserted() {
        let (library, mut player) = demo();
        player.play_next(&library, 12);
        player.play(&library, 0, 0);
        assert_eq!(titles(&library, &player, 0..3), ["远山", "灯塔来信", "编译中"]);
        player.play(&library, 2, 1);
        assert_eq!(titles(&library, &player, 1..4), ["月光邮局", "编译中", "守灯人"]);
    }

    #[test]
    fn each_mode_ends_a_song_its_own_way() {
        let last = |mode: Mode| {
            let (library, mut player) = demo();
            player.set_mode(mode);
            player.index = player.queue.len() - 1;
            player.start(&library);
            player.tick(&library, 9999.0);
            (player.index, player.playing)
        };
        assert_eq!(last(Mode::List), (11, false));
        assert_eq!(last(Mode::LoopAll), (0, true));
        assert_eq!(last(Mode::LoopOne), (11, true));
        assert_eq!(last(Mode::Shuffle), (0, true));
    }

    #[test]
    fn inserted_songs_play_only_once() {
        let (library, mut player) = demo();
        player.set_mode(Mode::LoopAll);
        player.play_later(&library, 12);
        assert_eq!(player.queue.len(), 13);
        player.index = 12;
        player.next(&library);
        assert_eq!((player.index, player.queue.len()), (0, 12));
    }

    #[test]
    fn shuffle_keeps_every_song_and_can_be_undone() {
        let (library, mut player) = demo();
        let original: Vec<usize> = player.queue.iter().map(|item| item.song).collect();
        player.play_next(&library, 12);
        player.set_mode(Mode::Shuffle);
        assert_eq!(player.song(&library).unwrap().title, "灯塔来信");
        assert_eq!(library.songs[player.queue[2].song].title, "编译中"); // 插播的仍是下一首
        let mut shuffled: Vec<usize> = player.queue.iter().filter(|item| !item.inserted).map(|item| item.song).collect();
        assert_ne!(shuffled, original);
        shuffled.sort();
        assert_eq!(shuffled, original);
        player.set_mode(Mode::List);
        assert_eq!(titles(&library, &player, 0..4), ["远山", "灯塔来信", "编译中", "正午的风"]);
        assert_eq!(player.index, 1);
    }

    #[test]
    fn seeking_stays_inside_the_song() {
        let (_, mut player) = demo();
        player.scrub(1.7);
        assert_eq!(player.position, 225.0);
        player.skip(-9999.0);
        assert_eq!(player.position, 0.0);
    }

    #[test]
    fn previous_goes_back_or_restarts() {
        let (library, mut player) = demo();
        player.position = 30.0;
        player.previous(&library);
        assert_eq!((player.index, player.position), (1, 0.0));
        player.previous(&library);
        player.previous(&library);
        assert_eq!(player.index, 11);
        assert!(player.orders.is_empty());
    }

    #[test]
    fn pausing_freezes_time() {
        let (library, mut player) = demo();
        player.tick(&library, 65.5);
        player.toggle();
        player.tick(&library, 10.0);
        assert_eq!((player.elapsed().as_str(), player.remaining().as_str()), ("1:05", "2:40"));
    }

    #[test]
    fn nothing_playing_is_harmless() {
        let library = Library::default();
        let mut player = Player::remote();
        player.toggle();
        player.next(&library);
        player.previous(&library);
        player.set_mode(Mode::Shuffle);
        player.remove(0);
        player.jump(&library, 3);
        player.tick(&library, 1.0);
        assert!(player.orders.is_empty() && player.song(&library).is_none());
        assert_eq!(player.progress(), 0.0);
    }

    /// 跟着 Apple Music 放到《写代码专用》第一首的结尾
    fn near_the_end(touch: impl Fn(&Library, &mut Player)) -> (Library, Player) {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        let now = report(&library, 7, Some("写代码专用"), 30.0);
        player.sync(&mut library, now);
        touch(&library, &mut player);
        player.orders.clear();
        player.tick(&library, 2.0);
        let now = report(&library, 7, Some("写代码专用"), 207.0);
        player.sync(&mut library, now);
        player.tick(&library, 0.8);
        (library, player)
    }

    #[test]
    fn only_steps_in_when_apple_music_would_play_something_else() {
        // 什么都没动过：只跟随
        assert!(near_the_end(|_, _| {}).1.orders.is_empty());
        // 点过歌，但它自己接的就是下一首：不打断，结尾一点都不少
        assert!(near_the_end(|library, player| player.jump(library, 0)).1.orders.is_empty());
        // 插播了：到点换成插播的歌
        let (library, player) = near_the_end(|library, player| player.play_next(library, 9));
        assert_eq!(player.orders, [Order::Play { playlist: "湖边清晨".into(), index: 9, db: 10 }]);
        assert_eq!(player.song(&library).unwrap().title, "屋檐");
        // 单曲循环
        let (_, player) = near_the_end(|_, player| player.set_mode(Mode::LoopOne));
        assert_eq!(player.orders, [Order::Seek(0.0)]);
    }

    #[test]
    fn corrects_apple_music_when_it_goes_its_own_way() {
        let (mut library, mut player) = near_the_end(|library, player| player.jump(library, 0));
        let wrong = report(&library, 3, Some("写代码专用"), 0.1);
        player.sync(&mut library, wrong);
        assert_eq!(player.orders, [Order::Play { playlist: "写代码专用".into(), index: 1, db: 13 }]);
        // 或者干脆停住了
        let (mut library, mut player) = near_the_end(|library, player| player.jump(library, 0));
        player.sync(&mut library, None);
        assert!(player.playing && player.index == 1);
    }

    #[test]
    fn follows_apple_music_but_ignores_stale_reports_after_an_order() {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        let now = report(&library, 7, Some("写代码专用"), 30.0);
        player.sync(&mut library, now);
        assert_eq!((player.playlist, player.index, player.position), (Some(1), 0, 30.0));
        player.next(&library);
        assert_eq!(player.orders, [Order::Play { playlist: "写代码专用".into(), index: 1, db: 13 }]);
        let stale = report(&library, 7, Some("写代码专用"), 31.0);
        player.sync(&mut library, stale);
        assert_eq!(player.index, 1); // 没有被旧状态拉回去
        player.tick(&library, 2.0);
        let arrived = report(&library, 12, Some("写代码专用"), 0.5);
        player.sync(&mut library, arrived);
        let real = report(&library, 13, Some("写代码专用"), 5.0);
        player.sync(&mut library, real);
        assert_eq!(player.index, 3); // 用户在 Music 里换了歌，以它为准
    }

    #[test]
    fn a_song_outside_every_playlist_still_shows_up() {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        let song = Song { db: 999, title: "电台歌曲".into(), artist: "某人".into(), album: "".into(), seconds: 100, liked: false };
        let now = || Some(Now { playing: true, position: 3.0, length: 100.0, song: song.clone(), playlist: None, index: 0, repeat: "off".into(), shuffle: false });
        player.sync(&mut library, now());
        assert_eq!(player.song(&library).unwrap().title, "电台歌曲");
        assert_eq!((player.playlist, player.queue.len()), (None, 1));
        let stamp = player.stamp;
        player.sync(&mut library, now());
        assert_eq!(player.stamp, stamp); // 没变化就不重建
        player.next(&library);
        assert_eq!(player.orders, [Order::Next]);
    }

    #[test]
    fn finds_the_playlist_when_apple_music_does_not_say() {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        let unknown = report(&library, 12, None, 5.0);
        player.sync(&mut library, unknown);
        assert_eq!((player.playlist, player.index), (Some(1), 1));
        // 《夜航》在三个歌单里都有，应当留在正在听的这个
        let shared = report(&library, 7, None, 5.0);
        player.sync(&mut library, shared);
        assert_eq!((player.playlist, player.index), (Some(1), 0));
    }

    #[test]
    fn every_mode_survives_the_first_report_after_launch() {
        for mode in Mode::ALL {
            let mut library = Library::default();
            let mut player = Player::remote();
            player.mode = mode;
            let song = Library::demo().songs[3].clone();
            let now = Now { playing: true, position: 5.0, length: 250.0, song, playlist: None, index: 0, repeat: "off".into(), shuffle: false };
            player.sync(&mut library, Some(now));
            assert_eq!(player.queue.len(), 1, "{mode:?}");
        }
    }

    #[test]
    fn a_slow_song_does_not_throw_us_back_to_the_old_playlist() {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        let now = report(&library, 12, Some("写代码专用"), 30.0);
        player.sync(&mut library, now);
        player.play(&library, 2, 2); // 换到《睡前》，但这首要缓冲好几秒
        for _ in 0..3 {
            player.tick(&library, 1.5);
            let old = report(&library, 12, Some("写代码专用"), 33.0);
            player.sync(&mut library, old);
            player.sync(&mut library, None);
            assert_eq!((player.playlist, player.index, player.playing), (Some(2), 2, true));
        }
        let arrived = report(&library, 10, None, 0.2);
        player.sync(&mut library, arrived);
        assert_eq!((player.playlist, player.index), (Some(2), 2));
        // 始终放不出来（比如没有版权），最后还是以 Music 为准
        player.play(&library, 0, 0);
        player.tick(&library, 9.0);
        let old = report(&library, 10, Some("睡前"), 40.0);
        player.sync(&mut library, old);
        assert_eq!((player.playlist, player.index), (Some(2), 2));
    }

    #[test]
    fn does_not_guess_when_a_song_is_in_several_playlists() {
        let start = |hint: Option<&str>| {
            let (mut library, _) = demo();
            let mut player = Player::remote();
            player.hint = hint.map(Into::into);
            let now = report(&library, 7, Some("整个资料库"), 5.0); // 三个歌单里都有
            player.sync(&mut library, now);
            (player.playlist, player.index, player.song(&library).unwrap().title.clone())
        };
        assert_eq!(start(None), (None, 0, "夜航".into()));
        assert_eq!(start(Some("睡前")), (Some(2), 4, "夜航".into()));
        assert_eq!(start(Some("已删除的歌单")), (None, 0, "夜航".into()));
    }

    #[test]
    fn switching_playlist_in_apple_music_is_followed_even_for_a_shared_song() {
        let (mut library, _) = demo();
        let mut player = Player::remote();
        player.play(&library, 0, 0);
        let now = report(&library, 0, Some("湖边清晨"), 1.0);
        player.tick(&library, 2.0);
        player.sync(&mut library, now);
        let shared = report(&library, 7, Some("睡前"), 1.0);
        player.sync(&mut library, shared);
        assert_eq!((player.playlist, player.index), (Some(2), 4));
    }
}
