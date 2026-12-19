//! The window: events in, frames out.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use alacritty_terminal::event::Event;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Point, Side};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::{ClipboardType, TermMode, viewport_to_point};
use arboard::{GetExtLinux, LinuxClipboardKind, SetExtLinux};
use winit::application::ApplicationHandler;
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event::{ElementState, Ime, KeyEvent, MouseButton, MouseScrollDelta, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{Key, ModifiersState, NamedKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::platform::wayland::WindowAttributesExtWayland;
use winit::window::{CursorIcon, Fullscreen, Icon, UserAttentionType, Window, WindowId};

use crate::config::{self, Config, clamp_size};
use crate::font::Fonts;
use crate::glitch::Glitch;
use crate::input;
use crate::layout::Layout;
use crate::mouse::{self, Action, Button};
use crate::palette::Palette;
use crate::panel::{ITEMS, Item, Panel};
use crate::plant::Plant;
use crate::render::{self, Frame, Renderer};
use crate::runes::transliterate;
use crate::scene::{self, Hits, Quad, Tab, View};
use crate::session::{Command, Session, SessionId, Sink, Size};
use crate::snapshot::measure;

/// Something from another thread for the window to deal with.
#[derive(Debug)]
pub enum Wake {
    Session(SessionId, Event),
    Config(Box<Result<Config, String>>),
    /// The desktop's reduced-motion setting.
    DesktopStill(bool),
}

const BLINK: f64 = 0.53;
const ALARM: f64 = 0.45;
const PLANT: f64 = 5.0;
/// Seconds between ambient frames when the processor is doing the drawing.
const SOFTWARE_PACE: f64 = 0.25;
const DOUBLE_CLICK: f64 = 0.35;

pub fn run(config: Config, path: Option<PathBuf>, command: Command, fullscreen: bool) -> Result<(), String> {
    let event_loop = EventLoop::<Wake>::with_user_event().build().map_err(|e| {
        log::info!("{e}");
        "could not open a display. Is this a graphical session?".to_string()
    })?;
    let proxy = event_loop.create_proxy();
    if let Some(path) = path.clone() {
        watch_config(path, proxy.clone());
    }
    if config.signal.still.is_none() {
        ask_desktop(proxy.clone());
    }
    let palette = config.palette()?;
    let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.subsec_nanos());
    let mut app = App {
        proxy,
        path,
        palette,
        config,
        first: command,
        fullscreen,
        desktop_still: false,
        start: Instant::now(),
        glitch: Glitch::new(seed),
        screen: None,
        sessions: Vec::new(),
        active: 0,
        next_id: 1,
        panel: None,
        plant: String::new(),
        runes: String::new(),
        plant_due: 0.0,
        mods: ModifiersState::empty(),
        pointer: Pointer::default(),
        hits: Hits::default(),
        preedit: String::new(),
        clipboard: None,
        focused: true,
        hidden: false,
        dirty: true,
        requested: false,
        last_frame: 0.0,
        settle_until: 0.0,
        alarm_at: f64::NEG_INFINITY,
        blink_from: 0.0,
        blink_shown: true,
        failure: None,
    };
    event_loop.run_app(&mut app).map_err(|e| e.to_string())?;
    app.failure.map_or(Ok(()), Err)
}

/// Look at the config file once a second, and send it when it changes.
fn watch_config(path: PathBuf, proxy: EventLoopProxy<Wake>) {
    let stamp = move |p: &PathBuf| std::fs::metadata(p).and_then(|m| Ok((m.modified()?, m.len()))).ok();
    std::thread::spawn(move || {
        let mut last = stamp(&path);
        loop {
            std::thread::sleep(Duration::from_secs(1));
            let now = stamp(&path);
            if now != last {
                last = now;
                if proxy.send_event(Wake::Config(Box::new(Config::load(&path)))).is_err() {
                    return;
                }
            }
        }
    });
}

/// Ask whether the desktop has animations turned off.
fn ask_desktop(proxy: EventLoopProxy<Wake>) {
    std::thread::spawn(move || {
        let answer = std::process::Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .output();
        if answer.is_ok_and(|o| o.status.success() && o.stdout.starts_with(b"false")) {
            let _ = proxy.send_event(Wake::DesktopStill(true));
        }
    });
}

struct Screen {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    surface_config: wgpu::SurfaceConfiguration,
    device: wgpu::Device,
    renderer: Renderer,
    fonts: Fonts,
    layout: Layout,
    supersample: u32,
    quads: Vec<Quad>,
    /// No graphics card: every frame costs the processor dearly.
    software: bool,
}

#[derive(Default)]
struct Pointer {
    at: (f32, f32),
    cell: (usize, usize),
    held: Option<Button>,
    selecting: bool,
    /// Lines to scroll per step while dragging past the top or bottom.
    pull: i32,
    pull_due: f64,
    clicks: u32,
    last_click: f64,
    /// Part of a line left over from a smooth wheel.
    wheel: f32,
    link: Option<Link>,
}

#[derive(Clone, Debug, PartialEq)]
struct Link {
    row: usize,
    from: usize,
    to: usize,
    uri: String,
}

struct App {
    proxy: EventLoopProxy<Wake>,
    path: Option<PathBuf>,
    config: Config,
    palette: Palette,
    first: Command,
    fullscreen: bool,
    desktop_still: bool,
    start: Instant,
    glitch: Glitch,
    screen: Option<Screen>,
    sessions: Vec<Session>,
    active: usize,
    next_id: SessionId,
    panel: Option<Panel>,
    plant: String,
    runes: String,
    plant_due: f64,
    mods: ModifiersState,
    pointer: Pointer,
    hits: Hits,
    preedit: String,
    clipboard: Option<arboard::Clipboard>,
    focused: bool,
    hidden: bool,
    /// The picture has changed and its quads have to be built again.
    dirty: bool,
    /// A redraw has been asked for and has not come yet.
    requested: bool,
    last_frame: f64,
    /// Until when the phosphor is still fading from the last change.
    settle_until: f64,
    alarm_at: f64,
    blink_from: f64,
    blink_shown: bool,
    failure: Option<String>,
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.screen.is_some() {
            return;
        }
        if let Err(e) = self.open(event_loop) {
            self.failure = Some(e);
            event_loop.exit();
        }
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, wake: Wake) {
        match wake {
            Wake::Session(id, event) => self.session_event(event_loop, id, event),
            Wake::Config(loaded) => match *loaded {
                Ok(config) => self.apply(config),
                Err(e) => log::error!("{e}"),
            },
            Wake::DesktopStill(still) => {
                self.desktop_still = still;
                self.dirty = true;
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => self.resized(size),
            WindowEvent::ScaleFactorChanged { .. } => self.relayout(),
            WindowEvent::RedrawRequested => self.draw(event_loop),
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                self.requested = false;
                self.dirty |= !hidden;
            }
            WindowEvent::Focused(focused) => self.focus(focused),
            WindowEvent::ModifiersChanged(mods) => {
                self.mods = mods.state();
                self.update_link();
            }
            WindowEvent::KeyboardInput { event, is_synthetic, .. } => {
                if event.state == ElementState::Pressed && !is_synthetic {
                    self.key(event_loop, &event);
                }
            }
            WindowEvent::Ime(ime) => self.ime(ime),
            WindowEvent::CursorMoved { position, .. } => self.pointer_moved(position),
            WindowEvent::MouseInput { state, button, .. } => self.click(event_loop, state, button),
            WindowEvent::MouseWheel { delta, .. } => self.wheel(delta),
            _ => {}
        }
    }

    /// Let go of everything that uses the display while there still is one. The
    /// event loop closes the connection as it ends, and on Wayland a surface
    /// dropped after that takes the program down with it.
    fn exiting(&mut self, _: &ActiveEventLoop) {
        self.sessions.clear();
        self.clipboard = None;
        self.screen = None;
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if event_loop.exiting() {
            return;
        }
        let now = self.now();
        self.tick(now);
        let due = self.next_frame(now);
        let Some(screen) = &self.screen else { return };
        event_loop.set_control_flow(if self.hidden || self.requested {
            ControlFlow::Wait
        } else if due <= now {
            self.requested = true;
            screen.window.request_redraw();
            ControlFlow::Wait
        } else {
            ControlFlow::WaitUntil(self.start + Duration::from_secs_f64(due))
        });
    }
}

