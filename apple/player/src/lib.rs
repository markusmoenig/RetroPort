use std::{
    collections::VecDeque,
    ffi::{CStr, CString, c_char, c_void},
    fs,
    path::{Path, PathBuf},
    ptr,
    sync::Arc,
};

use anyhow::{Context, Result, ensure};
use egui::{
    Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TouchDeviceId, TouchId, TouchPhase,
    Vec2,
};
use retroport_controls::{Control, Profile};
use retroport_emulation::{AudioQueue, Core, MAX_STATE_BYTES, SAMEBOY_VERSION, core_name};
use retroport_library_ui::{Game, LibraryUi, Manifest, decode_artwork};
use retroport_rendering::{Renderer, UiFrame, metal_instance};

const CATALOGUE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/catalogue/v1/catalog.json"));
const FILES: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/catalogue_files.rs"));
const SAMPLE_RATE: u32 = 48_000;
const TOOLBAR_HEIGHT: f32 = 56.0;

struct Player {
    renderer: Renderer,
    context: egui::Context,
    ui: LibraryUi,
    games: Vec<Game>,
    data: PathBuf,
    size: [u32; 2],
    scale: f32,
    audio: Arc<AudioQueue>,
    playing: Option<Playing>,
    events: Vec<Event>,
    previous_buttons: u16,
    back_requested: bool,
    notice: Option<String>,
}

struct Playing {
    core: Core,
    controls: Profile,
    game: Game,
    input_layout: CString,
    commands: VecDeque<u8>,
    active_key: Option<u8>,
    key_frames: u8,
    last_time: Option<f64>,
    elapsed: f64,
    pending: u16,
}

impl Player {
    fn open(layer: *mut c_void, size: [u32; 2], scale: f32, data: PathBuf) -> Result<Self> {
        let instance = metal_instance();
        // SAFETY: Swift provides a CAMetalLayer and keeps it alive until the player is destroyed.
        let surface = unsafe {
            instance.create_surface_unsafe(wgpu::SurfaceTargetUnsafe::CoreAnimationLayer(layer))
        }
        .context("Open the CAMetalLayer")?;
        let renderer = pollster::block_on(Renderer::new(&instance, surface, size))?;
        let mut catalogue: Manifest = serde_json::from_slice(CATALOGUE)?;
        catalogue
            .games
            .retain(|game| game.rom.local.as_deref().and_then(bundled).is_some());
        let context = egui::Context::default();
        let mut ui = LibraryUi::new(&context).for_controller();
        for game in &catalogue.games {
            if let Some(path) = game.artwork.as_deref()
                && let Some(bytes) = bundled(path)
            {
                ui.set_artwork(&context, &game.id, decode_artwork(bytes)?);
            }
        }
        Ok(Self {
            renderer,
            context,
            ui,
            games: catalogue.games,
            data,
            size,
            scale,
            audio: Arc::new(AudioQueue::new((SAMPLE_RATE / 8) as usize)),
            playing: None,
            events: Vec::new(),
            previous_buttons: 0,
            back_requested: false,
            notice: None,
        })
    }

    fn state_path(data: &Path, game: &Game) -> PathBuf {
        let core = core_name(&game.platform).expect("catalogue platform has an emulator");
        let version = if game.game_boy() {
            SAMEBOY_VERSION
        } else {
            "1"
        };
        data.join(format!(
            "{}-{}-{core}-{version}.state",
            game.id, game.rom.sha256
        ))
    }

    fn launch(&mut self, game: Game) -> Result<()> {
        let playing = Playing::open(game, &self.data, Some(Arc::clone(&self.audio)))?;
        self.notice = None;
        self.playing = Some(playing);
        Ok(())
    }

    fn save(&self) -> Result<()> {
        if let Some(play) = &self.playing {
            fs::create_dir_all(&self.data)?;
            let path = Self::state_path(&self.data, &play.game);
            let temporary = path.with_extension("pending");
            fs::write(&temporary, play.core.save_state()?)?;
            fs::rename(temporary, path)?;
        }
        Ok(())
    }

    fn close_game(&mut self) {
        if let Err(error) = self.save() {
            self.notice = Some(format!("Could not save progress: {error:#}"));
        }
        self.playing = None;
        while self.audio.pop().is_some() {}
    }

