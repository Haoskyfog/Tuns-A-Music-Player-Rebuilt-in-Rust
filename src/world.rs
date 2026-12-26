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

pub struct World {
    pub library: Library,
    pub player: Player,
    pub covers: Covers,
    pub book: Book,
    pub link: Link,
    apple: Option<Apple>,
    /// 离下次询问播放状态还有多久
    ask_in: f32,
    asked: bool,
}

impl World {
    pub fn demo() -> Self {
        let library = Library::demo();
        let mut player = Player::default();
        player.play(&library, 0, 1);
        Self { library, player, covers: Covers::new(false), book: Book::new(false), link: Link::Demo, apple: None, ask_in: 0.0, asked: false }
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
                    self.library.playlists = playlists;
                    self.library.version += 1;
                }
                News::Songs { playlist, songs } => self.library.fill(&playlist, songs),
                News::State(now) => {
                    self.asked = false;
                    if !dragging {
                        self.player.sync(&mut self.library, now);
                    }
                }
                News::Denied => self.link = Link::Denied,
                News::Failed(reason) => self.link = Link::Broken(reason),
            }
        }
        for order in self.player.orders.drain(..) {
            apple.send(order);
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
        let liked = !self.library.songs[song].liked;
        let order = match self.library.locate(song) {
            Some((playlist, index)) => Order::Like { playlist: playlist.into(), index, liked },
            None => Order::LikeCurrent(liked),
        };
        self.library.songs[song].liked = liked;
        self.library.version += 1;
        self.player.order(order);
    }
}
