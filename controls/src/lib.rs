//! Digital controls shared by the host clients. No window, controller, or emulator APIs.

/// Physical positions, numbered like the browser's Standard Gamepad layout.
/// An adapter can pass a bitmask with one bit per position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Control {
    South = 0,
    East = 1,
    West = 2,
    North = 3,
    LeftShoulder = 4,
    RightShoulder = 5,
    Select = 8,
    Start = 9,
    Up = 12,
    Down = 13,
    Left = 14,
    Right = 15,
}

impl Control {
    pub const fn mask(self) -> u16 {
        1 << self as u8
    }

    pub const fn directional(self) -> bool {
        matches!(self, Self::Up | Self::Down | Self::Left | Self::Right)
    }
}

/// A button on the emulated RetroPad, numbered according to the Libretro ABI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum RetroButton {
    B = 0,
    Y = 1,
    Select = 2,
    Start = 3,
    Up = 4,
    Down = 5,
    Left = 6,
    Right = 7,
    A = 8,
    X = 9,
    L = 10,
    R = 11,
}

impl RetroButton {
    pub const fn mask(self) -> u16 {
        1 << self as u8
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::B => "b",
            Self::Y => "y",
            Self::Select => "select",
            Self::Start => "start",
            Self::Up => "up",
            Self::Down => "down",
            Self::Left => "left",
            Self::Right => "right",
            Self::A => "a",
            Self::X => "x",
            Self::L => "l",
            Self::R => "r",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Binding {
    pub control: Control,
    /// Physical keyboard key, using KeyboardEvent.code names across hosts.
    pub key: &'static str,
    pub button: RetroButton,
    /// A missing label keeps this binding available on keys and gamepads only.
    pub touch_label: Option<&'static str>,
}

impl Binding {
    pub const fn aliases(self) -> &'static [&'static str] {
        if matches!(self.control, Control::Select) {
            &["ShiftRight"]
        } else if matches!(self.control, Control::West)
            && matches!(self.button, RetroButton::X)
            && self.touch_label.is_some()
        {
            &["F1"]
        } else {
            &[]
        }
    }
}

#[derive(Clone, Copy)]
pub struct Profile {
    pub bindings: &'static [Binding],
    pub keyboard_hint: &'static str,
    pub text_input: bool,
}

const fn bind(
    control: Control,
    key: &'static str,
    button: RetroButton,
    touch_label: &'static str,
) -> Binding {
    Binding {
        control,
        key,
        button,
        touch_label: Some(touch_label),
    }
}

const UP: Binding = bind(Control::Up, "ArrowUp", RetroButton::Up, "↑");
const LEFT: Binding = bind(Control::Left, "ArrowLeft", RetroButton::Left, "←");
const DOWN: Binding = bind(Control::Down, "ArrowDown", RetroButton::Down, "↓");
const RIGHT: Binding = bind(Control::Right, "ArrowRight", RetroButton::Right, "→");
const SELECT: Binding = bind(Control::Select, "ShiftLeft", RetroButton::Select, "Select");
const START: Binding = bind(Control::Start, "Enter", RetroButton::Start, "Start");
const HANDHELD_B: Binding = bind(Control::East, "KeyZ", RetroButton::B, "B");
const HANDHELD_A: Binding = bind(Control::South, "KeyX", RetroButton::A, "A");
const FIRE: Binding = bind(Control::South, "KeyX", RetroButton::B, "Fire");
const MODE: Binding = bind(Control::West, "KeyZ", RetroButton::X, "Mode");

const TWO_BUTTONS: &[Binding] = &[UP, LEFT, DOWN, RIGHT, HANDHELD_B, HANDHELD_A, SELECT, START];
const GBA: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    HANDHELD_B,
    HANDHELD_A,
    bind(Control::LeftShoulder, "KeyA", RetroButton::L, "L"),
    bind(Control::RightShoulder, "KeyS", RetroButton::R, "R"),
    SELECT,
    START,
];
const SNES: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    bind(Control::West, "KeyZ", RetroButton::Y, "Y"),
    bind(Control::South, "KeyX", RetroButton::B, "B"),
    bind(Control::North, "KeyA", RetroButton::X, "X"),
    bind(Control::East, "KeyS", RetroButton::A, "A"),
    bind(Control::LeftShoulder, "KeyQ", RetroButton::L, "L"),
    bind(Control::RightShoulder, "KeyW", RetroButton::R, "R"),
    SELECT,
    START,
];
const COMPUTER_SELECT: Binding = Binding {
    touch_label: None,
    ..SELECT
};
const COMPUTER_START: Binding = Binding {
    touch_label: None,
    ..START
};
const C64: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    MODE,
    FIRE,
    COMPUTER_SELECT,
    COMPUTER_START,
];
const AMIGA: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    FIRE,
    Binding {
        touch_label: None,
        ..MODE
    },
    COMPUTER_SELECT,
    COMPUTER_START,
];
const ATARI_2600: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    FIRE,
    SELECT,
    bind(Control::Start, "Enter", RetroButton::Start, "Reset"),
];
const SEGA_ONE: Binding = bind(Control::South, "KeyX", RetroButton::B, "1");
const SEGA_TWO: Binding = bind(Control::East, "KeyZ", RetroButton::A, "2");
const MASTER_SYSTEM: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    SEGA_ONE,
    SEGA_TWO,
    bind(Control::Start, "Enter", RetroButton::Start, "Pause"),
];
const GAME_GEAR: &[Binding] = &[UP, LEFT, DOWN, RIGHT, SEGA_ONE, SEGA_TWO, START];
const MEGA_DRIVE: &[Binding] = &[
    UP,
    LEFT,
    DOWN,
    RIGHT,
    bind(Control::West, "KeyZ", RetroButton::Y, "A"),
    bind(Control::South, "KeyX", RetroButton::B, "B"),
    bind(Control::East, "KeyS", RetroButton::A, "C"),
    START,
];

