use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_double, c_float, c_int, c_uint, c_void},
    path::{Path, PathBuf},
    ptr, slice,
    sync::{Arc, Mutex, MutexGuard},
};

use anyhow::{Context, Result, anyhow, ensure};
use crossbeam_queue::ArrayQueue;
use libloading::Library;

// Libretro environment commands and input devices used by the desktop frontend.
const API_VERSION: c_uint = 1;
const DEVICE_JOYPAD: c_uint = 1;
const JOYPAD_MASK: c_uint = 256;
const DEVICE_KEYBOARD: c_uint = 3;
const GET_CAN_DUPE: c_uint = 3;
const GET_SYSTEM_DIRECTORY: c_uint = 9;
const SET_PIXEL_FORMAT: c_uint = 10;
const GET_VARIABLE: c_uint = 15;
const SET_VARIABLES: c_uint = 16;
const GET_LOG_INTERFACE: c_uint = 27;
const GET_SAVE_DIRECTORY: c_uint = 31;
const SET_SYSTEM_AV_INFO: c_uint = 32;
const SET_GEOMETRY: c_uint = 37;
const GET_CORE_OPTIONS_VERSION: c_uint = 52;
const GET_VARIABLE_UPDATE: c_uint = 17;
const SET_KEYBOARD_CALLBACK: c_uint = 12;
const EXPERIMENTAL: c_uint = 0x10000;
const GET_INPUT_BITMASKS: c_uint = 51 | EXPERIMENTAL;
const GET_TARGET_SAMPLE_RATE: c_uint = 81 | EXPERIMENTAL;
const RGB1555: c_int = 0;
const XRGB8888: c_int = 1;
const RGB565: c_int = 2;

#[repr(C)]
struct GameInfo {
    path: *const c_char,
    data: *const c_void,
    size: usize,
    meta: *const c_char,
}

#[repr(C)]
#[derive(Default)]
struct Geometry {
    base_width: c_uint,
    base_height: c_uint,
    max_width: c_uint,
    max_height: c_uint,
    aspect_ratio: c_float,
}

#[repr(C)]
#[derive(Default)]
struct Timing {
    fps: c_double,
    sample_rate: c_double,
}

#[repr(C)]
#[derive(Default)]
struct AvInfo {
    geometry: Geometry,
    timing: Timing,
}

#[repr(C)]
struct SystemInfo {
    name: *const c_char,
    version: *const c_char,
    extensions: *const c_char,
    need_fullpath: bool,
    block_extract: bool,
}

#[repr(C)]
struct Variable {
    key: *const c_char,
    value: *const c_char,
}

type KeyboardEvent = unsafe extern "C" fn(bool, c_uint, u32, u16);

#[repr(C)]
struct KeyboardCallback {
    callback: Option<KeyboardEvent>,
}

unsafe extern "C" {
    fn retroport_core_log(level: c_int, format: *const c_char, ...);
}

macro_rules! core_api {
    ($(fn $name:ident($($arg:ident: $ty:ty),*) $(-> $ret:ty)?;)*) => {
        unsafe extern "C" {
            $(fn $name($($arg: $ty),*) $(-> $ret)?;)*
        }

        struct Api {
            $($name: unsafe extern "C" fn($($ty),*) $(-> $ret)?,)*
        }

        impl Api {
            const SAMEBOY: Self = Self { $($name,)* };

            unsafe fn from_library(library: &Library) -> Result<Self> {
                // SAFETY: Each named symbol is part of the public Libretro ABI.
                Ok(Self {
                    $($name: unsafe { *library.get(concat!(stringify!($name), "\0").as_bytes())? },)*
                })
            }
        }
    }
}

core_api! {
    fn retro_api_version() -> c_uint;
    fn retro_set_environment(cb: extern "C" fn(c_uint, *mut c_void) -> bool);
    fn retro_set_video_refresh(cb: extern "C" fn(*const c_void, c_uint, c_uint, usize));
    fn retro_set_audio_sample(cb: extern "C" fn(i16, i16));
    fn retro_set_audio_sample_batch(cb: extern "C" fn(*const i16, usize) -> usize);
    fn retro_set_input_poll(cb: extern "C" fn());
    fn retro_set_input_state(cb: extern "C" fn(c_uint, c_uint, c_uint, c_uint) -> i16);
    fn retro_get_system_info(info: *mut SystemInfo);
    fn retro_set_controller_port_device(port: c_uint, device: c_uint);
    fn retro_init();
    fn retro_deinit();
    fn retro_load_game(game: *const GameInfo) -> bool;
    fn retro_unload_game();
    fn retro_get_system_av_info(info: *mut AvInfo);
    fn retro_run();
    fn retro_serialize_size() -> usize;
    fn retro_serialize(data: *mut c_void, size: usize) -> bool;
    fn retro_unserialize(data: *const c_void, size: usize) -> bool;
}

