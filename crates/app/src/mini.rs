//! **The mini player's rules**: where its window sits, what a key over it does, whether a video
//! asked for takes over the one in it, how its frame and the dimming fade. Plain functions, so
//! they can be tested without a TV; `host` and the main loop gather the inputs and apply the
//! results.

use plx_machine::machine::Key;

/// The window's sizes (small, medium, large) on the 1920x1080 canvas.
pub const SIZES: [(f32, f32); 3] = [(384., 216.), (480., 270.), (640., 360.)];
/// The window's distance from the screen's edges.
pub const MARGIN: f32 = 48.;
/// The whole screen, as the window's rectangle before it shrinks.
pub const FULL: [f32; 4] = [0., 0., 1920., 1080.];

/// Play (450), pause (72) and play/pause (261).
const MEDIA: [u32; 3] = [450, 72, 261];
/// The page dims after this long without a key while a video plays in the window.
const DIM_AFTER_MS: u32 = 30_000;
/// The window's frame stays this long after the last key or pointer move over it, then fades.
const CHROME_MS: u32 = 3_000;
const CHROME_FADE_MS: u32 = 400;

/// Whether a video can play in a small window at all: the picture is placed through the SDL
/// exported window, which webOS 4 does not have (its video plane stays full screen).
pub fn available() -> bool {
    #[cfg(windows)]
    {
        true
    }
    #[cfg(not(windows))]
    {
        crate::vplane::exported_window()
    }
}

/// The window's rectangle `[x, y, w, h]` on the canvas, in corner `corner` (0 top left, 1 top
/// right, 2 bottom left, 3 bottom right) at size `size` (an index into [`SIZES`]). Values out of
/// range (a hand-edited settings file) count as the last one.
pub fn rect(corner: u8, size: u8) -> [f32; 4] {
    let (w, h) = SIZES[(size as usize).min(SIZES.len() - 1)];
    let corner = corner.min(3);
    let x = if corner & 1 == 1 { FULL[2] - MARGIN - w } else { MARGIN };
    let y = if corner & 2 == 2 { FULL[3] - MARGIN - h } else { MARGIN };
    [x, y, w, h]
}

/// The corner whose quarter of the screen holds the point (the window's centre after a drag).
pub fn nearest_corner(cx: f32, cy: f32) -> u8 {
    (cx >= FULL[2] / 2.) as u8 | ((cy >= FULL[3] / 2.) as u8) << 1
}

/// Leaving the player keeps its video playing in the window: the setting is on, the TV can place
/// the picture (`available`), a playback exists (`active`) and has a picture to show (`watching`:
/// playing or paused, or loading again after it played). Anything else ends the playback, as
/// leaving the player always did.
pub fn minimizes(setting: bool, available: bool, active: bool, watching: bool) -> bool {
    setting && available && active && watching
}

/// What a screen's request to play a video means while a mini player may be up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnPlay {
    /// No mini player: the video starts as ever.
    Fresh,
    /// The video is the one in the window: its playback goes on, full screen.
    Adopt,
    /// Another video (or this one asked for anew): the window's playback ends first.
    Replace,
}

/// `on`: a mini player is up. `same_id`: the video asked for is the one in it. `live_phase`: its
/// playback is still one to go on with (not ended or failed). `asked`: the request names a
/// position to start at ("from the start", a cast with a start time), which a playback that
/// just goes on would not honour.
pub fn on_play(on: bool, same_id: bool, live_phase: bool, asked: bool) -> OnPlay {
    match (on, same_id && live_phase && !asked) {
        (false, _) => OnPlay::Fresh,
        (true, true) => OnPlay::Adopt,
        (true, false) => OnPlay::Replace,
    }
}

/// What a key does while a mini player is up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyAct {
    /// Not the mini player's: the page gets it.
    Pass,
    /// The mini player's, and nothing to do (a release or repeat of one of its keys).
    Swallow,
    /// The window takes the keys.
    Focus,
    /// The keys go back to the page.
    Unfocus,
    /// Back to the full-screen player.
    Expand,
    /// The playback ends and the window goes.
    Close,
    /// A media key with this code: play, pause or the toggle.
    Pause(u32),
}

/// A colour button (the web codes 403 to 406, LG's own 486 to 489).
fn colour(wcode: u32) -> bool {
    matches!(wcode, 403..=406 | 486..=489)
}