impl App {
    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    fn still(&self) -> bool {
        self.config.signal.still.unwrap_or(self.desktop_still)
    }

    fn session(&self) -> Option<&Session> {
        self.sessions.get(self.active)
    }

    fn mode(&self) -> TermMode {
        self.session().map_or(TermMode::NONE, |s| *s.term.lock().mode())
    }

    fn write(&self, bytes: Vec<u8>) {
        if let Some(s) = self.session() {
            s.write(bytes);
        }
    }

    // ---- opening and sizing ------------------------------------------------

    fn open(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let attributes = Window::default_attributes()
            .with_title("Dysterm")
            .with_inner_size(LogicalSize::new(1080.0, 700.0))
            .with_min_inner_size(LogicalSize::new(160.0, 100.0))
            .with_window_icon(icon())
            .with_fullscreen(self.fullscreen.then_some(Fullscreen::Borderless(None)));
        // Ties the window to its desktop entry. On X11 this sets WM_CLASS too.
        let attributes = WindowAttributesExtWayland::with_name(attributes, "dysterm", "dysterm");
        let window = event_loop.create_window(attributes).map_err(|e| format!("could not open a window: {e}"))?;
        let window = Arc::new(window);
        window.set_ime_allowed(true);

        let instance = render::instance();
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let gpu = render::connect(&instance, Some(&surface))?;
        let size = window.inner_size();
        let caps = surface.get_capabilities(&gpu.adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .or_else(|| caps.formats.first().copied())
            .ok_or("the graphics device cannot draw to this window")?;
        let surface_config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            alpha_mode: caps
                .alpha_modes
                .iter()
                .copied()
                .find(|m| *m == wgpu::CompositeAlphaMode::Opaque)
                .unwrap_or(wgpu::CompositeAlphaMode::Auto),
            view_formats: vec![],
            desired_maximum_frame_latency: 1,
        };
        surface.configure(&gpu.device, &surface_config);

        let software = gpu.adapter.get_info().device_type == wgpu::DeviceType::Cpu;
        let device = gpu.device.clone();
        let mut renderer = Renderer::new(gpu.device, gpu.queue, format);
        let mut fonts = self.load_fonts();
        let scale = window.scale_factor() as f32;
        let (w, h) = (surface_config.width, surface_config.height);
        let supersample = renderer.supersample(w, h, scale, self.config.tube.curvature);
        let layout = measure(&mut fonts, &self.config, (w, h), scale, supersample);
        renderer.resize(w, h, supersample);
        self.screen = Some(Screen {
            window,
            surface,
            surface_config,
            device,
            renderer,
            fonts,
            layout,
            supersample,
            quads: Vec::new(),
            software,
        });
        self.spawn(&self.first.clone()).map_err(|e| format!("could not start the program: {e}"))
    }