#[derive(Default)]
pub struct Frame {
    // Game frames are converted to BGRA8 for the renderer.
    pub pixels: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub aspect: f32,
}

pub type AudioQueue = ArrayQueue<[i16; 2]>;
pub const MAX_STATE_BYTES: usize = 32 * 1024 * 1024;

struct Callbacks {
    frame: Frame,
    buttons: u16,
    audio: Option<Arc<AudioQueue>>,
    sample_rate: u32,
    core_rate: f64,
    fps: f64,
    audio_phase: f64,
    pixel_format: c_int,
    directory: CString,
    options: HashMap<Vec<u8>, CString>,
    keys: [bool; 323],
    keyboard: Option<KeyboardEvent>,
}

thread_local! {
    static CALLBACKS: RefCell<Option<Callbacks>> = const { RefCell::new(None) };
}

// The C core owns process-global state. The guard also keeps Core on its owning thread.
static CORE_LOCK: Mutex<()> = Mutex::new(());

pub const SAMEBOY_VERSION: &str = env!("SAMEBOY_VERSION");

pub fn core_name(platform: &str) -> Option<&'static str> {
    match platform {
        "Game Boy" | "Game Boy Color" => Some("sameboy"),
        "Game Boy Advance" => Some("mgba"),
        "NES" => Some("fceumm"),
        "SNES" => Some("snes9x"),
        "Commodore 64" => Some("vice_x64sc"),
        "Amiga" => Some("puae"),
        "Atari 2600" => Some("stella"),
        "Master System" | "Mega Drive / Genesis" | "Game Gear" => Some("genesis_plus_gx"),
        _ => None,
    }
}

#[cfg(not(any(target_os = "ios", target_os = "tvos")))]
fn core_directory() -> PathBuf {
    if let Some(dir) = std::env::var_os("RETROPORT_CORE_DIR") {
        return dir.into();
    }
    if let Ok(executable) = std::env::current_exe()
        && let Some(contents) = executable.parent().and_then(Path::parent)
        && contents.ends_with("Contents")
    {
        return contents.join("Frameworks");
    }
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../cores")
        .join(format!("macos-{}", std::env::consts::ARCH))
}

pub struct Core {
    _library: Option<Library>,
    _rom: Vec<u8>,
    _path: Option<CString>,
    api: Api,
    loaded: bool,
    _lock: MutexGuard<'static, ()>,
}

