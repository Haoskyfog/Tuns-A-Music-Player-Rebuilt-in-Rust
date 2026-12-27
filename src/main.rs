//! Tuns：连接 Apple Music 的播放器，像素和磨砂两种风格
//!
//! 操作：点横幅或播放条右侧的箭头展开“正在播放”，Esc 返回；
//! 拖动底部波形跳转，空格播放/暂停，← → 快退/快进 5 秒，S 切换风格，
//! L 开关歌词，M 换播放模式，⌘F 搜索，1~5 或 ↑ ↓ 切换氛围（换歌后恢复为跟随封面）
//!
//! `--demo` 用演示数据，不连接 Apple Music；`--shots` 只存截图

mod apple;
mod browse;
mod controls;
mod covers;
mod digits;
#[cfg(feature = "film")]
mod film;
mod geometry;
mod graph;
mod layers;
mod library;
mod lyrics;
mod mood;
mod motion;
mod overlay;
mod player;
mod renderer;
mod settings;
mod shots;
mod timeline;
mod ui;
mod view;
mod world;

use geometry::Geometry;
use layers::{Inputs, Outcome};
use mood::MOODS;
use renderer::Renderer;
use settings::Settings;
use std::{sync::Arc, time::{Duration, Instant}};
use ui::Action;
use view::View;
use world::World;
use wgpu::{CurrentSurfaceTexture, Instance, InstanceDescriptor, RequestAdapterOptions, Surface, SurfaceConfiguration};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    keyboard::{Key, NamedKey},
    window::{CursorIcon, Window, WindowId},
};

const IDLE_FRAME: Duration = Duration::from_millis(83); // 场景按 12 帧/秒跳动，平时画这么多就够，省电
const RAIN_FRAME: Duration = Duration::from_millis(33); // 雨丝要快一些
const FAST_FRAME: Duration = Duration::from_millis(8); // 过渡和拖动时跟上屏幕刷新率

fn main() {
    #[cfg(feature = "film")]
    if std::env::args().any(|arg| arg == "--film") {
        settings::adopt_old_files();
        return film::shoot();
    }
    if std::env::args().any(|arg| arg == "--shots") {
        shots::save_all("shots");
        return;
    }
    settings::log_crashes();
    settings::adopt_old_files();
    let demo = std::env::args().any(|arg| arg == "--demo");
    let settings = if demo { Settings::default() } else { Settings::load() };
    let mut world = if demo { World::demo() } else { World::idle() };
    if settings.connected {
        world.connect();
    }
    world.book.enabled = settings.lyrics;
    world.player.mode = settings.mode;
    world.player.hint = settings.playlist.clone();
    keep_awake();
    let event_loop = EventLoop::new().expect("无法创建事件循环");
    event_loop.run_app(&mut App::new(world, settings, demo)).expect("程序异常退出");
}

/// 窗口和它的画面。窗口要等系统通知后才能创建，所以 App 里存的是 Option。
struct Screen {
    window: Arc<Window>, // Arc：窗口由这里和 surface 共同持有
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    renderer: Renderer,
    /// 把系统的鼠标事件翻译给能点的三层界面：歌单页、正在播放页、播放条
    inputs: [egui_winit::State; 3],
}

struct App {
    screen: Option<Screen>,
    world: World,
    view: View,
    settings: Settings,
    demo: bool,
    /// 正在搜索框里打字，快捷键暂停
    typing: bool,
    command: bool,
    /// 鼠标在窗口里的位置（物理像素）
    mouse: (f32, f32),
    last_frame: Instant,
    last_tick: Instant,
    next_frame: Instant,
    /// 刚有鼠标或键盘操作，下一帧要尽快画
    awake: bool,
}

impl App {
    fn new(world: World, settings: Settings, demo: bool) -> Self {
        let now = Instant::now();
        let mut view = View::new();
        view.start_frosted(settings.frosted);
        Self { screen: None, world, view, settings, demo, typing: false, command: false, mouse: (0.0, 0.0), last_frame: now, last_tick: now, next_frame: now, awake: true }
    }