    fn load_fonts(&self) -> Fonts {
        let (fonts, warning) = Fonts::new(&self.config.font.family);
        if let Some(w) = warning {
            log::warn!("{w}");
        }
        fonts
    }

    fn resized(&mut self, size: PhysicalSize<u32>) {
        if let Some(s) = &mut self.screen {
            if size.width == 0 || size.height == 0 {
                return;
            }
            (s.surface_config.width, s.surface_config.height) = (size.width, size.height);
            s.surface.configure(&s.device, &s.surface_config);
        }
        self.relayout();
    }

    fn relayout(&mut self) {
        let Some(s) = &mut self.screen else { return };
        let scale = s.window.scale_factor() as f32;
        let (w, h) = (s.surface_config.width, s.surface_config.height);
        s.supersample = s.renderer.supersample(w, h, scale, self.config.tube.curvature);
        s.layout = measure(&mut s.fonts, &self.config, (w, h), scale, s.supersample);
        s.renderer.resize(w, h, s.supersample);
        for session in &self.sessions {
            session.resize(Size::of(&s.layout));
        }
        self.pointer.link = None;
        self.dirty = true;
    }

    /// Take on new settings while running.
    fn apply(&mut self, config: Config) {
        let Ok(palette) = config.palette() else { return };
        let new_font = config.font.family != self.config.font.family;
        self.config = config;
        self.palette = palette;
        if new_font {
            let fonts = self.load_fonts();
            if let Some(s) = &mut self.screen {
                s.fonts = fonts;
            }
        }
        for session in &self.sessions {
            session.reconfigure(&self.config);
        }
        self.relayout();
    }

    // ---- sessions ----------------------------------------------------------

    fn spawn(&mut self, command: &Command) -> std::io::Result<()> {
        let Some(screen) = &self.screen else { return Ok(()) };
        let sink = Sink::Window(self.proxy.clone());
        let session = Session::spawn(self.next_id, command, &self.config, Size::of(&screen.layout), sink)?;
        self.next_id += 1;
        let at = if self.sessions.is_empty() { 0 } else { self.active + 1 };
        self.sessions.insert(at, session);
        self.show(at);
        Ok(())
    }

    fn new_tab(&mut self) {
        let command = Command { dir: self.session().and_then(Session::dir), ..Default::default() };
        if let Err(e) = self.spawn(&command) {
            log::error!("could not open a tab: {e}");
        }
    }

    fn show(&mut self, index: usize) {
        if index >= self.sessions.len() {
            return;
        }
        self.active = index;
        self.sessions[index].rang = false;
        self.preedit.clear();
        self.pointer.selecting = false;
        self.pointer.link = None;
        self.retitle();
        self.wake_cursor();
    }

    fn close(&mut self, event_loop: &ActiveEventLoop, index: usize) {
        if index >= self.sessions.len() {
            return;
        }
        self.sessions.remove(index);
        if self.sessions.is_empty() {
            event_loop.exit();
            return;
        }
        let next = if index < self.active { self.active - 1 } else { self.active };
        self.show(next.min(self.sessions.len() - 1));
    }

    fn retitle(&mut self) {
        let Some(title) = self.session().map(|s| s.title.clone()) else { return };
        self.runes = transliterate(&title);
        if let Some(screen) = &self.screen {
            screen.window.set_title(&format!("{title} - Dysterm"));
        }
        self.dirty = true;
    }

    fn session_event(&mut self, event_loop: &ActiveEventLoop, id: SessionId, event: Event) {
        let Some(index) = self.sessions.iter().position(|s| s.id == id) else { return };
        let here = index == self.active;
        match event {
            Event::Wakeup | Event::CursorBlinkingChange | Event::MouseCursorDirty => self.dirty |= here,
            Event::Title(title) => {
                self.sessions[index].title = title.chars().filter(|c| !c.is_control()).take(200).collect();
                self.dirty = true;
                if here {
                    self.retitle();
                }
            }
            Event::ResetTitle => {
                self.sessions[index].title = "shell".into();
                if here {
                    self.retitle();
                }
            }
            Event::PtyWrite(text) => self.sessions[index].write(text.into_bytes()),
            Event::ColorRequest(slot, reply) => {
                let set = self.sessions[index].term.lock().colors()[slot];
                let color = set.unwrap_or_else(|| self.palette.index(slot));
                self.sessions[index].write(reply(color).into_bytes());
            }
            Event::TextAreaSizeRequest(reply) => {
                if let Some(s) = &self.screen {
                    self.sessions[index].write(reply(Size::of(&s.layout).window()).into_bytes());
                }
            }
            Event::ClipboardStore(kind, text) => self.copy(kind, text),
            // Letting programs read the clipboard would hand it to anything
            // that can print to the terminal.
            Event::ClipboardLoad(..) => {}
            Event::Bell => {
                self.alarm_at = self.now();
                self.sessions[index].rang = !here;
                self.dirty = true;
                if let Some(s) = self.screen.as_ref().filter(|_| !self.focused) {
                    s.window.request_user_attention(Some(UserAttentionType::Informational));
                }
            }
            Event::ChildExit(_) => self.sessions[index].ended = true,
            Event::Exit => {
                self.sessions[index].ended = true;
                self.dirty = true;
                if !self.sessions[index].hold {
                    self.close(event_loop, index);
                }
            }
        }
    }