/// The mini player's answer to a key. `on`: it is up; `focused`: its window has the keys;
/// `surface_up`: a menu or panel is open over the page; `down`: the press itself, not a repeat or
/// the release.
///
/// The media keys are the window's in every state. STOP closes it and a colour button moves
/// the keys to it or back, unless a menu or panel is open (the keys are that one's then). The
/// caller asks about a colour button only when it has no action of its own. With the keys, OK
/// opens the player, BACK closes the window and an arrow hands the keys back.
///
/// A repeat or release of a media, STOP or colour key is swallowed with its press. Those of OK,
/// BACK and the arrows pass: their press may have been the page's (and the pointer's button
/// release arrives as an OK release), so the caller swallows them only after a press it took.
pub fn key(on: bool, focused: bool, surface_up: bool, key: Key, wcode: u32, down: bool) -> KeyAct {
    if !on {
        return KeyAct::Pass;
    }
    let press = |act| if down { act } else { KeyAct::Swallow };
    if MEDIA.contains(&wcode) {
        return press(KeyAct::Pause(wcode));
    }
    if surface_up {
        return KeyAct::Pass;
    }
    if crate::screens::player::WCODE_STOP.contains(&wcode) {
        return press(KeyAct::Close);
    }
    if colour(wcode) {
        return press(if focused { KeyAct::Unfocus } else { KeyAct::Focus });
    }
    if !focused || !down {
        return KeyAct::Pass;
    }
    match key {
        Key::Ok => KeyAct::Expand,
        Key::Back => KeyAct::Close,
        Key::Up | Key::Down | Key::Left | Key::Right => KeyAct::Unfocus,
        Key::Other => KeyAct::Pass,
    }
}

/// An arrow that found nothing to move to points at the window in `corner`: the keys go to it.
pub fn toward(corner: u8, key: Key) -> bool {
    let corner = corner.min(3);
    match key {
        Key::Left => corner & 1 == 0,
        Key::Right => corner & 1 == 1,
        Key::Up => corner & 2 == 0,
        Key::Down => corner & 2 == 2,
        _ => false,
    }
}

/// How dark the page under the window is (0 clear, 1 black) after `idle_ms` without a key: a
/// page that stays lit under a playing video would burn into an OLED panel. Dimmed after half
/// a minute and black at the idle blank's time (`black_after_ms`); with the keys on the window
/// the page is dimmed a little, to show where they are.
pub fn scrim(idle_ms: u32, focused: bool, black_after_ms: u32) -> f32 {
    if idle_ms >= black_after_ms {
        1.0
    } else if idle_ms >= DIM_AFTER_MS {
        0.55
    } else if focused {
        0.35
    } else {
        0.0
    }
}

/// The opacity of the window's frame at `now`, last used at `touched_ms`: shown for 3 s, then
/// faded out (nothing is drawn over a window nobody is using).
pub fn chrome_alpha(now: u32, touched_ms: u32) -> f32 {
    let dt = now.wrapping_sub(touched_ms);
    if dt <= CHROME_MS {
        1.0
    } else {
        1.0 - ((dt - CHROME_MS) as f32 / CHROME_FADE_MS as f32).min(1.0)
    }
}

/// The mini player's state (the host's; the playback itself is the player's).
#[derive(Clone, Debug, PartialEq)]
pub struct Mini {
    /// A video plays in the window and no player page owns it.
    pub on: bool,
    /// The window's rectangle now, on the canvas (eased toward its corner's [`rect`]).
    pub now: [f32; 4],
    /// The window has the keys.
    pub focused: bool,
    /// The pointer is over the window.
    pub hover: bool,
    /// When the window was last used ([`chrome_alpha`]).
    pub touched_ms: u32,
    /// The end of the video in the window was acted on.
    pub ended_handled: bool,
    /// How dark the page is drawn now (eased toward [`scrim`]).
    pub scrim: f32,
    /// The button that moves the keys to the window was named once in this run.
    pub hinted: bool,
    /// The code (or sym) of a press the mini player took: its repeats and release go with it.
    pub swallow_up: Option<u32>,
}

