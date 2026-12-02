mod apple_gamepad;
mod audio;
mod catalog;
mod ui;

use std::{
    collections::HashMap,
    env,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use audio::Audio;
use catalog::{Artwork, Game, Store};
use retroport_controls::{Profile, RetroButton};
use retroport_emulation::{Core, core_name};
use retroport_library_ui::LibraryUi;
use retroport_rendering::{Renderer, UiFrame, metal_instance};
use url::Url;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{ElementState, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{KeyCode, PhysicalKey},
    window::{Window, WindowId},
};

fn main() -> Result<()> {
    let event_loop = EventLoop::<Event>::with_user_event().build()?;
    let mut app = App {
        window: None,
        error: None,
        proxy: event_loop.create_proxy(),
    };
    event_loop.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

enum Event {
    Catalogue(Result<Vec<Game>>),
    Artwork(String, Artwork),
    Rom(Box<Game>, Result<Vec<u8>>),
}

struct App {
    window: Option<Library>,
    error: Option<anyhow::Error>,
    proxy: EventLoopProxy<Event>,
}

struct Library {
    window: Arc<Window>,
    focused: bool,
    renderer: Renderer,
    context: egui::Context,
    input: egui_winit::State,
    ui: LibraryUi,
    store: Store,
    games: Vec<Game>,
    play: Option<Play>,
    loading: Option<String>,
    notice: Option<String>,
    proxy: EventLoopProxy<Event>,
}

struct Play {
    game: Game,
    controls: Profile,
    core: Core,
    _audio: Option<Audio>,
    keyboard_buttons: HashMap<KeyCode, RetroButton>,
    pressed_since_step: u16,
    next_frame: Instant,
}

impl Library {
    fn open(event_loop: &ActiveEventLoop, proxy: EventLoopProxy<Event>) -> Result<Self> {
        let store = Store::open()?;
        let mut games = catalog::bundled_catalogue()?;
        let mut notice = None;
        let remote = match env::var("RETROPORT_CATALOG_URL") {
            Ok(value) => match catalog::checked_url(&value) {
                Ok(url) => Some(url),
                Err(error) => {
                    notice = Some(format!("Catalogue address: {error:#}"));
                    None
                }
            },
            Err(_) => None,
        };
        if let Some(url) = &remote {
            match store.cached_catalogue(url) {
                Ok(cached) => catalog::merge_catalogue(&mut games, cached),
                Err(error) => {
                    notice = Some(format!("Could not load the saved catalogue: {error:#}"))
                }
            }
        }

        let window = Arc::new(
            event_loop.create_window(
                Window::default_attributes()
                    .with_title("RetroPort")
                    .with_theme(Some(winit::window::Theme::Dark))
                    .with_inner_size(LogicalSize::new(1080.0, 760.0))
                    .with_min_inner_size(LogicalSize::new(540.0, 420.0)),
            )?,
        );
        let instance = metal_instance();
        let surface = instance
            .create_surface(Arc::clone(&window))
            .context("Create the Metal surface")?;
        let size = window.inner_size();
        let renderer =
            pollster::block_on(Renderer::new(&instance, surface, [size.width, size.height]))?;
        let context = egui::Context::default();
        let input = egui_winit::State::new(
            context.clone(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            Some(winit::window::Theme::Dark),
            None,
        );
        let mut ui = LibraryUi::new(&context);
        for game in &games {
            if let Some(artwork) = catalog::bundled_artwork(game) {
                ui.set_artwork(&context, &game.id, artwork);
            }
        }
        let library = Self {
            focused: window.has_focus(),
            window,
            renderer,
            context,
            input,
            ui,
            store,
            games,
            play: None,
            loading: None,
            notice,
            proxy,
        };
        if let Some(url) = remote {
            library.refresh(url);
        }
        library.window.request_redraw();
        Ok(library)
    }

    fn refresh(&self, url: Url) {
        let store = self.store.clone();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = store.refresh_catalogue(&url);
            let _ = proxy.send_event(Event::Catalogue(result));
        });
    }

    fn load_artwork(&self, games: Vec<Game>) {
        let store = self.store.clone();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            for game in games {
                if let Ok(Some(artwork)) = store.artwork(&game)
                    && proxy.send_event(Event::Artwork(game.id, artwork)).is_err()
                {
                    break;
                }
            }
        });
    }

    fn launch(&mut self, game: Game) {
        if self.loading.is_some() || core_name(&game.platform).is_none() {
            return;
        }
        self.notice = None;
        self.loading = Some(game.id.clone());
        let store = self.store.clone();
        let proxy = self.proxy.clone();
        thread::spawn(move || {
            let result = store.rom(&game);
            let _ = proxy.send_event(Event::Rom(Box::new(game), result));
        });
        self.window.request_redraw();
    }

    fn save_progress(&self) -> Result<()> {
        if let Some(play) = &self.play {
            self.store
                .save_state(&play.game, &play.core.save_state()?)?;
        }
        Ok(())
    }

    fn back(&mut self) {
        self.notice = self
            .save_progress()
            .err()
            .map(|error| format!("Could not save progress: {error:#}"));
        self.play = None;
        self.window.request_redraw();
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Catalogue(Ok(games)) => {
                catalog::merge_catalogue(&mut self.games, games.clone());
                self.load_artwork(games);
            }
            Event::Catalogue(Err(error)) => {
                eprintln!("Catalogue refresh failed: {error:#}");
                self.notice =
                    Some("Online catalogue unavailable. Showing the local library.".to_owned());
                self.load_artwork(self.games.clone());
            }
            Event::Artwork(id, artwork) => self.ui.set_artwork(&self.context, &id, artwork),
            Event::Rom(game, result) => {
                self.loading = None;
                match result.and_then(|bytes| Play::open(*game, bytes, &self.store)) {
                    Ok(play) => self.play = Some(play),
                    Err(error) => self.notice = Some(format!("{error:#}")),
                }
            }
        }
        self.window.request_redraw();
    }

    fn draw(&mut self) -> Result<()> {
        let raw = self.input.take_egui_input(&self.window);
        let mut launch = None;
        let mut back = false;
        let output = self.context.run_ui(raw, |root| {
            if let Some(play) = &self.play {
                back = ui::toolbar(
                    root,
                    &play.game,
                    play.controls.keyboard_hint,
                    self.notice.as_deref(),
                );
            } else {
                launch = self.ui.show(
                    root,
                    &self.games,
                    |game| self.store.can_continue(game),
                    self.loading.as_deref(),
                    self.notice.as_deref(),
                );
            }
        });
        if output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .is_some_and(|viewport| viewport.repaint_delay.is_zero())
        {
            self.window.request_redraw();
        }
        self.input
            .handle_platform_output(&self.window, output.platform_output);
        let ui_frame = UiFrame {
            shapes: self
                .context
                .tessellate(output.shapes, output.pixels_per_point),
            textures: output.textures_delta,
            pixels_per_point: output.pixels_per_point,
            toolbar_height: ui::TOOLBAR_HEIGHT,
        };
        if let Some(play) = &self.play {
            play.core
                .with_frame(|frame| self.renderer.draw(Some(frame), ui_frame))?;
        } else {
            self.renderer.draw(None, ui_frame)?;
        }
        if back {
            self.back();
        } else if let Some(game) = launch {
            self.launch(game);
        }
        Ok(())
    }

    fn keys(&mut self, key: KeyCode, state: ElementState, repeat: bool) {
        if let Some(play) = &mut self.play {
            if key == KeyCode::Escape && state == ElementState::Pressed && !repeat {
                self.back();
                return;
            }
            if matches!(play.game.platform.as_str(), "Commodore 64" | "Amiga")
                && let Some(id) = computer_key(key)
            {
                play.core.key(id, state == ElementState::Pressed);
            }
            if let Some(button) =
                keyboard_code(key).and_then(|code| play.controls.keyboard_button(code))
            {
                if state == ElementState::Pressed {
                    play.keyboard_buttons.insert(key, button);
                    play.pressed_since_step |= button.mask();
                } else {
                    play.keyboard_buttons.remove(&key);
                }
            }
        }
    }
}