    fn pointer(&mut self, phase: u8, position: Pos2) {
        self.events.push(Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(0),
            phase: match phase {
                0 => TouchPhase::Start,
                1 => TouchPhase::Move,
                2 => TouchPhase::End,
                _ => TouchPhase::Cancel,
            },
            pos: position,
            force: None,
        });
        self.events.push(Event::PointerMoved(position));
        if phase != 1 {
            self.events.push(Event::PointerButton {
                pos: position,
                button: PointerButton::Primary,
                pressed: phase == 0,
                modifiers: Modifiers::NONE,
            });
        }
        if phase >= 2 {
            self.events.push(Event::PointerGone);
        }
    }

    fn menu_buttons(&mut self, pressed: u16, taps: u16) {
        let newly_pressed = (pressed & !self.previous_buttons) | taps;
        for (control, key) in [
            (Control::Up, Key::ArrowUp),
            (Control::Down, Key::ArrowDown),
            (Control::Left, Key::ArrowLeft),
            (Control::Right, Key::ArrowRight),
            (Control::South, Key::Enter),
            (Control::East, Key::Escape),
        ] {
            if newly_pressed & control.mask() != 0 {
                for pressed in [true, false] {
                    self.events.push(Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Modifiers::NONE,
                    });
                }
            }
        }
    }

    fn tick(&mut self, pressed: u16, taps: u16, timestamp: f64) -> Result<i32> {
        if self.playing.is_none() {
            self.menu_buttons(pressed, taps);
        }
        self.previous_buttons = pressed;
        if std::mem::take(&mut self.back_requested) {
            self.close_game();
        }
        let screen_size = Vec2::new(
            self.size[0] as f32 / self.scale,
            self.size[1] as f32 / self.scale,
        );
        let mut raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen_size)),
            time: Some(timestamp),
            events: std::mem::take(&mut self.events),
            ..Default::default()
        };
        raw.viewports
            .get_mut(&egui::ViewportId::ROOT)
            .unwrap()
            .native_pixels_per_point = Some(self.scale);
        let mut next_game = None;
        let mut back = false;
        let output = self.context.run_ui(raw, |root| {
            if let Some(play) = &self.playing {
                egui::Panel::top("game-toolbar")
                    .exact_size(TOOLBAR_HEIGHT)
                    .show(root, |ui| {
                        ui.horizontal_centered(|ui| {
                            back = ui
                                .add_sized([124.0, 40.0], egui::Button::new("Back to library"))
                                .clicked();
                            ui.strong(&play.game.title);
                        });
                    });
            } else {
                next_game = self.ui.show(
                    root,
                    &self.games,
                    |game| Self::state_path(&self.data, game).is_file(),
                    None,
                    self.notice.as_deref(),
                );
            }
        });
        let ui = UiFrame {
            shapes: self
                .context
                .tessellate(output.shapes, output.pixels_per_point),
            textures: output.textures_delta,
            pixels_per_point: output.pixels_per_point,
            toolbar_height: TOOLBAR_HEIGHT,
        };
        let mode = if let Some(play) = &mut self.playing {
            play.advance(pressed, taps, timestamp);
            play.core
                .with_frame(|frame| self.renderer.draw(Some(frame), ui))?;
            2
        } else {
            self.renderer.draw(None, ui)?;
            1
        };
        if back {
            self.close_game();
        } else if let Some(game) = next_game {
            let title = game.title.clone();
            match self.launch(game) {
                Ok(()) => eprintln!("RetroPort: started {title}"),
                Err(error) => self.notice = Some(format!("Could not launch {title}: {error:#}")),
            }
        }
        Ok(mode)
    }
}

impl Playing {
    fn open(game: Game, data: &Path, audio: Option<Arc<AudioQueue>>) -> Result<Self> {
        let file = game.rom.local.as_deref().context("Find the bundled game")?;
        let rom = bundled(file).context("Read the bundled game")?;
        game.rom.verify(rom)?;
        let name = core_name(&game.platform).context("Find the platform emulator")?;
        let content = if game.game_boy() {
            None
        } else {
            // Disk and program paths must stay stable across saves.
            let filename = Path::new(file)
                .file_name()
                .context("Game file has no name")?;
            let directory = data.join("content").join(&game.rom.sha256);
            fs::create_dir_all(&directory)?;
            let content = directory.join(filename);
            if fs::read(&content).as_deref().ok() != Some(rom) {
                let temporary = content.with_extension("pending");
                fs::write(&temporary, rom)?;
                fs::rename(temporary, &content)?;
            }
            Some(content)
        };
        let emulator = data.join("emulators").join(name);
        fs::create_dir_all(&emulator)?;
        let mut core = Core::load(
            name,
            rom.to_vec(),
            content.as_deref(),
            &emulator,
            SAMPLE_RATE,
            audio.clone(),
        )?;
        core.step(0);
        let state = Player::state_path(data, &game);
        if let Ok(metadata) = fs::metadata(&state)
            && metadata.len() <= MAX_STATE_BYTES as u64
            && let Ok(state) = fs::read(state)
        {
            if let Err(error) = core.restore_state(&state) {
                eprintln!("RetroPort: could not continue {}: {error:#}", game.title);
            }
            if let Some(audio) = audio {
                while audio.pop().is_some() {}
            }
        }
        let controls = Profile::for_game(&game.platform, &game.id);
        let bindings: Vec<_> = controls
            .bindings
            .iter()
            .map(|binding| {
                serde_json::json!({
                    "control": binding.control as u8,
                    "key": binding.key,
                    "aliases": binding.aliases(),
                    "label": binding.touch_label,
                })
            })
            .collect();
        let input_layout = CString::new(
            serde_json::json!({
                "textInput": controls.text_input,
                "bindings": bindings,
            })
            .to_string(),
        )?;
        Ok(Self {
            core,
            controls,
            game,
            input_layout,
            commands: VecDeque::new(),
            active_key: None,
            key_frames: 0,
            last_time: None,
            elapsed: 0.0,
            pending: 0,
        })
    }

