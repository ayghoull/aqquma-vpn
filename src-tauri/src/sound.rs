pub fn samples(profile: &str, connected: bool) -> Option<&'static [u8]> {
    match (profile, connected) {
        ("air", true) => Some(include_bytes!("../../public/audio/air-connect.wav")),
        ("air", false) => Some(include_bytes!("../../public/audio/air-disconnect.wav")),
        ("glass", true) => Some(include_bytes!("../../public/audio/glass-connect.wav")),
        ("glass", false) => Some(include_bytes!("../../public/audio/glass-disconnect.wav")),
        ("digital", true) => Some(include_bytes!("../../public/audio/digital-connect.wav")),
        ("digital", false) => Some(include_bytes!("../../public/audio/digital-disconnect.wav")),
        ("soft", true) => Some(include_bytes!("../../public/audio/soft-connect.wav")),
        ("soft", false) => Some(include_bytes!("../../public/audio/soft-disconnect.wav")),
        _ => None,
    }
}
pub fn play(profile: &str, connected: bool) {
    let Some(wav) = samples(profile, connected) else {
        return;
    };
    #[cfg(windows)]
    {
        #[link(name = "winmm")]
        extern "system" {
            fn PlaySoundW(sound: *const u16, module: isize, flags: u32) -> i32;
        }
        // The embedded PCM buffer is static and remains alive during asynchronous playback.
        unsafe {
            PlaySoundW(wav.as_ptr() as *const u16, 0, 0x0001 | 0x0002 | 0x0004);
        }
    }
    #[cfg(not(windows))]
    let _ = wav;
}