    fn redraw(&mut self) {
        let Some(screen) = &mut self.screen else { return };
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32();
        self.last_frame = now;

        // 动画每帧最多走 0.1 秒，窗口被遮住后再出现也不会跳变
        self.view.tick(&self.world, dt.min(0.1));
        let geometry = screen.geometry(&self.view);
        self.view.paint(&self.world.player, &geometry);

        let Some(outcome) = screen.draw(&self.world, &self.view, &geometry) else { return };
        if let Some(scroll) = outcome.scroll {
            self.view.browse.set_scroll(scroll);
        }
        self.view.find = false;
        self.typing = outcome.typing;
        if let Some(platform) = outcome.platform {
            // 输入法、剪贴板等
            screen.inputs[0].handle_platform_output(&screen.window, platform);
        }
        screen.window.set_cursor(match (self.view.dragging, self.view.hover, outcome.cursor) {
            (true, ..) => CursorIcon::Grabbing,
            (_, Some(_), _) => CursorIcon::Grab,
            (.., egui::CursorIcon::PointingHand) => CursorIcon::Pointer,
            _ => CursorIcon::Default,
        });
        if let Some(action) = outcome.action {
            self.act(action);
        }
    }

    /// 记住用户的选择；演示模式不改
    fn remember(&mut self, change: impl FnOnce(&mut Settings)) {
        change(&mut self.settings);
        if !self.demo {
            self.settings.save();
        }
    }

    fn act(&mut self, action: Action) {
        perform(&mut self.world, &mut self.view, &action);
        match action {
            Action::Play(playlist, _) => {
                let id = self.world.library.playlists.get(playlist).map(|list| list.id.clone());
                self.world.player.hint = id.clone();
                self.remember(|settings| settings.playlist = id);
            }
            Action::Mode(mode) => self.remember(|settings| settings.mode = mode),
            Action::Frosted(frosted) => self.remember(|settings| settings.frosted = frosted),
            Action::Lyrics(on) => self.remember(|settings| settings.lyrics = on),
            Action::Connect => {
                self.world.connect();
                self.remember(|settings| settings.connected = true);
            }
            Action::OpenMusic => open(&["-a", "Music"]),
            Action::OpenPrivacy => open(&["x-apple.systempreferences:com.apple.preference.security?Privacy_Automation"]),
            _ => {}
        }
    }

    fn mouse_moved(&mut self, position: PhysicalPosition<f64>) {
        self.mouse = (position.x as f32, position.y as f32);
        let Some(screen) = &self.screen else { return };
        let (x, y) = screen.geometry(&self.view).to_wave(self.mouse.0, self.mouse.1);
        self.view.hover = timeline::contains(x, y).then_some(x);
        // 拖动开始后，鼠标移出进度条也继续跟随
        if self.view.dragging {
            self.world.player.scrub(timeline::progress_at(x));
        }
    }

    fn mouse_button(&mut self, pressed: bool) {
        if self.view.dragging && !pressed {
            self.world.player.settle(); // 松手时才真正跳转
        }
        self.view.dragging = pressed && self.view.hover.is_some() && !self.world.player.queue.is_empty();
        if let (true, Some(x)) = (self.view.dragging, self.view.hover) {
            self.world.player.scrub(timeline::progress_at(x));
        }
    }