impl Core {
    pub fn load(
        name: &str,
        rom: Vec<u8>,
        path: Option<&Path>,
        directory: &Path,
        sample_rate: u32,
        audio: Option<Arc<AudioQueue>>,
    ) -> Result<Self> {
        let lock = CORE_LOCK
            .try_lock()
            .map_err(|_| anyhow!("An emulator is already in use"))?;
        let (api, library) = if name == "sameboy" {
            (Api::SAMEBOY, None)
        } else {
            let file = core_library(name)?;
            // SAFETY: Libraries are bundled from Libretro and resolved by the platform mapping.
            let library = unsafe { Library::new(&file) }
                .with_context(|| format!("Load the {name} emulator ({})", file.display()))?;
            let api = unsafe { Api::from_library(&library) }?;
            (api, Some(library))
        };
        ensure!(
            unsafe { (api.retro_api_version)() } == API_VERSION,
            "Incompatible Libretro API"
        );
        let directory = CString::new(directory.as_os_str().as_encoded_bytes())?;
        let path = path
            .map(|path| CString::new(path.as_os_str().as_encoded_bytes()))
            .transpose()?;
        let mut options = HashMap::new();
        if name == "puae" {
            options.insert(b"puae_kickstart".to_vec(), c"aros".to_owned());
            // The A1200 gets Solid Gold past its intro with the built-in AROS firmware.
            options.insert(b"puae_model".to_vec(), c"A1200".to_owned());
            options.insert(b"puae_floppy_speed".to_vec(), c"800".to_owned());
        }
        if name == "vice_x64sc" {
            options.insert(b"vice_joyport".to_vec(), c"2".to_owned());
            options.insert(b"vice_mapper_x".to_vec(), c"RETROK_F1".to_owned());
        }
        CALLBACKS.with_borrow_mut(|slot| {
            *slot = Some(Callbacks {
                frame: Frame::default(),
                buttons: 0,
                audio,
                sample_rate,
                core_rate: f64::from(sample_rate),
                fps: 60.0,
                audio_phase: 0.0,
                pixel_format: RGB1555,
                directory,
                options,
                keys: [false; 323],
                keyboard: None,
            });
        });
        let mut core = Self {
            _library: library,
            _rom: rom,
            _path: path,
            api,
            loaded: false,
            _lock: lock,
        };
        let mut av = AvInfo::default();
        let mut info = SystemInfo {
            name: ptr::null(),
            version: ptr::null(),
            extensions: ptr::null(),
            need_fullpath: false,
            block_extract: false,
        };
        // SAFETY: Callbacks have ABI-compatible signatures, borrow initialized state on this
        // thread, and the path and content data are owned by the core for the entire session.
        unsafe {
            let api = &core.api;
            (api.retro_set_environment)(environment);
            (api.retro_set_video_refresh)(video_refresh);
            (api.retro_set_audio_sample)(audio_sample);
            (api.retro_set_audio_sample_batch)(audio_batch);
            (api.retro_set_input_poll)(input_poll);
            (api.retro_set_input_state)(input_state);
            (api.retro_init)();
            (api.retro_get_system_info)(&mut info);
            ensure!(
                !info.need_fullpath || core._path.is_some(),
                "The emulator requires a game file"
            );
            let game = GameInfo {
                path: core
                    ._path
                    .as_ref()
                    .map_or(ptr::null(), |path| path.as_ptr()),
                data: if info.need_fullpath {
                    ptr::null()
                } else {
                    core._rom.as_ptr().cast()
                },
                size: if info.need_fullpath {
                    0
                } else {
                    core._rom.len()
                },
                meta: ptr::null(),
            };
            core.loaded = (api.retro_load_game)(&game);
            ensure!(core.loaded, "The {name} emulator could not load this game");
            (api.retro_set_controller_port_device)(0, DEVICE_JOYPAD);
            (api.retro_get_system_av_info)(&mut av);
        }
        ensure!(
            av.timing.fps.is_finite() && av.timing.fps > 0.0,
            "Invalid core frame rate"
        );
        update_av(&av);
        Ok(core)
    }

    pub fn key(&mut self, id: usize, down: bool) {
        let event = CALLBACKS.with_borrow_mut(|slot| {
            let callbacks = slot.as_mut().unwrap();
            let key = callbacks.keys.get_mut(id)?;
            if std::mem::replace(key, down) != down {
                callbacks.keyboard
            } else {
                None
            }
        });
        if let Some(event) = event {
            // SAFETY: The loaded core registered this callback on the current thread.
            unsafe { event(down, id as c_uint, 0, 0) };
        }
    }

    pub fn clear_keys(&mut self) {
        let (keys, event) = CALLBACKS.with_borrow_mut(|slot| {
            let callbacks = slot.as_mut().unwrap();
            (
                std::mem::replace(&mut callbacks.keys, [false; 323]),
                callbacks.keyboard,
            )
        });
        if let Some(event) = event {
            for (id, down) in keys.into_iter().enumerate() {
                if down {
                    // SAFETY: Release each held key through the registered core callback.
                    unsafe { event(false, id as c_uint, 0, 0) };
                }
            }
        }
    }

    pub fn fps(&self) -> f64 {
        CALLBACKS.with_borrow(|slot| slot.as_ref().unwrap().fps)
    }

    pub fn step(&mut self, buttons: u16) {
        CALLBACKS.with_borrow_mut(|slot| slot.as_mut().unwrap().buttons = buttons);
        // SAFETY: This instance owns the initialized core. No callback state is borrowed here.
        unsafe { (self.api.retro_run)() };
    }

    pub fn with_frame<R>(&self, f: impl FnOnce(&Frame) -> R) -> R {
        CALLBACKS.with_borrow(|slot| f(&slot.as_ref().unwrap().frame))
    }

    pub fn save_state(&self) -> Result<Vec<u8>> {
        // SAFETY: This instance has exclusive access to the live core.
        let size = unsafe { (self.api.retro_serialize_size)() };
        ensure!(
            (1..=MAX_STATE_BYTES).contains(&size),
            "Unsupported save-state size"
        );
        let mut state = vec![0; size];
        // SAFETY: The buffer is writable for the advertised size.
        ensure!(
            unsafe { (self.api.retro_serialize)(state.as_mut_ptr().cast(), size) },
            "The emulator could not save progress"
        );
        Ok(state)
    }