impl Default for Mini {
    fn default() -> Self {
        Mini { on: false, now: FULL, focused: false, hover: false, touched_ms: 0, ended_handled: false, scrim: 0.0, hinted: false, swallow_up: None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaving_the_player_minimises_only_a_video_with_a_picture() {
        assert!(minimizes(true, true, true, true));
        assert!(!minimizes(false, true, true, true), "the setting is off");
        assert!(!minimizes(true, false, true, true), "webOS 4: the picture cannot be placed");
        assert!(!minimizes(true, true, false, true), "no playback");
        assert!(!minimizes(true, true, true, false), "still resolving, ended or failed");
    }

    #[test]
    fn every_window_is_on_screen_and_16_9() {
        for corner in 0..4u8 {
            for size in 0..3u8 {
                let [x, y, w, h] = rect(corner, size);
                assert!(x >= MARGIN && y >= MARGIN && x + w <= 1920. - MARGIN && y + h <= 1080. - MARGIN, "{corner} {size}");
                assert!((w * 9. - h * 16.).abs() < 0.01, "{corner} {size}");
                assert_eq!((w, h), SIZES[size as usize]);
                // It sits in the corner it is named after.
                assert_eq!(nearest_corner(x + w / 2., y + h / 2.), corner);
            }
        }
        assert_eq!(rect(3, 1), [1920. - 48. - 480., 1080. - 48. - 270., 480., 270.]);
        assert_eq!(rect(0, 0), [48., 48., 384., 216.]);
        // A hand-edited settings file: no panic, the last corner and size.
        assert_eq!(rect(7, 255), rect(3, 2));
        assert_eq!(rect(255, 3), rect(3, 2));
    }

    #[test]
    fn the_nearest_corner_is_the_points_quarter() {
        assert_eq!(nearest_corner(100., 100.), 0);
        assert_eq!(nearest_corner(1800., 100.), 1);
        assert_eq!(nearest_corner(100., 1000.), 2);
        assert_eq!(nearest_corner(1800., 1000.), 3);
        assert_eq!(nearest_corner(959., 539.), 0);
        assert_eq!(nearest_corner(960., 540.), 3);
    }

    #[test]
    fn a_play_adopts_only_the_same_live_video_not_asked_from_a_position() {
        for same in [false, true] {
            for live in [false, true] {
                for asked in [false, true] {
                    assert_eq!(on_play(false, same, live, asked), OnPlay::Fresh, "no mini player: as ever");
                    let want = if same && live && !asked { OnPlay::Adopt } else { OnPlay::Replace };
                    assert_eq!(on_play(true, same, live, asked), want, "{same} {live} {asked}");
                }
            }
        }
        assert_eq!(on_play(true, true, true, true), OnPlay::Replace, "\"from the start\" starts it again");
    }

    const ARROWS: [Key; 4] = [Key::Up, Key::Down, Key::Left, Key::Right];
    const STOP: [u32; 3] = [120, 260, 413];

    #[test]
    fn without_the_keys_the_media_and_stop_keys_act() {
        for w in [450, 72, 261] {
            assert_eq!(key(true, false, false, Key::Other, w, true), KeyAct::Pause(w));
            assert_eq!(key(true, false, false, Key::Other, w, false), KeyAct::Swallow);
            // Over a card's menu too: the video is the only thing they can mean.
            assert_eq!(key(true, false, true, Key::Other, w, true), KeyAct::Pause(w));
            assert_eq!(key(true, true, false, Key::Other, w, true), KeyAct::Pause(w));
        }
        for w in STOP {
            assert_eq!(key(true, false, false, Key::Other, w, true), KeyAct::Close);
            assert_eq!(key(true, false, false, Key::Other, w, false), KeyAct::Swallow);
            assert_eq!(key(true, true, false, Key::Other, w, true), KeyAct::Close);
        }
        // The page keeps its own keys.
        for k in ARROWS.into_iter().chain([Key::Ok, Key::Back, Key::Other]) {
            for down in [true, false] {
                assert_eq!(key(true, false, false, k, 0, down), KeyAct::Pass, "{k:?}");
            }
        }
        // The lounge's BACK (code 482, no sym) is BACK.
        assert_eq!(key(true, false, false, Key::Back, 482, true), KeyAct::Pass);
    }

    #[test]
    fn a_colour_button_moves_the_keys() {
        for w in [403, 404, 405, 406, 486, 487, 488, 489] {
            assert_eq!(key(true, false, false, Key::Other, w, true), KeyAct::Focus);
            assert_eq!(key(true, true, false, Key::Other, w, true), KeyAct::Unfocus);
            assert_eq!(key(true, false, false, Key::Other, w, false), KeyAct::Swallow);
        }
        assert_eq!(key(true, false, false, Key::Other, 402, true), KeyAct::Pass);
        assert_eq!(key(true, false, false, Key::Other, 490, true), KeyAct::Pass);
    }

    #[test]
    fn with_the_keys_ok_expands_back_closes_and_an_arrow_hands_them_back() {
        assert_eq!(key(true, true, false, Key::Ok, 0, true), KeyAct::Expand);
        assert_eq!(key(true, true, false, Key::Back, 0, true), KeyAct::Close);
        assert_eq!(key(true, true, false, Key::Back, 482, true), KeyAct::Close);
        for k in ARROWS {
            assert_eq!(key(true, true, false, k, 0, true), KeyAct::Unfocus, "{k:?}");
        }
        assert_eq!(key(true, true, false, Key::Other, 0, true), KeyAct::Pass);
        // Releases are the caller's to pair with the press it took: the pointer's button
        // release is an OK release too.
        for k in ARROWS.into_iter().chain([Key::Ok, Key::Back]) {
            assert_eq!(key(true, true, false, k, 0, false), KeyAct::Pass, "{k:?}");
        }
    }

    #[test]
    fn everything_passes_when_no_mini_player_is_up() {
        for focused in [false, true] {
            for surface in [false, true] {
                for down in [false, true] {
                    for k in ARROWS.into_iter().chain([Key::Ok, Key::Back, Key::Other]) {
                        for w in [0, 450, 72, 261, 120, 260, 413, 403, 486, 482] {
                            assert_eq!(key(false, focused, surface, k, w, down), KeyAct::Pass);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_focus_keys_pass_when_a_menu_or_panel_is_open() {
        for focused in [false, true] {
            for down in [false, true] {
                for k in ARROWS.into_iter().chain([Key::Ok, Key::Back, Key::Other]) {
                    assert_eq!(key(true, focused, true, k, 0, down), KeyAct::Pass, "{k:?}");
                }
                for w in STOP.into_iter().chain([403, 406, 486, 489]) {
                    assert_eq!(key(true, focused, true, Key::Other, w, down), KeyAct::Pass, "{w}");
                }
            }
        }
    }

    #[test]
    fn a_dead_arrow_toward_the_window_reaches_it() {
        // Bottom right: Right and Down.
        assert!(toward(3, Key::Right) && toward(3, Key::Down) && !toward(3, Key::Left) && !toward(3, Key::Up));
        assert!(toward(0, Key::Left) && toward(0, Key::Up) && !toward(0, Key::Right) && !toward(0, Key::Down));
        assert!(toward(1, Key::Right) && toward(1, Key::Up) && !toward(1, Key::Left) && !toward(1, Key::Down));
        assert!(toward(2, Key::Left) && toward(2, Key::Down) && !toward(2, Key::Right) && !toward(2, Key::Up));
        for c in 0..4 {
            assert!(!toward(c, Key::Ok) && !toward(c, Key::Back) && !toward(c, Key::Other));
        }
        assert!(toward(9, Key::Down) && toward(9, Key::Right), "out of range: the last corner");
    }

    #[test]
    fn the_page_dims_then_goes_black() {
        let black = 300_000;
        assert_eq!(scrim(0, false, black), 0.0);
        assert_eq!(scrim(29_999, false, black), 0.0);
        assert_eq!(scrim(30_000, false, black), 0.55);
        assert_eq!(scrim(299_999, false, black), 0.55);
        assert_eq!(scrim(300_000, false, black), 1.0);
        assert_eq!(scrim(0, true, black), 0.35);
        assert_eq!(scrim(40_000, true, black), 0.55, "the idle dimming is the darker one");
        assert_eq!(scrim(300_000, true, black), 1.0);
        // An idle blank sooner than the dimming: black wins.
        assert_eq!(scrim(9_999, false, 10_000), 0.0);
        assert_eq!(scrim(10_000, false, 10_000), 1.0);
        assert_eq!(scrim(10_000, true, 10_000), 1.0);
    }

    #[test]
    fn the_frame_shows_for_three_seconds_then_fades() {
        assert_eq!(chrome_alpha(1_000, 1_000), 1.0);
        assert_eq!(chrome_alpha(4_000, 1_000), 1.0);
        assert!((chrome_alpha(4_200, 1_000) - 0.5).abs() < 1e-6);
        assert_eq!(chrome_alpha(4_400, 1_000), 0.0);
        assert_eq!(chrome_alpha(1_000_000, 1_000), 0.0);
        // The clock wraps.
        assert_eq!(chrome_alpha(100, u32::MAX - 100), 1.0);
    }

    #[test]
    fn a_new_state_is_off_and_full_screen() {
        let m = Mini::default();
        assert!(!m.on && !m.focused && !m.hover && !m.ended_handled && !m.hinted);
        assert_eq!((m.now, m.scrim, m.swallow_up, m.touched_ms), (FULL, 0.0, None, 0));
    }
}