    // ---- clipboard ---------------------------------------------------------

    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            match arboard::Clipboard::new() {
                Ok(c) => self.clipboard = Some(c),
                Err(e) => log::warn!("no clipboard: {e}"),
            }
        }
        self.clipboard.as_mut()
    }

    fn copy(&mut self, kind: ClipboardType, text: String) {
        let kind = linux_kind(kind);
        if let Some(c) = self.clipboard() {
            if let Err(e) = c.set().clipboard(kind).text(text) {
                log::warn!("could not copy: {e}");
            }
        }
    }

    fn copy_selection(&mut self, kind: ClipboardType) {
        let text = self.session().and_then(|s| s.term.lock().selection_to_string());
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            self.copy(kind, text);
        }
    }

    fn paste(&mut self, kind: ClipboardType) {
        let kind = linux_kind(kind);
        let Some(text) = self.clipboard().and_then(|c| c.get().clipboard(kind).text().ok()) else { return };
        let mode = self.mode();
        self.typed(input::paste(&text, mode));
    }

    /// Send something the user entered: back to the live screen, selection gone.
    fn typed(&mut self, bytes: Vec<u8>) {
        if let Some(s) = self.session() {
            {
                let mut term = s.term.lock();
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            }
            s.write(bytes);
        }
        self.wake_cursor();
    }

    /// Start the blink again from lit, so the cursor is visible while typing.
    fn wake_cursor(&mut self) {
        self.blink_from = self.now();
        self.blink_shown = true;
        self.dirty = true;
    }

    // ---- keyboard ----------------------------------------------------------

    fn key(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) {
        if self.shortcut(event_loop, event) || self.panel_key(event) {
            return;
        }
        let ended = self.session().is_some_and(|s| s.ended);
        if ended {
            if matches!(event.logical_key, Key::Named(NamedKey::Enter | NamedKey::Escape)) {
                self.close(event_loop, self.active);
            }
            return;
        }
        let text = event.text_with_all_modifiers();
        if let Some(bytes) = input::encode(&event.logical_key, text, self.mods, self.mode()) {
            self.typed(bytes);
        }
    }

    fn shortcut(&mut self, event_loop: &ActiveEventLoop, event: &KeyEvent) -> bool {
        let (ctrl, shift, alt) = (self.mods.control_key(), self.mods.shift_key(), self.mods.alt_key());
        // The key itself, whatever Shift made of it.
        let plain = event.key_without_modifiers();
        let letter = match &plain {
            Key::Character(c) => c.to_lowercase(),
            _ => String::new(),
        };
        let named = match &event.logical_key {
            Key::Named(n) => Some(*n),
            _ => None,
        };

        if ctrl && shift && !alt {
            match letter.as_str() {
                "c" => self.copy_selection(ClipboardType::Clipboard),
                "v" => self.paste(ClipboardType::Clipboard),
                "t" => self.new_tab(),
                "w" => self.close(event_loop, self.active),
                "n" => self.new_window(),
                "q" => event_loop.exit(),
                "p" => self.toggle_panel(),
                "s" => {
                    let still = self.still();
                    self.config.signal.still = Some(!still);
                    self.dirty = true;
                }
                // The same key as zoom, on layouts where + needs Shift.
                "=" | "+" => self.zoom(1.0),
                _ => match named {
                    Some(NamedKey::ArrowUp) => self.turn_dial(1),
                    Some(NamedKey::ArrowDown) => self.turn_dial(-1),
                    _ => return false,
                },
            }
            return true;
        }
        if ctrl && !shift && !alt {
            match letter.as_str() {
                "=" | "+" => self.zoom(1.0),
                "-" => self.zoom(-1.0),
                "0" => {
                    self.config.font.size = config::Font::default().size;
                    self.relayout();
                }
                _ => {
                    let n = self.sessions.len();
                    match named {
                        Some(NamedKey::PageDown) => self.show((self.active + 1) % n.max(1)),
                        Some(NamedKey::PageUp) => self.show((self.active + n - 1) % n.max(1)),
                        _ => return false,
                    }
                }
            }
            return true;
        }
        if alt && !ctrl && !shift {
            // Only taken when there are tabs to go to; Alt+digit is used by
            // shells and editors.
            if let Some(n) = letter.parse::<usize>().ok().filter(|n| (1..=9).contains(n)) {
                if self.sessions.len() > 1 {
                    self.show(n - 1);
                    return true;
                }
            }
            return false;
        }
        if shift && !ctrl && !alt {
            let scroll = match named {
                Some(NamedKey::PageUp) => Scroll::PageUp,
                Some(NamedKey::PageDown) => Scroll::PageDown,
                Some(NamedKey::Home) => Scroll::Top,
                Some(NamedKey::End) => Scroll::Bottom,
                Some(NamedKey::Insert) => {
                    self.paste(ClipboardType::Selection);
                    return true;
                }
                _ => return false,
            };
            // Full-screen programs have no scrollback and may want these keys.
            if self.mode().contains(TermMode::ALT_SCREEN) {
                return false;
            }
            self.scroll(scroll);
            return true;
        }
        if named == Some(NamedKey::F11) && self.mods.is_empty() {
            if let Some(s) = &self.screen {
                let to = s.window.fullscreen().is_none().then_some(Fullscreen::Borderless(None));
                s.window.set_fullscreen(to);
            }
            return true;
        }
        false
    }

    fn panel_key(&mut self, event: &KeyEvent) -> bool {
        let still = self.still();
        let Some(panel) = &mut self.panel else { return false };
        let before = self.config.clone();
        match event.logical_key.as_ref() {
            Key::Named(NamedKey::Escape) | Key::Character("q") => self.panel = None,
            Key::Named(NamedKey::ArrowUp) | Key::Character("k") => panel.step(-1),
            Key::Named(NamedKey::ArrowDown) | Key::Character("j") => panel.step(1),
            Key::Named(NamedKey::ArrowLeft) | Key::Character("h") => panel.turn(&mut self.config, still, -1.0),
            Key::Named(NamedKey::ArrowRight | NamedKey::Enter | NamedKey::Space) | Key::Character("l") => {
                panel.turn(&mut self.config, still, 1.0);
            }
            Key::Character("r" | "R") => panel.reset(&mut self.config),
            Key::Character("s" | "S") => {
                let saved = match &self.path {
                    Some(path) => config::save(path, &self.config),
                    None => Err("no config directory".into()),
                };
                panel.message = Some(match saved {
                    Ok(()) => "SAVED".into(),
                    Err(e) => format!("NOT SAVED: {e}"),
                });
            }
            _ => {}
        }
        if self.config != before {
            self.relayout();
        }
        self.dirty = true;
        true
    }

    fn toggle_panel(&mut self) {
        self.panel = match self.panel {
            Some(_) => None,
            None => Some(Panel { selected: ITEMS.iter().position(|i| i.0 == Item::Level).unwrap_or(0), message: None }),
        };
        self.dirty = true;
    }

    fn turn_dial(&mut self, by: i64) {
        self.config.set_level(self.config.level().step(by));
        self.dirty = true;
    }

    fn zoom(&mut self, by: f32) {
        self.config.font.size = clamp_size(self.config.font.size + by);
        self.relayout();
    }

    fn new_window(&self) {
        let Ok(program) = std::env::current_exe() else { return };
        let mut command = std::process::Command::new(program);
        if let Some(dir) = self.session().and_then(Session::dir) {
            command.current_dir(dir);
        }
        detach(command);
    }

    fn scroll(&mut self, by: Scroll) {
        if let Some(s) = self.session() {
            s.term.lock().scroll_display(by);
        }
        self.pointer.link = None;
        self.dirty = true;
    }

    fn ime(&mut self, ime: Ime) {
        match ime {
            Ime::Preedit(text, _) => self.preedit = text,
            Ime::Commit(text) => {
                self.preedit.clear();
                if self.panel.is_none() {
                    self.typed(text.into_bytes());
                }
            }
            Ime::Enabled => {}
            Ime::Disabled => self.preedit.clear(),
        }
        self.dirty = true;
    }

    fn focus(&mut self, focused: bool) {
        self.focused = focused;
        if self.mode().contains(TermMode::FOCUS_IN_OUT) {
            self.write(if focused { b"\x1b[I".to_vec() } else { b"\x1b[O".to_vec() });
        }
        self.wake_cursor();
    }

    // ---- mouse -------------------------------------------------------------

    /// Send the program a mouse report if it wants one.
    fn report(&self, action: Action, button: Button) -> bool {
        let mode = self.mode();
        if self.panel.is_some() || !mouse::wanted(action, button, self.mods, mode) {
            return false;
        }
        if let Some(bytes) = mouse::encode(action, button, self.pointer.cell, self.mods, mode) {
            self.write(bytes);
        }
        true
    }

    fn pointer_moved(&mut self, to: PhysicalPosition<f64>) {
        let Some(screen) = &self.screen else { return };
        let layout = screen.layout;
        self.pointer.at = (to.x as f32, to.y as f32);
        let (x, y) = self.pointer.at;
        let (col, row, right) = layout.cell_at(x, y);
        let moved = (col, row) != self.pointer.cell;
        self.pointer.cell = (col, row);

        if self.pointer.selecting {
            self.extend_selection(col, row, right);
            // Past the edge, keep scrolling for as long as the button is held.
            let (_, ty) = layout.through_glass(x, y);
            let over = ty - (layout.text.y + layout.text.h);
            let under = layout.text.y - ty;
            let lines = |d: f32| 1 + (d / layout.cell.1) as i32;
            self.pointer.pull = if under > 0.0 {
                lines(under)
            } else if over > 0.0 {
                -lines(over)
            } else {
                0
            };
            return;
        }
        if moved {
            self.report(Action::Move, self.pointer.held.unwrap_or(Button::None));
            self.update_link();
        }
        let on_key = self.hits.tabs.iter().chain(&self.hits.dial).any(|r| r.contains(x, y));
        let icon = if self.pointer.link.is_some() || on_key {
            CursorIcon::Pointer
        } else if !layout.glass.contains(x, y)
            || self.panel.is_some()
            || (self.mode().intersects(TermMode::MOUSE_MODE) && !self.mods.shift_key())
        {
            CursorIcon::Default
        } else {
            CursorIcon::Text
        };
        if let Some(s) = &self.screen {
            s.window.set_cursor(icon);
        }
    }

    fn extend_selection(&mut self, col: usize, row: usize, right: bool) {
        if let Some(s) = self.session() {
            let mut term = s.term.lock();
            let point = viewport_to_point(term.grid().display_offset(), Point::new(row, Column(col)));
            if let Some(selection) = &mut term.selection {
                selection.update(point, side(right));
            }
        }
        self.dirty = true;
    }

    fn click(&mut self, event_loop: &ActiveEventLoop, state: ElementState, button: MouseButton) {
        let Some(layout) = self.screen.as_ref().map(|s| s.layout) else { return };
        let (x, y) = self.pointer.at;
        let button = match button {
            MouseButton::Left => Button::Left,
            MouseButton::Middle => Button::Middle,
            MouseButton::Right => Button::Right,
            _ => return,
        };

        if state == ElementState::Released {
            let was_held = self.pointer.held == Some(button);
            if was_held {
                self.pointer.held = None;
            }
            if button == Button::Left && self.pointer.selecting {
                (self.pointer.selecting, self.pointer.pull) = (false, 0);
                if self.config.terminal.copy_on_select {
                    self.copy_selection(ClipboardType::Selection);
                }
            } else if was_held {
                self.report(Action::Release, button);
            }
            return;
        }

        if let Some(i) = self.hits.tabs.iter().position(|r| r.contains(x, y)) {
            match button {
                Button::Middle => self.close(event_loop, i),
                _ => self.show(i),
            }
            return;
        }
        if self.hits.dial.is_some_and(|r| r.contains(x, y)) {
            self.toggle_panel();
            return;
        }
        if !layout.glass.contains(x, y) || self.panel.is_some() {
            return;
        }
        if let Some(link) = self.pointer.link.clone().filter(|_| button == Button::Left) {
            open_link(&link.uri);
            return;
        }
        self.pointer.held = Some(button);
        if self.report(Action::Press, button) {
            return;
        }
        match button {
            Button::Left => self.start_selection(),
            Button::Middle => self.paste(ClipboardType::Selection),
            _ => {}
        }
    }

    fn start_selection(&mut self) {
        let now = self.now();
        let Some(layout) = self.screen.as_ref().map(|s| s.layout) else { return };
        let (x, y) = self.pointer.at;
        let (col, row, right) = layout.cell_at(x, y);
        let again = now - self.pointer.last_click < DOUBLE_CLICK;
        self.pointer.clicks = if again { self.pointer.clicks % 3 + 1 } else { 1 };
        self.pointer.last_click = now;
        let kind = match self.pointer.clicks {
            2 => SelectionType::Semantic,
            3 => SelectionType::Lines,
            _ if self.mods.alt_key() => SelectionType::Block,
            _ => SelectionType::Simple,
        };
        if let Some(s) = self.session() {
            let mut term = s.term.lock();
            let point = viewport_to_point(term.grid().display_offset(), Point::new(row, Column(col)));
            // Left to itself, a double click on the gap between two words takes
            // both. Take only the gap, unless it is a bracket with a partner.
            let c = term.grid()[point].c;
            let gap = kind == SelectionType::Semantic
                && term.semantic_escape_chars().contains(c)
                && term.bracket_search(point).is_none();
            term.selection = Some(if gap {
                let mut one = Selection::new(SelectionType::Simple, point, Side::Left);
                one.update(point, Side::Right);
                one
            } else {
                Selection::new(kind, point, side(right))
            });
        }
        self.pointer.selecting = true;
        self.dirty = true;
    }

    fn wheel(&mut self, delta: MouseScrollDelta) {
        let Some(layout) = self.screen.as_ref().map(|s| s.layout) else { return };
        self.pointer.wheel += match delta {
            MouseScrollDelta::LineDelta(_, y) => y * 3.0,
            MouseScrollDelta::PixelDelta(p) => p.y as f32 / layout.cell.1,
        };
        let lines = self.pointer.wheel.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.pointer.wheel -= lines as f32;
        let (x, y) = self.pointer.at;
        if self.hits.dial.is_some_and(|r| r.contains(x, y)) {
            self.turn_dial(lines.signum() as i64);
            return;
        }
        if self.panel.is_some() {
            return;
        }
        let mode = self.mode();
        let button = if lines > 0 { Button::WheelUp } else { Button::WheelDown };
        if mouse::wanted(Action::Press, button, self.mods, mode) {
            // One report per notch, not per line.
            for _ in 0..lines.unsigned_abs().div_ceil(3) {
                self.report(Action::Press, button);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) && !self.mods.shift_key() {
            let key = if lines > 0 { NamedKey::ArrowUp } else { NamedKey::ArrowDown };
            if let Some(bytes) = input::encode(&Key::Named(key), None, ModifiersState::empty(), mode) {
                self.write(bytes.repeat(lines.unsigned_abs() as usize));
            }
        } else {
            self.scroll(Scroll::Delta(lines));
        }
    }

    /// With Ctrl held, find the link under the pointer.
    fn update_link(&mut self) {
        let mut found = None;
        if self.mods.control_key() && !self.mods.shift_key() && self.panel.is_none() {
            let (col, row) = self.pointer.cell;
            if let Some(s) = self.session() {
                found = link_at(&s.term.lock(), row, col);
            }
        }
        if found != self.pointer.link {
            self.pointer.link = found;
            self.dirty = true;
        }
    }

    // ---- time --------------------------------------------------------------

    /// Things that happen on their own.
    fn tick(&mut self, now: f64) {
        let still = self.still();
        self.dirty |= self.glitch.update(now, self.config.level(), still);

        let blinking = self.focused && !still && self.session().is_some_and(|s| s.term.lock().cursor_style().blinking);
        let lit = !blinking || ((now - self.blink_from) / BLINK) as u64 % 2 == 0;
        if lit != self.blink_shown {
            self.blink_shown = lit;
            self.dirty = true;
        }
        if now >= self.plant_due {
            self.plant_due = now + PLANT;
            if self.config.housing.plant {
                let line = Plant::read().line();
                self.dirty |= line != self.plant;
                self.plant = line;
            }
        }
        if self.pointer.selecting && self.pointer.pull != 0 && now >= self.pointer.pull_due {
            self.pointer.pull_due = now + 0.04;
            self.scroll(Scroll::Delta(self.pointer.pull));
            let (x, y) = self.pointer.at;
            if let Some((c, r, right)) = self.screen.as_ref().map(|s| s.layout.cell_at(x, y)) {
                self.extend_selection(c, r, right);
            }
        }
        // The lamp goes back to green when the alarm ends.
        if self.alarm_at.is_finite() && now >= self.alarm_at + ALARM {
            self.alarm_at = f64::NEG_INFINITY;
            self.dirty = true;
        }
    }

    /// When the next frame is wanted. An idle, still window sleeps.
    fn next_frame(&self, now: f64) -> f64 {
        if self.dirty {
            return now;
        }
        let mut due = self.plant_due;
        if self.pointer.pull != 0 {
            due = due.min(self.pointer.pull_due);
        }
        if self.still() {
            // The alarm is a message, not decoration, so it shows, but steadily.
            return if self.alarm_at.is_finite() { due.min(self.alarm_at + ALARM) } else { due };
        }
        let fps = self.config.signal.fps as f64;
        // In the background, only enough to look alive.
        let pace = if self.focused { 1.0 / fps } else { 4.0 / fps };
        let software = self.screen.as_ref().is_some_and(|s| s.software);
        let pace = if software { pace.max(SOFTWARE_PACE) } else { pace };
        let moving = self.config.tube.grain > 0.0
            || self.glitch.is_live()
            || self.alarm_at.is_finite()
            || now < self.settle_until;
        if moving {
            due = due.min(self.last_frame + pace);
        }
        if self.focused && self.session().is_some_and(|s| s.term.lock().cursor_style().blinking) {
            let phase = ((now - self.blink_from) / BLINK).floor() + 1.0;
            due = due.min(self.blink_from + phase * BLINK);
        }
        due.min(self.glitch.next_change())
    }

    fn draw(&mut self, event_loop: &ActiveEventLoop) {
        self.requested = false;
        let now = self.now();
        let still = self.still();
        let dt = (now - self.last_frame).clamp(0.0, 0.25) as f32;
        let alarm = (1.0 - (now - self.alarm_at) / ALARM).clamp(0.0, 1.0) as f32;
        let Some(screen) = &mut self.screen else { return };
        let Some(session) = self.sessions.get(self.active) else { return };

        let frame = match screen.surface.get_current_texture() {
            Ok(f) => f,
            Err(wgpu::SurfaceError::Timeout) => return,
            Err(wgpu::SurfaceError::OutOfMemory) => {
                self.failure = Some("out of graphics memory".into());
                event_loop.exit();
                return;
            }
            Err(_) => {
                // The window changed under us. Set it up again and retry.
                screen.surface.configure(&screen.device, &screen.surface_config);
                self.dirty = true;
                return;
            }
        };

        let rebuilt = std::mem::take(&mut self.dirty);
        if rebuilt {
            let view = View {
                layout: &screen.layout,
                supersample: screen.supersample,
                config: &self.config,
                palette: &self.palette,
                focused: self.focused,
                cursor_lit: self.blink_shown,
                still,
                alarm: self.alarm_at.is_finite(),
                ended: session.ended,
                tabs: self
                    .sessions
                    .iter()
                    .enumerate()
                    .map(|(i, s)| Tab { title: &s.title, active: i == self.active, rang: s.rang })
                    .collect(),
                plant: &self.plant,
                runes: &self.runes,
                faults: &self.glitch.labels,
                preedit: &self.preedit,
                panel: self.panel.as_ref(),
                link: self.pointer.link.as_ref().map(|l| (l.row, l.from, l.to)),
            };
            let term = session.term.lock();
            self.hits = scene::build(&view, &term, &mut screen.fonts, &mut screen.quads);
            let cursor = term.grid().cursor.point;
            drop(term);
            screen.renderer.upload(screen.fonts.take_uploads());
            // Where an input method should put its window.
            let l = &screen.layout;
            screen.window.set_ime_cursor_area(
                PhysicalPosition::new(
                    l.text.x + cursor.column.0 as f32 * l.cell.0,
                    l.text.y + cursor.line.0 as f32 * l.cell.1,
                ),
                PhysicalSize::new(l.cell.0, l.cell.1),
            );
            self.settle_until = now + 1.6 * self.config.tube.afterglow as f64;
        }

        let bg = self.palette.background;
        screen.renderer.draw(
            &Frame {
                layout: &screen.layout,
                tube: &self.config.tube,
                glitch: &self.glitch,
                now,
                dt,
                still,
                focused: self.focused,
                alarm,
                quads: rebuilt.then_some(&screen.quads),
                background: [bg.r, bg.g, bg.b].map(|v| v as f32 / 255.0),
            },
            &frame.texture.create_view(&Default::default()),
        );
        screen.window.pre_present_notify();
        frame.present();
        self.last_frame = now;
    }
}