impl Play {
    fn open(game: Game, rom: Vec<u8>, store: &Store) -> Result<Self> {
        let audio = Audio::open()
            .map_err(|error| eprintln!("Playing without audio: {error:#}"))
            .ok();
        let emulator = core_name(&game.platform).context("This platform has no emulator")?;
        let path = (!game.game_boy())
            .then(|| store.prepare_content(&game, &rom))
            .transpose()?;
        let mut core = Core::load(
            emulator,
            rom,
            path.as_deref(),
            &store.emulator_directory(emulator)?,
            audio.as_ref().map_or(48_000, |audio| audio.sample_rate),
            audio.as_ref().map(|audio| Arc::clone(&audio.queue)),
        )
        .with_context(|| format!("Launch {}", game.title))?;
        core.step(0);
        if let Some(state) = store.load_state(&game)? {
            if let Err(error) = core.restore_state(&state) {
                eprintln!("Could not continue {}: {error:#}", game.title);
            }
            if let Some(audio) = &audio {
                while audio.queue.pop().is_some() {}
            }
        }
        for _ in 0..3 {
            core.step(0);
        }
        if let Some(audio) = &audio
            && let Err(error) = audio.start()
        {
            eprintln!("Playing without audio: {error:#}");
        }

        Ok(Self {
            controls: Profile::for_game(&game.platform, &game.id),
            game,
            core,
            _audio: audio,
            keyboard_buttons: HashMap::new(),
            pressed_since_step: 0,
            next_frame: Instant::now(),
        })
    }

