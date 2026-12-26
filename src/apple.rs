//! 连接 Apple Music。真正的对话由 bridge.js 完成，这里负责启动它、收发消息。

use crate::library::{Playlist, Song};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

/// 一个常驻的脚本进程。`call` 会等到结果返回，所以只在后台线程里用
pub struct Script {
    _child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

pub struct Failure {
    pub code: i64,
    pub message: String,
}

impl Script {
    pub fn start() -> std::io::Result<Self> {
        let mut child = Command::new("/usr/bin/osascript")
            .args(["-l", "JavaScript", "-e", include_str!("bridge.js")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let input = child.stdin.take().expect("上面设置了管道");
        let output = BufReader::new(child.stdout.take().expect("上面设置了管道"));
        Ok(Self { _child: child, input, output })
    }

    pub fn call(&mut self, name: &str, args: Value) -> Result<Value, Failure> {
        let failed = |message: String| Failure { code: 0, message };
        writeln!(self.input, "{}", json!({ "name": name, "args": args })).map_err(|e| failed(e.to_string()))?;
        let mut line = String::new();
        self.output.read_line(&mut line).map_err(|e| failed(e.to_string()))?;
        let mut reply: Value = serde_json::from_str(&line).map_err(|e| failed(e.to_string()))?;
        match reply.get("error").and_then(Value::as_str) {
            Some(message) => Err(Failure { code: reply["code"].as_i64().unwrap_or(0), message: message.into() }),
            None => Ok(reply["ok"].take()),
        }
    }
}

/// 发给 Apple Music 的操作
#[derive(Debug, Clone, PartialEq)]
pub enum Order {
    Play { playlist: String, index: usize },
    Resume,
    Pause,
    Next,
    Previous,
    Seek(f32),
    Like { playlist: String, index: usize, liked: bool },
    LikeCurrent(bool),
    State,
}

/// Apple Music 此刻在放什么
#[derive(Debug, Clone)]
pub struct Now {
    pub playing: bool,
    pub position: f32,
    /// 精确时长
    pub length: f32,
    pub song: Song,
    pub playlist: Option<String>,
    /// 在歌单里排第几，从 0 开始
    pub index: usize,
    /// Music 自己的循环（off / one / all）和随机设置
    pub repeat: String,
    pub shuffle: bool,
}

pub enum News {
    Playlists(Vec<Playlist>),
    Songs { playlist: String, songs: Vec<Song> },
    State(Option<Now>),
    /// 用户没有允许控制 Music
    Denied,
    Failed(String),
}

pub struct Apple {
    orders: Sender<Order>,
    pub news: Receiver<News>,
}

impl Apple {
    pub fn connect() -> Self {
        let (orders, inbox) = channel();
        let (outbox, news) = channel();
        thread::spawn(move || {
            if let Err(failure) = run(inbox, &outbox) {
                // -1743：用户在系统弹窗里选了“不允许”
                let news = if failure.code == -1743 { News::Denied } else { News::Failed(failure.message) };
                let _ = outbox.send(news);
            }
        });
        Self { orders, news }
    }

    pub fn send(&self, order: Order) {
        let _ = self.orders.send(order); // 后台线程已退出时忽略，界面会显示原因
    }
}

fn run(orders: Receiver<Order>, news: &Sender<News>) -> Result<(), Failure> {
    let mut script = Script::start().map_err(|e| Failure { code: 0, message: e.to_string() })?;
    let tell = |item| {
        let _ = news.send(item);
    };

    let lists = script.call("lists", json!({}))?;
    let ids: Vec<String> = lists.as_array().into_iter().flatten().map(|p| words(&p["id"])).collect();
    let playlists = lists.as_array().into_iter().flatten();
    tell(News::Playlists(playlists.map(|p| Playlist::empty(words(&p["id"]), words(&p["name"]))).collect()));
    tell(News::State(state(script.call("state", json!({}))?)));
    for id in ids {
        // 某个歌单读不出来，不影响其他歌单
        let songs = script.call("tracks", json!({ "id": id })).map(|v| songs(&v)).unwrap_or_default();
        tell(News::Songs { playlist: id, songs });
    }

    for order in orders {
        let (name, args) = match &order {
            Order::Play { playlist, index } => ("play", json!({ "id": playlist, "index": index })),
            Order::Resume => ("resume", json!({})),
            Order::Pause => ("pause", json!({})),
            Order::Next => ("next", json!({})),
            Order::Previous => ("previous", json!({})),
            Order::Seek(seconds) => ("seek", json!({ "seconds": seconds })),
            Order::Like { playlist, index, liked } => ("like", json!({ "id": playlist, "index": index, "liked": liked })),
            Order::LikeCurrent(liked) => ("likeCurrent", json!({ "liked": liked })),
            Order::State => ("state", json!({})),
        };
        match (script.call(name, args), order) {
            (Ok(value), Order::State) => tell(News::State(state(value))),
            // 换歌的瞬间可能读不到状态，下次再问就好
            (Err(failure), Order::State) if failure.code != 0 => tell(News::State(None)),
            (Err(failure), _) if failure.code == 0 => return Err(failure),
            _ => {}
        }
    }
    Ok(())
}

fn words(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn songs(value: &Value) -> Vec<Song> {
    let count = value["db"].as_array().map_or(0, Vec::len);
    let song = |i: usize| Song {
        db: value["db"][i].as_i64().unwrap_or(0),
        title: words(&value["title"][i]),
        artist: words(&value["artist"][i]),
        album: words(&value["album"][i]),
        seconds: value["seconds"][i].as_f64().unwrap_or(0.0) as u32,
        liked: value["liked"][i].as_bool().unwrap_or(false),
    };
    (0..count).map(song).collect()
}

fn state(value: Value) -> Option<Now> {
    let playing = match value["state"].as_str()? {
        "playing" => true,
        "paused" | "fast forwarding" | "rewinding" => false,
        _ => return None,
    };
    Some(Now {
        playing,
        position: value["position"].as_f64().unwrap_or(0.0) as f32,
        length: value["seconds"].as_f64().unwrap_or(0.0) as f32,
        song: Song {
            db: value["db"].as_i64().unwrap_or(0),
            title: words(&value["title"]),
            artist: words(&value["artist"]),
            album: words(&value["album"]),
            seconds: value["seconds"].as_f64().unwrap_or(0.0) as u32,
            liked: value["liked"].as_bool().unwrap_or(false),
        },
        playlist: value["playlist"].as_str().map(str::to_string),
        index: value["index"].as_u64().unwrap_or(1).max(1) as usize - 1,
        repeat: value["repeat"].as_str().unwrap_or("off").to_string(),
        shuffle: value["shuffle"].as_bool().unwrap_or(false),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_script_sends() {
        let now = state(json!({
            "state": "playing", "position": 12.5, "db": 42, "title": "歌", "artist": "人", "album": "辑",
            "seconds": 200.9, "liked": true, "playlist": "ABC", "index": 3
        }))
        .unwrap();
        assert!(now.playing && now.song.liked);
        assert_eq!((now.song.seconds, now.index, now.playlist.as_deref()), (200, 2, Some("ABC")));
        assert!(state(json!({ "state": "stopped" })).is_none());
        assert!(state(json!({ "state": "closed" })).is_none());

        let list = songs(&json!({ "db": [1, 2], "title": ["a", "b"], "artist": ["x", null], "album": ["", ""], "seconds": [1.0, 2.0], "liked": [false, true] }));
        assert_eq!((list.len(), list[1].artist.as_str(), list[1].liked), (2, "", true));
    }
}