/// For X11 panels and title bars. Wayland takes it from the desktop entry.
fn icon() -> Option<Icon> {
    let mut reader = png::Decoder::new(&include_bytes!("../packaging/icons/dysterm-64.png")[..]).read_info().ok()?;
    let mut pixels = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut pixels).ok()?;
    Icon::from_rgba(pixels, info.width, info.height).ok()
}

fn side(right: bool) -> Side {
    if right { Side::Right } else { Side::Left }
}

fn linux_kind(kind: ClipboardType) -> LinuxClipboardKind {
    match kind {
        ClipboardType::Clipboard => LinuxClipboardKind::Clipboard,
        ClipboardType::Selection => LinuxClipboardKind::Primary,
    }
}

// ---- links -----------------------------------------------------------------

fn link_at<L: alacritty_terminal::event::EventListener>(
    term: &alacritty_terminal::Term<L>,
    row: usize,
    col: usize,
) -> Option<Link> {
    let grid = term.grid();
    let line = viewport_to_point(grid.display_offset(), Point::new(row, Column(0))).line;
    let cells = &grid[line];
    let cols = term.columns();
    if col >= cols {
        return None;
    }
    // A link the program marked as one.
    if let Some(link) = cells[Column(col)].hyperlink() {
        let same = |c: &usize| cells[Column(*c)].hyperlink().as_ref() == Some(&link);
        let from = (0..=col).rev().take_while(same).last().unwrap_or(col);
        let to = (col..cols).take_while(same).last().unwrap_or(col) + 1;
        return may_open(link.uri()).then(|| Link { row, from, to, uri: link.uri().to_string() });
    }
    let text: Vec<char> = (0..cols).map(|c| cells[Column(c)].c).collect();
    let (from, to) = find_url(&text, col)?;
    Some(Link { row, from, to, uri: text[from..to].iter().collect() })
}

