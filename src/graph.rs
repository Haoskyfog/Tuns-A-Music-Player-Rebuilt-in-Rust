//! 时间线上的节点。队列变化时，节点平滑移到新位置，
//! 新插进来的长出来，被拿掉的淡出去。

use crate::{motion::Spring, player::{Item, Player}};
use std::collections::HashMap;

pub struct Node {
    pub id: u64,
    pub song: usize,
    pub inserted: bool,
    /// 显示在第几格，会平滑靠近它在队列里的位置
    pub at: f32,
    /// 0 = 看不见，1 = 完全长好
    pub bloom: f32,
    /// 1 = 正在播放
    pub glow: f32,
}

pub struct Graph {
    /// 和队列一一对应
    pub nodes: Vec<Node>,
    /// 正在淡出的
    pub leaving: Vec<Node>,
    /// 时间线正对着第几格
    pub focus: Spring,
    /// 用户滑到了别处，暂时不跟着正在播放的歌
    pub away: bool,
    seen: Option<(u32, u32, usize)>,
    moving: bool,
}

impl Graph {
    pub fn new() -> Self {
        Self { nodes: Vec::new(), leaving: Vec::new(), focus: Spring::new(0.0, 8.0), away: false, seen: None, moving: false }
    }

    /// 上下滑动，单位是格
    pub fn scroll(&mut self, by: f32) {
        let last = self.nodes.len().saturating_sub(1) as f32;
        self.focus.value = (self.focus.value + by).clamp(0.0, last);
        self.focus.target = self.focus.value;
        self.away = true;
    }

    /// 回到正在播放的歌
    pub fn home(&mut self) {
        self.away = false;
    }

    pub fn tick(&mut self, player: &Player, dt: f32) {
        let now = Some((player.stamp, player.resets, player.index));
        if self.seen != now {
            let (_, resets, index) = self.seen.unwrap_or((0, u32::MAX, usize::MAX));
            if resets != player.resets {
                self.rebuild(player);
            } else {
                self.update(player);
            }
            if index != player.index {
                self.away = false; // 换歌了，跳回正在播放的位置
            }
            self.seen = now;
        }
        if !self.away {
            self.focus.target = player.index as f32;
        }
        self.focus.tick(dt);

        let follow = |speed: f32| 1.0 - (-dt * speed).exp();
        self.moving = false;
        let mut ease = |value: &mut f32, goal: f32, speed: f32| {
            *value += (goal - *value) * follow(speed);
            if (goal - *value).abs() < 0.003 {
                *value = goal;
            } else {
                self.moving = true;
            }
        };
        for (i, node) in self.nodes.iter_mut().enumerate() {
            ease(&mut node.at, i as f32, 9.0);
            // 先让出位置，再长出来
            let room = (node.at - i as f32).abs() < 0.5;
            let grown = if room { 1.0 } else { node.bloom };
            ease(&mut node.bloom, grown, 6.0);
            ease(&mut node.glow, (i == player.index) as u8 as f32, 9.0);
        }
        for node in &mut self.leaving {
            ease(&mut node.bloom, 0.0, 9.0);
        }
        self.leaving.retain(|node| node.bloom > 0.0);
    }

    fn node(player: &Player, i: usize, item: &Item, bloom: f32) -> Node {
        let glow = if i == player.index { bloom } else { 0.0 };
        Node { id: item.id, song: item.song, inserted: item.inserted, at: i as f32, bloom, glow }
    }

    /// 整条队列换掉了：直接就位，不从旧位置飞过来
    fn rebuild(&mut self, player: &Player) {
        self.nodes = player.queue.iter().enumerate().map(|(i, item)| Self::node(player, i, item, 1.0)).collect();
        self.leaving.clear();
        self.away = false;
        self.focus.target = player.index as f32;
        self.focus.value = self.focus.target;
    }

    fn update(&mut self, player: &Player) {
        let mut old: HashMap<u64, Node> = self.nodes.drain(..).map(|node| (node.id, node)).collect();
        for (i, item) in player.queue.iter().enumerate() {
            let node = old.remove(&item.id).unwrap_or_else(|| Self::node(player, i, item, 0.0));
            self.nodes.push(node);
        }
        self.leaving.extend(old.into_values());
    }

    pub fn moving(&self) -> bool {
        self.moving || self.focus.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::Library;

    fn settle(graph: &mut Graph, player: &Player) {
        (0..300).for_each(|_| graph.tick(player, 1.0 / 60.0));
        assert!(!graph.moving());
    }

    #[test]
    fn inserting_pushes_the_rest_down_smoothly() {
        let library = Library::demo();
        let mut player = Player::default();
        player.play(&library, 0, 1);
        let mut graph = Graph::new();
        settle(&mut graph, &player);
        let after = graph.nodes[2].id;

        player.play_next(&library, 12);
        graph.tick(&player, 0.016);
        assert!(graph.nodes[2].inserted && graph.nodes[2].bloom < 0.2);
        assert_eq!(graph.nodes[3].id, after);
        assert!((graph.nodes[3].at - 2.0).abs() < 0.3); // 从原位出发，没有跳
        settle(&mut graph, &player);
        assert_eq!((graph.nodes[3].at, graph.nodes[2].bloom), (3.0, 1.0));

        player.remove(2);
        graph.tick(&player, 0.016);
        assert_eq!(graph.leaving.len(), 1);
        settle(&mut graph, &player);
        assert!(graph.leaving.is_empty());
    }

    #[test]
    fn scrolling_stays_put_until_the_song_changes() {
        let library = Library::demo();
        let mut player = Player::default();
        player.play(&library, 0, 1);
        let mut graph = Graph::new();
        settle(&mut graph, &player);
        graph.scroll(5.0);
        settle(&mut graph, &player);
        assert_eq!(graph.focus.value, 6.0);
        graph.scroll(999.0);
        assert_eq!(graph.focus.value, 11.0);
        player.jump(&library, 9);
        settle(&mut graph, &player);
        assert_eq!(graph.focus.value, 9.0);
        graph.scroll(-4.0);
        graph.home();
        settle(&mut graph, &player);
        assert_eq!(graph.focus.value, 9.0);
    }
}