impl Profile {
    pub fn for_game(platform: &str, id: &str) -> Self {
        let (bindings, keyboard_hint) = match platform {
            "Game Boy" | "Game Boy Color" | "NES" => (
                TWO_BUTTONS,
                "Arrows move · X/Z action · Return starts · Left Shift selects",
            ),
            "Game Boy Advance" => (
                GBA,
                "Arrows move · X/Z action · A/S shoulders · Return starts",
            ),
            "SNES" => (
                SNES,
                "Arrows move · X/Z/S/A face buttons · Q/W shoulders · Return starts",
            ),
            "Commodore 64" if id == "8-bit-island" => {
                return Self {
                    bindings: &[],
                    keyboard_hint: "Type commands · Return submits",
                    text_input: true,
                };
            }
            "Commodore 64" => (C64, "Arrows move · X fires · Z or F1 opens game modes"),
            "Amiga" => (
                AMIGA,
                "Amiga boots from floppy · Arrows move and jump · X fires",
            ),
            "Atari 2600" => (
                ATARI_2600,
                "Arrows move · X fires · Shift selects · Return resets",
            ),
            "Master System" => (
                MASTER_SYSTEM,
                "Arrows move · X/Z map to 1/2 · Return pauses",
            ),
            "Game Gear" => (GAME_GEAR, "Arrows move · X/Z map to 1/2 · Return starts"),
            "Mega Drive / Genesis" => (
                MEGA_DRIVE,
                "Arrows move · Z/X/S map to A/B/C · Return starts",
            ),
            _ => (&[][..], ""),
        };
        Self {
            bindings,
            keyboard_hint,
            text_input: false,
        }
    }

    pub fn keyboard_button(self, code: &str) -> Option<RetroButton> {
        self.bindings
            .iter()
            .find(|binding| binding.key == code || binding.aliases().contains(&code))
            .map(|binding| binding.button)
    }

    pub fn retro_mask(self, pressed: u16) -> u16 {
        self.bindings
            .iter()
            .filter(|binding| pressed & binding.control.mask() != 0)
            .fold(0, |mask, binding| mask | binding.button.mask())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_inputs_agree_for_each_profile() {
        for platform in [
            "Game Boy",
            "Game Boy Color",
            "Game Boy Advance",
            "NES",
            "SNES",
            "Commodore 64",
            "Amiga",
            "Atari 2600",
            "Master System",
            "Mega Drive / Genesis",
            "Game Gear",
        ] {
            let profile = Profile::for_game(platform, "");
            assert!(!profile.bindings.is_empty());
            for binding in profile.bindings {
                assert_eq!(profile.keyboard_button(binding.key), Some(binding.button));
                assert_eq!(
                    profile.retro_mask(binding.control.mask()),
                    binding.button.mask()
                );
            }
        }
        let handheld = Profile::for_game("Game Boy", "");
        assert_eq!(
            handheld.keyboard_button("ShiftRight"),
            Some(RetroButton::Select)
        );
        assert_eq!(
            handheld.retro_mask(Control::South.mask()),
            RetroButton::A.mask()
        );
        let snes = Profile::for_game("SNES", "");
        assert_eq!(
            snes.retro_mask(Control::South.mask() | Control::LeftShoulder.mask()),
            RetroButton::B.mask() | RetroButton::L.mask()
        );
        let text = Profile::for_game("Commodore 64", "8-bit-island");
        assert!(text.text_input);
        assert_eq!(text.retro_mask(u16::MAX), 0);
    }
}