/// The web address covering column `col`, as a range of columns.
fn find_url(text: &[char], col: usize) -> Option<(usize, usize)> {
    let part = |c: char| c.is_alphanumeric() || "-._~:/?#[]@!$&'()*+,;=%".contains(c);
    if !text.get(col).copied().is_some_and(part) {
        return None;
    }
    let from = text[..col].iter().rposition(|c| !part(*c)).map_or(0, |i| i + 1);
    let to = text[col..].iter().position(|c| !part(*c)).map_or(text.len(), |i| col + i);
    let run: String = text[from..to].iter().collect();
    let start = run.find("https://").or_else(|| run.find("http://"))?;
    let from = from + run[..start].chars().count();
    let mut to = to;
    // Punctuation at the end belongs to the sentence, and so does a closing
    // bracket that was never opened.
    while to > from {
        let last = text[to - 1];
        let count = |c: char| text[from..to].iter().filter(|x| **x == c).count();
        let loose = match last {
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' => true,
            ')' => count(')') > count('('),
            ']' => count(']') > count('['),
            _ => false,
        };
        if !loose {
            break;
        }
        to -= 1;
    }
    let scheme = if text[from + 4] == 's' { 8 } else { 7 };
    (col >= from && col < to && to > from + scheme).then_some((from, to))
}

