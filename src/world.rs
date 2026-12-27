//! 播放器知道的一切：歌单、播放状态、封面，以及和 Apple Music 的连接。

use crate::{
    apple::{Apple, News, Order},
    covers::Covers,
    library::Library,
    lyrics::Book,
    player::Player,
};

/// 和 Apple Music 的连接
#[derive(Debug, Clone, PartialEq)]
pub enum Link {
    /// 演示数据，不连接
    Demo,
    /// 等用户点“连接”
    Idle,
    Connecting,
    Ready,
    /// 用户没有允许控制 Music
    Denied,
    Broken(String),
}

/// 每隔多少秒看一次歌单有没有变动
const CHECK: f32 = 30.0;

pub struct World {
    pub library: Library,
    pub player: Player,
    pub covers: Covers,
    pub book: Book,
    pub link: Link,
    apple: Option<Apple>,
    /// 离下次询问播放状态还有多久
    ask_in: f32,
    /// 离下次检查歌单变动还有多久
    check_in: f32,
    asked: bool,
}

impl World {
    pub fn demo() -> Self {
        let library = Library::demo();
        let mut player = Player::default();
        player.play(&library, 0, 1);
        Self { library, player, covers: Covers::new(false), book: Book::new(false), link: Link::Demo, apple: None, ask_in: 0.0, check_in: 0.0, asked: false }
    }

    /// 还没连接 Apple Music 的初始状态
    pub fn idle() -> Self {
        Self {
            library: Library::default(),
            player: Player::remote(),
            covers: Covers::new(true),
            book: Book::new(true),
            link: Link::Idle,
            apple: None,
            ask_in: 1.0,
            check_in: CHECK,
            asked: false,
        }
    }

    /// 连接（或重新连接）。第一次连接时，系统会弹窗请用户允许
    pub fn connect(&mut self) {
        if matches!(self.link, Link::Demo | Link::Connecting | Link::Ready) {
            return;
        }
        self.link = Link::Connecting;
        self.apple = Some(Apple::connect());
        self.asked = true; // 连接时会先报告一次状态
    }

    pub fn tick(&mut self, dt: f32, dragging: bool) {
        // 拖动时停住，等松手再继续
        if !dragging {
            self.player.tick(&self.library, dt);
        }
        self.covers.receive();
        self.book.tick(self.player.song(&self.library));

        let Some(apple) = &self.apple else { return };
        for news in apple.news.try_iter() {
            match news {
                News::Playlists(playlists) => {
                    self.link = Link::Ready;
                    self.library.catalogue(playlists);
                }
                News::Songs { playlist, songs } => self.library.fill(&playlist, songs),
                News::State(now) => {
                    self.asked = false;
                    if !dragging {
                        self.player.sync(&mut self.library, now);
                    }
                }
                News::Unclear => self.asked = false,
                News::Denied => self.link = Link::Denied,
                News::Failed(reason) => self.link = Link::Broken(reason),
            }
        }
        for order in self.player.orders.drain(..) {
            apple.send(order);
        }
        self.check_in -= dt;
        // 快换歌时不查，免得耽误接歌
        if self.check_in <= 0.0 && !self.asked && !(self.player.playing && self.player.remaining_seconds() < 10.0) {
            apple.send(Order::Check);
            self.check_in = CHECK;
        }
        self.ask_in -= dt;
        if self.ask_in <= 0.0 && !self.asked {
            apple.send(Order::State);
            self.asked = true;
            self.ask_in = match self.player.playing {
                // 快放完时问勤一点，才能准时接上下一首
                true if self.player.remaining_seconds() < 5.0 => 0.25,
                true => 1.0,
                false => 2.0,
            };
        }
    }

    /// 收藏或取消收藏，会写回 Apple Music
    pub fn like(&mut self, song: usize) {
        let (liked, db) = (!self.library.songs[song].liked, self.library.songs[song].db);
        let order = match self.library.locate(song) {
            Some((playlist, index)) => Order::Like { playlist: playlist.into(), index, db, liked },
            None => Order::LikeCurrent { db, liked },
        };
        self.library.songs[song].liked = liked;
        self.library.version += 1;
        self.player.order(order);
    }
}