    fn key(&mut self, key: Key<&str>, repeat: bool) {
        if self.command {
            if key == Key::Character("f") {
                self.view.set_expanded(false);
                self.view.find = true;
            }
            return;
        }
        if self.typing {
            return; // 交给搜索框
        }
        match key {
            // 快进快退可以按住不放，其他键只响应第一下
            Key::Named(NamedKey::ArrowRight) => self.world.player.skip(5.0),
            Key::Named(NamedKey::ArrowLeft) => self.world.player.skip(-5.0),
            _ if repeat => {}
            Key::Named(NamedKey::Escape) if self.view.expanded() => self.view.set_expanded(false),
            Key::Named(NamedKey::Escape) => self.act(Action::Search(String::new())),
            Key::Named(NamedKey::Space) => self.act(Action::Toggle),
            Key::Named(NamedKey::ArrowDown) => self.view.turn_mood(1, &self.world),
            Key::Named(NamedKey::ArrowUp) => self.view.turn_mood(MOODS.len() - 1, &self.world),
            Key::Character("s" | "S") => self.act(Action::Frosted(!self.view.frosted())),
            Key::Character("m" | "M") => self.act(Action::Mode(self.world.player.mode.following())),
            Key::Character("l" | "L") => self.act(Action::Lyrics(!self.world.book.enabled)),
            Key::Character(text) => {
                if let Ok(n @ 1..=5) = text.parse::<usize>() {
                    self.view.choose_mood(n - 1);
                }
            }
            _ => {}
        }
    }
}

