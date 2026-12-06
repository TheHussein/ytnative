//! The TV's own on-screen keyboard (LG's, through SDL text input): every language the TV has,
//! with its input methods (Chinese, Japanese, Korean, Hindi, Thai...), for the search field.
//! A screen asks for it ([`show`] / [`hide`]); the main loop, which owns SDL, starts and stops
//! SDL text input and turns what the keyboard types into `InputKind::Text` for the screen in
//! front: committed text, Backspace, and `"\n"` for its Enter key.

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

const NONE: u8 = 0;
const SHOW: u8 = 1;
const HIDE: u8 = 2;

static WANT: AtomicU8 = AtomicU8::new(NONE);
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The TV's keyboard came up at least once in this run.
static SEEN: AtomicBool = AtomicBool::new(false);
/// It was asked for and never came up: this TV has none (Search keeps ytnative's own keys).
static MISSING: AtomicBool = AtomicBool::new(false);
/// The compositor lacks the keyboard's interface (`wl::has_text_model`): no TV keyboard at all.
static NO_INTERFACE: AtomicBool = AtomicBool::new(false);
/// The "Search keyboard" setting: the TV's (true) or ytnative's.
static WANTED: AtomicBool = AtomicBool::new(true);

/// Search uses the TV's keyboard alone (on the TV, unless it never came up). The simulator keeps
/// ytnative's keys.
pub fn exclusive() -> bool {
    cfg!(not(windows)) && wanted() && !MISSING.load(Ordering::SeqCst)
}

/// The "Search keyboard" setting (host: at start and when it changes).
pub fn set_wanted(tv: bool) {
    WANTED.store(tv, Ordering::SeqCst);
}

/// The TV's keyboard may be asked for (the setting).
pub fn wanted() -> bool {
    WANTED.load(Ordering::SeqCst)
}

/// The TV has a keyboard to choose (Settings shows "Search keyboard" only then).
pub fn possible() -> bool {
    !NO_INTERFACE.load(Ordering::SeqCst)
}

/// Main loop: the keyboard is on screen.
pub fn note_shown() {
    SEEN.store(true, Ordering::SeqCst);
}

/// Main loop: asked for, not on screen after a while.
pub fn note_missing() {
    if !SEEN.load(Ordering::SeqCst) {
        MISSING.store(true, Ordering::SeqCst);
    }
}

/// Main loop: the TV cannot open its keyboard safely (`wl::has_text_model`): Search keeps
/// ytnative's own keys for the rest of the run.
pub fn note_unavailable() {
    NO_INTERFACE.store(true, Ordering::SeqCst);
    MISSING.store(true, Ordering::SeqCst);
}

// A crash guard (#49): LG's SDL crashed inside `SDL_StartTextInput` on a webOS 26 G6 whose
// compositor does offer the keyboard's interface, so no check made beforehand can tell. The
// call is bracketed by a mark on disk ("open" before, "ok" after); a run that finds "open" was
// ended by that call, and records "crashed". While the mark says so, the "Search keyboard"
// setting is turned to ytnative's keys at every start (a settings file that could not be saved
// does not bring the crash back); choosing the TV's keyboard again in Settings clears it.
// The mark goes in the data folder, or in /tmp where that folder takes no new files (webOS 26,
// #13): /tmp keeps it until the TV restarts.

const MARK: &str = "tv-keyboard";

fn marks() -> [std::path::PathBuf; 2] {
    [yt_core::paths::data_file(MARK), std::env::temp_dir().join(format!("ytnative-{MARK}"))]
}

fn write_mark(v: &str) {
    for p in marks() {
        if yt_core::fsutil::write_atomic(&p, v.as_bytes()).is_ok() {
            return;
        }
    }
}

/// Start-up (after the data folder is set): the TV's keyboard crashed the app on this TV, and the
/// setting must be ytnative's keys.
pub fn check_crash_mark() -> bool {
    if cfg!(windows) {
        return false;
    }
    let states: Vec<String> = marks().iter().map(|p| std::fs::read_to_string(p).unwrap_or_default()).collect();
    if states.iter().any(|s| s == "open") {
        crate::log("textin: the TV keyboard ended the last run; Search uses ytnative's keys");
        write_mark("crashed");
    }
    states.iter().any(|s| s == "open" || s == "crashed")
}

/// Settings: the TV's keyboard chosen again; the crash is forgotten.
pub fn clear_crash_mark() {
    for p in marks().iter().filter(|p| !cfg!(windows) && p.is_file()) {
        let _ = yt_core::fsutil::write_atomic(p, b"ok");
    }
    if !NO_INTERFACE.load(Ordering::SeqCst) {
        MISSING.store(false, Ordering::SeqCst);
    }
}

/// Main loop: around `SDL_StartTextInput` (`true` before, `false` once it returned).
pub fn mark_opening(on: bool) {
    if !cfg!(windows) {
        write_mark(if on { "open" } else { "ok" });
    }
}

/// Ask for the TV's keyboard (from a screen; started on the next frame).
pub fn show() {
    WANT.store(SHOW, Ordering::SeqCst);
}

/// Put it away (the screen left, a search was made).
pub fn hide() {
    WANT.store(HIDE, Ordering::SeqCst);
}

/// The TV's keyboard is up: text and its Backspace / Enter go to the search field.
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Main loop: what was asked since the last frame (`Some(true)` start, `Some(false)` stop).
pub fn take_request() -> Option<bool> {
    match WANT.swap(NONE, Ordering::SeqCst) {
        SHOW => Some(true),
        HIDE => Some(false),
        _ => None,
    }
}

/// Main loop: text input started or stopped.
pub fn set_active(on: bool) {
    ACTIVE.store(on, Ordering::SeqCst);
}