/// Text on screen can come from anywhere, so only plain web and mail addresses
/// are handed to the desktop, never files or other programs' schemes.
fn may_open(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    ["http://", "https://", "mailto:"].iter().any(|s| lower.starts_with(s)) && !uri.contains(char::is_control)
}

fn open_link(uri: &str) {
    if may_open(uri) {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(uri);
        detach(command);
    }
}

/// Start a program and forget about it, without leaving a zombie.
fn detach(mut command: std::process::Command) {
    use std::process::Stdio;
    match command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() {
        Ok(mut child) => drop(std::thread::spawn(move || child.wait())),
        Err(e) => log::warn!("could not start {:?}: {e}", command.get_program()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str, col: usize) -> Option<String> {
        let chars: Vec<char> = text.chars().collect();
        find_url(&chars, col).map(|(a, b)| chars[a..b].iter().collect())
    }

    #[test]
    fn the_icon_is_one_the_window_can_use() {
        assert!(icon().is_some());
    }

    #[test]
    fn finds_addresses_in_prose() {
        let t = "see https://example.com/a?b=1. Then (http://x.org/y_(z)) ok";
        assert_eq!(url(t, 10).unwrap(), "https://example.com/a?b=1");
        assert_eq!(url(t, 40).unwrap(), "http://x.org/y_(z)");
        assert_eq!(url(t, 1), None);
        assert_eq!(url(t, 500), None);
        // The full stop after it is not part of it.
        assert_eq!(url(t, 29), None);
    }

    #[test]
    fn a_bare_scheme_is_not_an_address() {
        assert_eq!(url("https://", 3), None);
        assert_eq!(url("http://...", 3), None);
        assert_eq!(url("žž https://a.hr/č", 5).unwrap(), "https://a.hr/č");
    }

    #[test]
    fn only_web_and_mail_links_open() {
        assert!(may_open("https://example.com") && may_open("MAILTO:a@b.c"));
        for bad in ["file:///etc/passwd", "javascript:x", "ssh://host", "--help", "https://a\nb", ""] {
            assert!(!may_open(bad), "{bad:?}");
        }
    }
}
