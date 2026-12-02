#[cfg(target_os = "macos")]
unsafe extern "C" {
    fn retroport_gamepad_pressed() -> u16;
}

pub fn pressed() -> u16 {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: This is called on the window thread and reads an Apple controller snapshot.
        unsafe { retroport_gamepad_pressed() }
    }
    #[cfg(not(target_os = "macos"))]
    0
}