    pub fn restore_state(&mut self, state: &[u8]) -> Result<()> {
        // SAFETY: The buffer remains readable throughout the call, and this instance owns the core.
        let expected_size = unsafe { (self.api.retro_serialize_size)() };
        ensure!(
            !state.is_empty() && state.len() <= expected_size,
            "Save-state size does not match the game"
        );
        ensure!(
            unsafe { (self.api.retro_unserialize)(state.as_ptr().cast(), state.len()) },
            "The emulator could not restore progress"
        );
        Ok(())
    }
}

fn core_library(name: &str) -> Result<PathBuf> {
    #[cfg(any(target_os = "ios", target_os = "tvos"))]
    {
        Ok(std::env::current_exe()?
            .with_file_name("Frameworks")
            .join(format!("{name}.framework"))
            .join(name))
    }
    #[cfg(not(any(target_os = "ios", target_os = "tvos")))]
    {
        Ok(core_directory().join(format!("{name}_libretro.dylib")))
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        // SAFETY: This instance holds the only lock and the callbacks are alive for teardown.
        unsafe {
            if self.loaded {
                (self.api.retro_unload_game)();
            }
            (self.api.retro_deinit)();
        }
        CALLBACKS.with_borrow_mut(|slot| *slot = None);
    }
}

extern "C" fn environment(command: c_uint, data: *mut c_void) -> bool {
    if command == GET_INPUT_BITMASKS {
        return true;
    }
    if data.is_null() {
        return false;
    }
    // SAFETY: Each supported command specifies the pointed-to type in libretro.h.
    unsafe {
        match command {
            GET_LOG_INTERFACE => {
                data.cast::<unsafe extern "C" fn(c_int, *const c_char, ...)>()
                    .write(retroport_core_log);
                true
            }
            GET_CAN_DUPE => {
                data.cast::<bool>().write(true);
                true
            }
            GET_SYSTEM_DIRECTORY | GET_SAVE_DIRECTORY => {
                CALLBACKS.with_borrow(|slot| {
                    data.cast::<*const c_char>()
                        .write(slot.as_ref().unwrap().directory.as_ptr())
                });
                true
            }
            SET_PIXEL_FORMAT => {
                let format = data.cast::<c_int>().read();
                if !matches!(format, RGB1555 | XRGB8888 | RGB565) {
                    return false;
                }
                CALLBACKS.with_borrow_mut(|slot| slot.as_mut().unwrap().pixel_format = format);
                true
            }
            SET_KEYBOARD_CALLBACK => {
                let keyboard = data.cast::<KeyboardCallback>().read().callback;
                CALLBACKS.with_borrow_mut(|slot| slot.as_mut().unwrap().keyboard = keyboard);
                true
            }
            SET_VARIABLES => {
                // Request the legacy list, whose first value is each option's default.
                let mut variable = data.cast::<Variable>();
                CALLBACKS.with_borrow_mut(|slot| {
                    let options = &mut slot.as_mut().unwrap().options;
                    while !(*variable).key.is_null() {
                        let key = CStr::from_ptr((*variable).key).to_bytes();
                        let definition = CStr::from_ptr((*variable).value).to_bytes();
                        if let Some(values) = definition.splitn(2, |byte| *byte == b';').nth(1)
                            && let Some(first) =
                                values.trim_ascii_start().split(|byte| *byte == b'|').next()
                            && let Ok(value) = CString::new(first)
                        {
                            options.entry(key.to_vec()).or_insert(value);
                        }
                        variable = variable.add(1);
                    }
                });
                true
            }
            GET_VARIABLE => {
                let variable = &mut *data.cast::<Variable>();
                if variable.key.is_null() {
                    return false;
                }
                let key = CStr::from_ptr(variable.key).to_bytes();
                CALLBACKS.with_borrow(|slot| {
                    variable.value = slot
                        .as_ref()
                        .unwrap()
                        .options
                        .get(key)
                        .map_or(ptr::null(), |value| value.as_ptr());
                });
                true
            }
            GET_CORE_OPTIONS_VERSION => {
                data.cast::<c_uint>().write(0);
                true
            }
            SET_SYSTEM_AV_INFO => {
                update_av(&*data.cast::<AvInfo>());
                true
            }
            SET_GEOMETRY => {
                let geometry = &*data.cast::<Geometry>();
                CALLBACKS.with_borrow_mut(|slot| {
                    slot.as_mut().unwrap().frame.aspect = geometry.aspect_ratio
                });
                true
            }
            GET_VARIABLE_UPDATE => {
                data.cast::<bool>().write(false);
                true
            }
            GET_TARGET_SAMPLE_RATE => {
                let rate = CALLBACKS.with_borrow(|slot| slot.as_ref().unwrap().sample_rate);
                data.cast::<c_uint>().write(rate);
                true
            }
            _ => false,
        }
    }
}