    fn step(&mut self, focused: bool) -> bool {
        let now = Instant::now();
        if now < self.next_frame {
            return false;
        }
        let frame_period = Duration::from_secs_f64(1.0 / self.core.fps());
        let controller = if focused {
            self.controls.retro_mask(apple_gamepad::pressed())
        } else {
            0
        };
        let keyboard = self
            .keyboard_buttons
            .values()
            .fold(0, |mask, button| mask | button.mask());
        // Bound catch-up after long delays so the app remains responsive.
        for _ in 0..3 {
            self.core
                .step(keyboard | self.pressed_since_step | controller);
            self.pressed_since_step = 0;
            self.next_frame += frame_period;
            if self.next_frame > now {
                break;
            }
        }
        if self.next_frame <= now {
            self.next_frame = now + frame_period;
        }
        true
    }
}

impl ApplicationHandler<Event> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_none() {
            match Library::open(event_loop, self.proxy.clone()) {
                Ok(window) => self.window = Some(window),
                Err(error) => {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
        }
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: Event) {
        if let Some(library) = &mut self.window {
            library.event(event);
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(library) = self.window.as_mut().filter(|app| app.window.id() == id) else {
            return;
        };
        if library
            .input
            .on_window_event(&library.window, &event)
            .repaint
        {
            library.window.request_redraw();
        }
        match event {
            WindowEvent::CloseRequested => {
                if let Err(error) = library.save_progress() {
                    library.notice = Some(format!("Could not save progress: {error:#}"));
                    library.window.request_redraw();
                } else {
                    library.play = None;
                    event_loop.exit();
                }
            }
            WindowEvent::Resized(size) => {
                library.renderer.resize([size.width, size.height]);
                library.window.request_redraw();
            }
            WindowEvent::Focused(focused) => {
                library.focused = focused;
                if !focused && let Some(play) = &mut library.play {
                    play.keyboard_buttons.clear();
                    play.pressed_since_step = 0;
                    play.core.clear_keys();
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if let PhysicalKey::Code(key) = event.physical_key {
                    library.keys(key, event.state, event.repeat);
                }
            }
            WindowEvent::RedrawRequested => {
                if let Err(error) = library.draw() {
                    self.error = Some(error);
                    event_loop.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let Some(library) = &mut self.window else {
            return;
        };
        if let Some(play) = &mut library.play {
            if play.step(library.focused) {
                library.window.request_redraw();
            }
            event_loop.set_control_flow(ControlFlow::WaitUntil(play.next_frame));
        } else {
            event_loop.set_control_flow(ControlFlow::Wait);
        }
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(library) = &self.window
            && let Err(error) = library.save_progress()
        {
            eprintln!("Could not save progress: {error:#}");
        }
    }
}

fn keyboard_code(key: KeyCode) -> Option<&'static str> {
    Some(match key {
        KeyCode::ArrowUp => "ArrowUp",
        KeyCode::ArrowDown => "ArrowDown",
        KeyCode::ArrowLeft => "ArrowLeft",
        KeyCode::ArrowRight => "ArrowRight",
        KeyCode::KeyX => "KeyX",
        KeyCode::KeyZ => "KeyZ",
        KeyCode::KeyA => "KeyA",
        KeyCode::KeyS => "KeyS",
        KeyCode::KeyQ => "KeyQ",
        KeyCode::KeyW => "KeyW",
        KeyCode::Enter => "Enter",
        KeyCode::ShiftLeft => "ShiftLeft",
        KeyCode::ShiftRight => "ShiftRight",
        _ => return None,
    })
}

fn computer_key(key: KeyCode) -> Option<usize> {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KeyA,
        KeyCode::KeyB,
        KeyCode::KeyC,
        KeyCode::KeyD,
        KeyCode::KeyE,
        KeyCode::KeyF,
        KeyCode::KeyG,
        KeyCode::KeyH,
        KeyCode::KeyI,
        KeyCode::KeyJ,
        KeyCode::KeyK,
        KeyCode::KeyL,
        KeyCode::KeyM,
        KeyCode::KeyN,
        KeyCode::KeyO,
        KeyCode::KeyP,
        KeyCode::KeyQ,
        KeyCode::KeyR,
        KeyCode::KeyS,
        KeyCode::KeyT,
        KeyCode::KeyU,
        KeyCode::KeyV,
        KeyCode::KeyW,
        KeyCode::KeyX,
        KeyCode::KeyY,
        KeyCode::KeyZ,
    ];
    const DIGITS: [KeyCode; 10] = [
        KeyCode::Digit0,
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
        KeyCode::Digit6,
        KeyCode::Digit7,
        KeyCode::Digit8,
        KeyCode::Digit9,
    ];
    const FUNCTIONS: [KeyCode; 12] = [
        KeyCode::F1,
        KeyCode::F2,
        KeyCode::F3,
        KeyCode::F4,
        KeyCode::F5,
        KeyCode::F6,
        KeyCode::F7,
        KeyCode::F8,
        KeyCode::F9,
        KeyCode::F10,
        KeyCode::F11,
        KeyCode::F12,
    ];
    Some(match key {
        KeyCode::Backspace => 8,
        KeyCode::Tab => 9,
        KeyCode::Enter => 13,
        KeyCode::Space => 32,
        KeyCode::Period => 46,
        KeyCode::Comma => 44,
        KeyCode::Minus => 45,
        KeyCode::Slash => 47,
        KeyCode::ShiftRight => 303,
        KeyCode::ShiftLeft => 304,
        KeyCode::ArrowUp | KeyCode::ArrowDown | KeyCode::ArrowLeft | KeyCode::ArrowRight => {
            return None;
        }
        _ => match LETTERS.iter().position(|&code| code == key) {
            Some(index) => 97 + index,
            None => match DIGITS.iter().position(|&code| code == key) {
                Some(index) => 48 + index,
                None => 282 + FUNCTIONS.iter().position(|&code| code == key)?,
            },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use catalog::BUNDLED_ROM;
    use retroport_emulation::AudioQueue;

    static CORE_TEST: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn every_bundled_game_boy_rom_runs_on_sameboy() -> Result<()> {
        let _exclusive = CORE_TEST.lock().unwrap();
        let store = Store::open()?;
        let workspace = tempfile::tempdir()?;
        for game in catalog::bundled_catalogue()?
            .into_iter()
            .filter(Game::game_boy)
        {
            let rom = store.rom(&game)?;
            let mut core = Core::load("sameboy", rom, None, workspace.path(), 48_000, None)
                .with_context(|| format!("Load {}", game.title))?;
            for _ in 0..120 {
                core.step(0);
            }
            core.with_frame(|frame| {
                assert_eq!((frame.width, frame.height), (160, 144), "{}", game.title);
                assert!(!frame.pixels.is_empty(), "{}", game.title);
            });
            assert!(!core.save_state()?.is_empty(), "{}", game.title);
        }
        Ok(())
    }

    #[test]
    fn desktop_cores_can_run_and_resume_the_catalogue() -> Result<()> {
        let _exclusive = CORE_TEST.lock().unwrap();
        let workspace = tempfile::tempdir()?;
        let store = Store::at(workspace.path());
        for game in catalog::bundled_catalogue()?
            .into_iter()
            .filter(|game| !game.game_boy())
        {
            let name = core_name(&game.platform).context("Missing catalogue emulator")?;
            eprintln!("Testing {} ({name})", game.title);
            let rom = store.rom(&game)?;
            let file = store.prepare_content(&game, &rom)?;
            let mut core = Core::load(
                name,
                rom.clone(),
                Some(&file),
                workspace.path(),
                48_000,
                None,
            )
            .with_context(|| format!("Launch {}", game.title))?;
            let frames = if game.platform == "Amiga" { 1_200 } else { 600 };
            for _ in 0..frames {
                core.step(0);
            }
            core.with_frame(|frame| {
                assert!(frame.width >= 160, "{} produced no video", game.title);
                assert!(
                    frame
                        .pixels
                        .chunks_exact(4)
                        .any(|pixel| pixel[..3] != frame.pixels[..3]),
                    "{} did not reach a visible screen",
                    game.title
                );
                if game.id == "solid-gold" {
                    let colors: std::collections::HashSet<_> = frame
                        .pixels
                        .chunks_exact(4)
                        .map(|pixel| &pixel[..3])
                        .collect();
                    assert!(
                        colors.len() >= 24,
                        "Solid Gold did not reach its animated title screen"
                    );
                }
            });
            if game.id == "8-bit-island" {
                let before = core.with_frame(|frame| frame.pixels.clone());
                for key in b"look\r" {
                    core.key(usize::from(*key), true);
                    for _ in 0..3 {
                        core.step(0);
                    }
                    core.key(usize::from(*key), false);
                    core.step(0);
                }
                for _ in 0..60 {
                    core.step(0);
                }
                let changed = core.with_frame(|frame| {
                    frame
                        .pixels
                        .chunks_exact(4)
                        .zip(before.chunks_exact(4))
                        .filter(|(new, old)| new != old)
                        .count()
                });
                assert!(changed > 500, "The C64 game did not respond to LOOK");
            }
            let state = core
                .save_state()
                .with_context(|| format!("Save {}", game.title))?;
            drop(core);
            let mut core = Core::load(name, rom, Some(&file), workspace.path(), 48_000, None)?;
            core.step(0);
            core.restore_state(&state)
                .with_context(|| format!("Resume {}", game.title))?;
            core.step(0);
        }
        Ok(())
    }

    #[test]
    fn game_audio_video_and_save_state_round_trip() -> Result<()> {
        let _exclusive = CORE_TEST.lock().unwrap();
        let workspace = tempfile::tempdir()?;
        let queue = Arc::new(AudioQueue::new(4_096));
        let mut core = Core::load(
            "sameboy",
            BUNDLED_ROM.to_vec(),
            None,
            workspace.path(),
            48_000,
            Some(queue.clone()),
        )?;
        let mut heard_music = false;
        for _ in 0..240 {
            core.step(0);
            while let Some(frame) = queue.pop() {
                heard_music |= frame != [0, 0];
            }
        }
        core.with_frame(|frame| {
            assert_eq!((frame.width, frame.height), (160, 144));
            assert!(
                frame
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|pixel| pixel[..3] != frame.pixels[..3])
            );
        });
        assert!(heard_music);
        for _ in 0..8 {
            core.step(RetroButton::Start.mask());
        }
        for _ in 0..120 {
            core.step(0);
        }
        let state = core.save_state()?;
        core.step(0);
        let resumed_frame = core.with_frame(|frame| frame.pixels.clone());
        drop(core);
        let mut fresh = Core::load(
            "sameboy",
            BUNDLED_ROM.to_vec(),
            None,
            workspace.path(),
            48_000,
            None,
        )?;
        fresh.step(0);
        fresh.restore_state(&state)?;
        fresh.step(0);
        fresh.with_frame(|frame| assert_eq!(frame.pixels, resumed_frame));
        Ok(())
    }
}