impl Screen {
    fn new(event_loop: &ActiveEventLoop) -> Self {
        let attributes = Window::default_attributes()
            .with_title("Tuns")
            .with_inner_size(LogicalSize::new(1220, 780))
            .with_min_inner_size(LogicalSize::new(1160, 680));
        // 标题栏透明，磨砂背景一直铺到窗口顶部
        #[cfg(target_os = "macos")]
        let attributes = {
            use winit::platform::macos::WindowAttributesExtMacOS;
            attributes.with_titlebar_transparent(true).with_title_hidden(true).with_fullsize_content_view(true)
        };
        let window = Arc::new(event_loop.create_window(attributes).expect("无法创建窗口"));

        let instance = Instance::new(InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window.clone()).expect("无法创建画面");
        let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))
        .expect("找不到显卡");

        let size = window.inner_size();
        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .expect("显卡不支持这个窗口");
        // 调色板已经是 sRGB 数值，不需要显卡再转换一次
        config.format = config.format.remove_srgb_suffix();

        let renderer = Renderer::new(&adapter, config.format);
        surface.configure(&renderer.device, &config);
        let inputs = [&renderer.layers.library, &renderer.layers.playing, &renderer.layers.bar].map(|layer| {
            let scale = Some(window.scale_factor() as f32);
            egui_winit::State::new(layer.ctx.clone(), egui::ViewportId::ROOT, &window, scale, None, None)
        });
        Self { window, surface, config, renderer, inputs }
    }

    fn geometry(&self, view: &View) -> Geometry {
        Geometry::new(self.config.width, self.config.height, self.window.scale_factor() as f32, view.expand.value)
    }

    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.surface.configure(&self.renderer.device, &self.config);
        }
    }

    fn draw(&mut self, world: &World, view: &View, g: &Geometry) -> Option<Outcome> {
        let frame = match self.surface.get_current_texture() {
            CurrentSurfaceTexture::Success(frame) | CurrentSurfaceTexture::Suboptimal(frame) => frame,
            CurrentSurfaceTexture::Outdated | CurrentSurfaceTexture::Lost => {
                self.surface.configure(&self.renderer.device, &self.config);
                return None;
            }
            // 被遮住或暂时取不到画面：跳过这一帧
            _ => return None,
        };
        let [library, playing, bar] = &mut self.inputs;
        let inputs = Inputs {
            library: library.take_egui_input(&self.window),
            playing: playing.take_egui_input(&self.window),
            bar: bar.take_egui_input(&self.window),
        };
        let target = renderer::view(&frame.texture);
        let result = self.renderer.draw(world, view, g, inputs, &target);
        self.renderer.queue.present(frame);
        Some(result)
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_none() {
            self.screen = Some(Screen::new(event_loop));
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        self.awake |= !matches!(event, WindowEvent::RedrawRequested);
        // 键盘只在搜索框里打字时交给 egui，其余事件都给
        let keyboard = matches!(event, WindowEvent::KeyboardInput { .. } | WindowEvent::Ime(_));
        if let Some(screen) = &mut self.screen
            && !matches!(event, WindowEvent::RedrawRequested)
            && (!keyboard || self.typing)
        {
            for input in &mut screen.inputs {
                let _ = input.on_window_event(&screen.window, &event);
            }
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(screen) = &mut self.screen {
                    screen.resize(size.width, size.height);
                    screen.window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => self.redraw(),
            WindowEvent::CursorMoved { position, .. } => self.mouse_moved(position),
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => {
                self.mouse_button(state == ElementState::Pressed)
            }
            WindowEvent::CursorLeft { .. } => self.view.hover = None,
            // 切到别的程序时，可能收不到松开鼠标的通知
            WindowEvent::Focused(false) => self.mouse_button(false),
            WindowEvent::ModifiersChanged(modifiers) => self.command = modifiers.state().super_key(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                self.key(event.logical_key.as_ref(), event.repeat)
            }
            _ => {}
        }
    }

    /// 事件处理完后调用：到点就请求重绘，否则睡到下一帧
    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let fast = self.awake
            || self.view.busy()
            || self.screen.as_ref().is_some_and(|screen| screen.renderer.layers.moving(self.view.expanded()));
        // 动画刚开始时，不必等完上一个慢帧
        if fast {
            self.next_frame = self.next_frame.min(now + FAST_FRAME);
        }
        if now >= self.next_frame {
            // 播放队列在这里推进，不依赖画面：窗口被遮住、不重画时也要准时接歌
            self.world.tick((now - self.last_tick).as_secs_f32(), self.view.dragging);
            self.last_tick = now;
            self.awake = false;
            self.next_frame = now
                + match (fast, self.view.raining()) {
                    (true, _) => FAST_FRAME,
                    (_, true) => RAIN_FRAME,
                    _ => IDLE_FRAME,
                };
            if let Some(screen) = &self.screen {
                screen.window.request_redraw();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
    }
}

/// 用户的操作如何改变播放状态和画面。宣传片里的虚拟鼠标也走这里
fn perform(world: &mut World, view: &mut View, action: &Action) {
    let World { library, player, .. } = world;
    match *action {
        Action::Play(playlist, index) => player.play(library, playlist, index),
        Action::Jump(index) => {
            player.jump(library, index);
            view.graph.home();
        }
        Action::PlayNext(song) => player.play_next(library, song),
        Action::PlayLater(song) => player.play_later(library, song),
        Action::Remove(index) => player.remove(index),
        Action::Mode(mode) => player.set_mode(mode),
        Action::Scroll(by) => view.graph.scroll(by),
        Action::Home => view.graph.home(),
        Action::Open(playlist) => view.browse.open(library, playlist),
        Action::Search(ref query) => view.browse.search(library, query.clone()),
        Action::Toggle => player.toggle(),
        Action::Next => player.next(library),
        Action::Previous => player.previous(library),
        Action::Expand(expanded) => view.set_expanded(expanded),
        Action::Like(song) => world.like(song),
        Action::Frosted(frosted) => view.set_frosted(frosted),
        Action::Lyrics(on) => {
            world.book.enabled = on;
            if on {
                view.set_expanded(true); // 歌词在播放页里
            }
        }
        Action::Connect | Action::OpenMusic | Action::OpenPrivacy => {}
    }
    if let Some(tap) = ui::tap(action) {
        view.controls.tap(tap);
    }
}

/// 用系统的 open 命令打开程序或设置页
fn open(args: &[&str]) {
    let _ = std::process::Command::new("/usr/bin/open").args(args).spawn();
}

/// 窗口被遮住时，macOS 会让程序“打盹”，计时就不准了，接歌会晚。
/// 这里声明正在做用户需要的事；不影响电脑自己睡眠
fn keep_awake() {
    #[cfg(target_os = "macos")]
    {
        use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
        let reason = NSString::from_str("按播放队列准时接上下一首歌");
        let activity = NSProcessInfo::processInfo()
            .beginActivityWithOptions_reason(NSActivityOptions::UserInitiatedAllowingIdleSystemSleep, &reason);
        std::mem::forget(activity); // 一直保持到程序退出
    }
}