fn update_av(av: &AvInfo) {
    CALLBACKS.with_borrow_mut(|slot| {
        let callbacks = slot.as_mut().unwrap();
        callbacks.frame.aspect = av.geometry.aspect_ratio;
        if (10.0..=500.0).contains(&av.timing.fps) {
            callbacks.fps = av.timing.fps;
        }
        if av.timing.sample_rate.is_finite() && av.timing.sample_rate >= 8_000.0 {
            callbacks.core_rate = av.timing.sample_rate;
        }
    });
}

extern "C" fn video_refresh(data: *const c_void, width: c_uint, height: c_uint, pitch: usize) {
    // A null frame repeats the previous pixels.
    if data.is_null() || width == 0 || height == 0 || width > 2048 || height > 2048 {
        return;
    }
    CALLBACKS.with_borrow_mut(|slot| {
        let callbacks = slot.as_mut().unwrap();
        let bytes_per_pixel = if callbacks.pixel_format == XRGB8888 {
            4
        } else {
            2
        };
        let row_bytes = width as usize * bytes_per_pixel;
        if !(row_bytes..=16_384).contains(&pitch) {
            return;
        }
        let frame = &mut callbacks.frame;
        let width_bytes = width as usize * 4;
        frame.width = width;
        frame.height = height;
        frame.pixels.resize(width_bytes * height as usize, 0);
        for (row, dst) in frame.pixels.chunks_exact_mut(width_bytes).enumerate() {
            // SAFETY: Libretro keeps the frame live for the callback and pitch is in bytes.
            let src =
                unsafe { slice::from_raw_parts(data.cast::<u8>().add(row * pitch), row_bytes) };
            if bytes_per_pixel == 4 {
                dst.copy_from_slice(src);
                continue;
            }
            let rgb565 = callbacks.pixel_format == RGB565;
            for (in_pixel, out_pixel) in src.chunks_exact(2).zip(dst.chunks_exact_mut(4)) {
                let value = u16::from_ne_bytes([in_pixel[0], in_pixel[1]]);
                let expand = |component: u16, max: u16| (component * 255 / max) as u8;
                out_pixel[0] = expand(value & 31, 31);
                out_pixel[1] = expand(
                    (value >> 5) & if rgb565 { 63 } else { 31 },
                    if rgb565 { 63 } else { 31 },
                );
                out_pixel[2] = expand((value >> if rgb565 { 11 } else { 10 }) & 31, 31);
                out_pixel[3] = 255;
            }
        }
    });
}

impl Callbacks {
    fn push_audio(&mut self, frame: [i16; 2]) {
        if let Some(queue) = &self.audio {
            self.audio_phase += f64::from(self.sample_rate);
            while self.audio_phase >= self.core_rate {
                self.audio_phase -= self.core_rate;
                let _ = queue.push(frame);
            }
        }
    }
}

extern "C" fn audio_sample(left: i16, right: i16) {
    CALLBACKS.with_borrow_mut(|slot| slot.as_mut().unwrap().push_audio([left, right]));
}

extern "C" fn audio_batch(data: *const i16, frames: usize) -> usize {
    if data.is_null() || frames == 0 || frames > isize::MAX as usize / 4 {
        return 0;
    }
    CALLBACKS.with_borrow_mut(|slot| {
        let callbacks = slot.as_mut().unwrap();
        if callbacks.audio.is_some() {
            // SAFETY: The core provides two interleaved i16 samples per frame for this call.
            let stereo = unsafe { slice::from_raw_parts(data.cast::<[i16; 2]>(), frames) };
            for &frame in stereo {
                callbacks.push_audio(frame);
            }
        }
    });
    frames
}

extern "C" fn input_poll() {}

extern "C" fn input_state(port: c_uint, device: c_uint, index: c_uint, id: c_uint) -> i16 {
    if port != 0 || index != 0 {
        return 0;
    }
    if device == DEVICE_KEYBOARD {
        return CALLBACKS.with_borrow(|slot| {
            slot.as_ref()
                .unwrap()
                .keys
                .get(id as usize)
                .is_some_and(|&down| down) as i16
        });
    }
    if device != DEVICE_JOYPAD {
        return 0;
    }
    let buttons = CALLBACKS.with_borrow(|slot| slot.as_ref().unwrap().buttons);
    match id {
        JOYPAD_MASK => buttons as i16,
        0..=15 => ((buttons >> id) & 1) as i16,
        _ => 0,
    }
}