    fn queue_command(&mut self, command: &[u8]) -> Result<()> {
        ensure!(
            self.controls.text_input,
            "This game doesn't accept commands"
        );
        ensure!(
            self.commands.is_empty(),
            "The previous command is still being typed"
        );
        ensure!(
            command.len() <= 80
                && command
                    .iter()
                    .all(|key| { key.is_ascii_alphanumeric() || b" .,/-".contains(key) }),
            "Use up to 80 letters, digits or spaces in a command"
        );
        self.commands
            .extend(command.iter().map(u8::to_ascii_lowercase));
        self.commands.push_back(13);
        Ok(())
    }

    fn step_command(&mut self) {
        if self.key_frames > 0 {
            self.key_frames -= 1;
        } else if let Some(key) = self.active_key.take() {
            self.core.key(key.into(), false);
        } else if let Some(key) = self.commands.pop_front() {
            self.core.key(key.into(), true);
            self.active_key = Some(key);
            self.key_frames = 2;
        }
    }

    fn advance(&mut self, pressed: u16, taps: u16, timestamp: f64) {
        let period = 1.0 / self.core.fps();
        let elapsed = self
            .last_time
            .replace(timestamp)
            .map_or(period, |last| (timestamp - last).clamp(0.0, period * 4.0));
        self.elapsed += elapsed;
        self.pending |= taps;
        while self.elapsed >= period {
            self.step_command();
            self.core
                .step(self.controls.retro_mask(pressed | self.pending));
            self.pending = 0;
            self.elapsed -= period;
        }
    }
}

fn bundled(path: &str) -> Option<&'static [u8]> {
    FILES
        .iter()
        .find(|(name, _)| *name == path)
        .map(|(_, bytes)| *bytes)
}

// The C ABI is private to the Apple shell. UIKit owns the player on the main
// thread. Only the separately retained audio queue crosses to the audio thread.

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_create(
    layer: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
    directory: *const c_char,
) -> *mut c_void {
    if layer.is_null() || directory.is_null() || width == 0 || height == 0 || !(scale > 0.0) {
        return ptr::null_mut();
    }
    let path = PathBuf::from(
        unsafe { CStr::from_ptr(directory) }
            .to_string_lossy()
            .into_owned(),
    );
    match Player::open(layer, [width, height], scale, path) {
        Ok(player) => Box::into_raw(Box::new(player)).cast(),
        Err(error) => {
            eprintln!("RetroPort: {error:#}");
            ptr::null_mut()
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_resize(
    player: *mut c_void,
    width: u32,
    height: u32,
    scale: f32,
) {
    let player = unsafe { &mut *player.cast::<Player>() };
    player.size = [width, height];
    player.scale = scale;
    player.renderer.resize(player.size);
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_pointer(player: *mut c_void, phase: u8, x: f32, y: f32) {
    let player = unsafe { &mut *player.cast::<Player>() };
    player.pointer(phase, Pos2::new(x, y));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_back(player: *mut c_void) {
    let player = unsafe { &mut *player.cast::<Player>() };
    player.back_requested = true;
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_save(player: *const c_void) {
    let player = unsafe { &*player.cast::<Player>() };
    if let Err(error) = player.save() {
        eprintln!("RetroPort: could not save progress: {error:#}");
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_input_layout(player: *const c_void) -> *const c_char {
    let player = unsafe { &*player.cast::<Player>() };
    player
        .playing
        .as_ref()
        .map_or(ptr::null(), |play| play.input_layout.as_ptr())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_command(
    player: *mut c_void,
    command: *const c_char,
) -> bool {
    let player = unsafe { &mut *player.cast::<Player>() };
    let command = unsafe { CStr::from_ptr(command) }.to_bytes();
    player
        .playing
        .as_mut()
        .is_some_and(|play| play.queue_command(command).is_ok())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_tick(
    player: *mut c_void,
    pressed: u16,
    taps: u16,
    timestamp: f64,
) -> i32 {
    let player = unsafe { &mut *player.cast::<Player>() };
    match player.tick(pressed, taps, timestamp) {
        Ok(mode) => mode,
        Err(error) => {
            eprintln!("RetroPort: {error:#}");
            -1
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_destroy(player: *mut c_void) {
    drop(unsafe { Box::from_raw(player.cast::<Player>()) });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_player_audio(player: *const c_void) -> *const c_void {
    let player = unsafe { &*player.cast::<Player>() };
    Arc::into_raw(Arc::clone(&player.audio)).cast()
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_audio_fill(
    audio: *const c_void,
    left: *mut f32,
    right: *mut f32,
    count: usize,
) {
    let audio = unsafe { &*audio.cast::<AudioQueue>() };
    for index in 0..count {
        let [l, r] = audio.pop().unwrap_or([0, 0]);
        unsafe {
            left.add(index).write(f32::from(l) / 32_768.0);
            right.add(index).write(f32::from(r) / 32_768.0);
        }
    }
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn retroport_audio_release(audio: *const c_void) {
    drop(unsafe { Arc::from_raw(audio.cast::<AudioQueue>()) });
}
