//! **The mini player's rules**: where its window sits, what a key over it does, whether a video
//! asked for takes over the one in it, how its frame and the dimming fade. Plain functions, so
//! they can be tested without a TV; `host` and the main loop gather the inputs and apply the
//! results.

use plx_machine::machine::{Edge, InputEvent, InputKind, Key};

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
/// The window gives the keys back after this long without one.
const FOCUS_MS: u32 = 6_000;
/// The side of the close button in the window's top right corner (pointer only).
pub const CLOSE_ZONE: f32 = 44.;
/// A button release this near its press is a click (farther is a drag).
const CLICK_SLOP: f32 = 24.;
/// After the window was asked to open the player, keys are held back this long at most: the
/// player's page takes a few frames to come, and a second OK must not reach the page under it.
const EXPAND_HOLD_MS: u32 = 800;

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
#[allow(dead_code)] // the window cannot be dragged yet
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
#[allow(dead_code)] // the main loop is not told about such an arrow yet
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

/// What the main loop does for a key or click the mini player took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Do {
    /// A media key with this code.
    Pause(u32),
    /// The playback ends and the window goes.
    Close,
    /// The player's page opens and takes the playback over.
    Expand,
}

/// Whether the point is in the rectangle `[x, y, w, h]`.
pub fn contains(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// The close button's square in the window `r`: its top right corner.
pub fn close_zone(r: [f32; 4]) -> [f32; 4] {
    [r[0] + r[2] - CLOSE_ZONE, r[1], CLOSE_ZONE, CLOSE_ZONE]
}

/// Takes the mini player's keys and pointer events out of one pass's `inputs`, before the page
/// sees them, and returns what they ask for. `at`: where the window rests ([`rect`]);
/// `surface_up`: a menu or panel is open over the page; `black`: the page was dimmed to black
/// (the input that wakes it does nothing else, as with the idle blank).
///
/// A press taken here takes its repeats and its release with it, also when the window is gone
/// by then (the release of the BACK that closed it must not reach the page). The pointer over
/// the window is the window's: a card under it is neither hovered nor clicked. A click on the
/// window opens the player, one on its close button closes it.
pub fn filter(m: &mut Mini, at: [f32; 4], surface_up: bool, black: bool, now: u32, inputs: &mut Vec<InputEvent<u32>>) -> Vec<Do> {
    let mut out = Vec::new();
    if !m.on && m.swallow_up.is_none() && m.press.is_none() {
        return out;
    }
    // A close in this pass: the events after it are the page's again.
    let mut on = m.on;
    inputs.retain(|ev| {
        let taken = match ev.kind {
            InputKind::Key { key: k, sym, wcode, edge, .. } => {
                let id = (k, sym, wcode);
                let down = edge == Edge::Down;
                if m.swallow_up == Some(id) {
                    if !down {
                        if edge == Edge::Up {
                            m.swallow_up = None;
                        }
                        return false;
                    }
                    m.swallow_up = None; // pressed anew (its release was never seen)
                }
                // The pointer's button let go (an OK release with no code).
                if id == (Key::Ok, 0, 0) && edge == Edge::Up {
                    let Some((px, py)) = m.press.take() else { return true };
                    let (x, y) = m.pointer;
                    if on && (x - px).hypot(y - py) <= CLICK_SLOP {
                        if contains(close_zone(at), px, py) {
                            out.push(Do::Close);
                            on = false;
                        } else {
                            m.focused = false;
                            m.expanding = Some(now);
                            out.push(Do::Expand);
                        }
                    }
                    return false;
                }
                if !on {
                    return true;
                }
                m.hover = false; // a key puts the pointer away
                let held = m.expanding.is_some_and(|t| now.wrapping_sub(t) < EXPAND_HOLD_MS);
                let act = if down && (black || held) { KeyAct::Swallow } else { key(true, m.focused, surface_up, k, wcode, down) };
                match act {
                    KeyAct::Pass => return true,
                    KeyAct::Swallow => {}
                    KeyAct::Focus => m.focused = true,
                    KeyAct::Unfocus => m.focused = false,
                    KeyAct::Expand => {
                        m.focused = false;
                        m.expanding = Some(now);
                        out.push(Do::Expand);
                    }
                    KeyAct::Close => {
                        out.push(Do::Close);
                        on = false;
                    }
                    KeyAct::Pause(w) => out.push(Do::Pause(w)),
                }
                if down {
                    m.swallow_up = Some(id);
                    m.touched_ms = now;
                }
                true
            }
            InputKind::Pointer { x, y, .. } | InputKind::Drag { x, y, .. } if on => {
                m.pointer = (x, y);
                if m.press.is_none() {
                    m.hover = !surface_up && contains(at, x, y);
                }
                if m.hover {
                    m.touched_ms = now;
                }
                // With the button down on the window the pointer stays the window's.
                m.hover || m.press.is_some()
            }
            InputKind::Click { x, y, .. } if on => {
                m.pointer = (x, y);
                if black {
                    m.swallow_up = Some((Key::Ok, 0, 0));
                    true
                } else if !surface_up && contains(at, x, y) {
                    m.touched_ms = now;
                    if m.expanding.is_some_and(|t| now.wrapping_sub(t) < EXPAND_HOLD_MS) {
                        m.swallow_up = Some((Key::Ok, 0, 0));
                    } else {
                        m.press = Some((x, y));
                    }
                    true
                } else {
                    false
                }
            }
            InputKind::PointerHidden => {
                m.hover = false;
                false
            }
            _ => false,
        };
        !taken
    });
    out
}

/// The mini player's clocks, once per pass of the main loop (not per drawn frame: an idle page
/// draws nothing, and the dimming must still begin). The window gives the keys back after a
/// while without one, the page's dimming eases toward [`scrim`] over `dt_ms`, and the frame's
/// opacity follows [`chrome_alpha`]. True while something is still changing (a frame is due).
pub fn tick(m: &mut Mini, now: u32, idle_ms: u32, black_after_ms: u32, dt_ms: f32) -> bool {
    if m.focused && now.wrapping_sub(m.touched_ms) > FOCUS_MS {
        m.focused = false;
        m.touched_ms = now.wrapping_sub(CHROME_MS); // the frame fades from here
    }
    let mut moving = false;
    let to = scrim(idle_ms, m.focused, black_after_ms);
    if m.scrim != to {
        m.scrim += (to - m.scrim) * (1.0 - (-dt_ms / 150.0).exp());
        // Exactly there in the end: black is asked about as 1.0.
        if (m.scrim - to).abs() < 0.01 {
            m.scrim = to;
        }
        moving = true;
    }
    let chrome = if m.focused || m.hover || m.press.is_some() { 1.0 } else { chrome_alpha(now, m.touched_ms) };
    if m.chrome != chrome {
        m.chrome = chrome;
        moving = true;
    }
    moving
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
    /// A press the mini player took (key, sym, code): its repeats and release go with it, also
    /// after the window has gone.
    pub swallow_up: Option<(Key, u32, u32)>,
    /// Where the pointer's button went down on the window, until it is let go.
    pub press: Option<(f32, f32)>,
    /// Where the pointer was last seen (a button release carries no position).
    pub pointer: (f32, f32),
    /// When the window was asked to open the player ([`EXPAND_HOLD_MS`]).
    pub expanding: Option<u32>,
    /// The opacity the window's frame is drawn at ([`tick`]).
    pub chrome: f32,
}

impl Default for Mini {
    fn default() -> Self {
        Mini {
            on: false,
            now: FULL,
            focused: false,
            hover: false,
            touched_ms: 0,
            ended_handled: false,
            scrim: 0.0,
            hinted: false,
            swallow_up: None,
            press: None,
            pointer: (0., 0.),
            expanding: None,
            chrome: 0.0,
        }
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

    const ARROW: u32 = 1 << 30;
    const AT: [f32; 4] = [1392., 762., 480., 270.];

    fn t(ms: u32) -> plx_machine::machine::Tick {
        plx_machine::machine::Tick { ms, dt_us: 16_000 }
    }
    /// A key event as the main loop builds it (`state`: 1 pressed, 0x101 repeat, 0 released).
    fn k(sym: u32, wcode: u32, state: u32) -> InputEvent<u32> {
        crate::input::key_input(sym, wcode, state, t(0))
    }
    fn up() -> Mini {
        Mini { on: true, now: AT, ..Default::default() }
    }
    /// One pass of the filter; what was left for the page (as kinds) and what was asked for.
    fn pass(m: &mut Mini, surface_up: bool, black: bool, now: u32, evs: Vec<InputEvent<u32>>) -> (usize, Vec<Do>) {
        let mut evs = evs;
        let out = filter(m, AT, surface_up, black, now, &mut evs);
        (evs.len(), out)
    }

    #[test]
    fn nothing_is_taken_when_no_mini_player_is_up() {
        let mut m = Mini::default();
        let evs = vec![k(13, 0, 1), k(13, 0, 0), k(0, 482, 1), k(0, 261, 1), k(0, 403, 1), crate::input::pointer(1500., 800., t(0)), crate::input::click(1500., 800., t(0)), crate::input::release(t(0))];
        let n = evs.len();
        assert_eq!(pass(&mut m, false, false, 0, evs), (n, vec![]));
        assert_eq!(m, Mini::default());
    }

    #[test]
    fn a_colour_button_gives_the_window_the_keys_and_takes_them_back() {
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 10, vec![k(0, 403, 1)]), (0, vec![]));
        assert!(m.focused && m.touched_ms == 10);
        assert_eq!(pass(&mut m, false, false, 20, vec![k(0, 403, 0)]), (0, vec![]));
        assert!(m.focused && m.swallow_up.is_none());
        // LG's own code for the same button.
        assert_eq!(pass(&mut m, false, false, 30, vec![k(0, 486, 1), k(0, 486, 0)]), (0, vec![]));
        assert!(!m.focused);
    }

    #[test]
    fn with_the_keys_ok_opens_the_player_once() {
        let mut m = up();
        m.focused = true;
        // The lounge sends the press and the release in one pass.
        assert_eq!(pass(&mut m, false, false, 100, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Expand]));
        assert!(!m.focused && m.swallow_up.is_none());
        // A second OK before the player's page is there: neither the window's nor the page's.
        assert_eq!(pass(&mut m, false, false, 300, vec![k(13, 0, 1)]), (0, vec![]));
        assert_eq!(pass(&mut m, false, false, 350, vec![k(13, 0, 0)]), (0, vec![]));
        // Should the page never come, the keys are the page's again.
        assert_eq!(pass(&mut m, false, false, 1000, vec![k(13, 0, 1), k(13, 0, 0)]), (2, vec![]));
    }

    #[test]
    fn the_release_of_the_back_that_closed_the_window_goes_with_it() {
        let mut m = up();
        m.focused = true;
        assert_eq!(pass(&mut m, false, false, 0, vec![k(0, 482, 1)]), (0, vec![Do::Close]));
        // The host closes it; the pairing stays.
        m.on = false;
        m.focused = false;
        assert_eq!(pass(&mut m, false, false, 5, vec![k(0, 482, 0x101), k(0, 482, 0)]), (0, vec![]));
        assert!(m.swallow_up.is_none());
        // The next BACK is the page's.
        assert_eq!(pass(&mut m, false, false, 9, vec![k(0, 482, 1), k(0, 482, 0)]), (2, vec![]));
        // In one pass: what follows the close is the page's too.
        let mut m = up();
        m.focused = true;
        assert_eq!(pass(&mut m, false, false, 0, vec![k(0, 482, 1), k(0, 482, 0), k(81 | ARROW, 0, 1)]), (1, vec![Do::Close]));
    }

    #[test]
    fn an_arrow_hands_the_keys_back_without_moving_the_page() {
        let mut m = up();
        m.focused = true;
        assert_eq!(pass(&mut m, false, false, 0, vec![k(80 | ARROW, 0, 1)]), (0, vec![]));
        assert!(!m.focused);
        assert_eq!(pass(&mut m, false, false, 5, vec![k(80 | ARROW, 0, 0x101), k(80 | ARROW, 0, 0)]), (0, vec![]));
        // The next one moves the page.
        assert_eq!(pass(&mut m, false, false, 9, vec![k(80 | ARROW, 0, 1), k(80 | ARROW, 0, 0)]), (2, vec![]));
        // Without the keys, the page's keys are the page's.
        assert_eq!(pass(&mut m, false, false, 9, vec![k(13, 0, 1), k(13, 0, 0), k(0, 482, 1), k(0, 482, 0)]), (4, vec![]));
    }

    #[test]
    fn the_media_and_stop_keys_act_without_the_keys() {
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![k(0, 261, 1), k(0, 261, 0x101), k(0, 261, 0)]), (0, vec![Do::Pause(261)]));
        // Over a card's menu the media keys still act; STOP is the menu's.
        assert_eq!(pass(&mut m, true, false, 0, vec![k(0, 72, 1), k(0, 72, 0)]), (0, vec![Do::Pause(72)]));
        assert_eq!(pass(&mut m, true, false, 0, vec![k(0, 413, 1), k(0, 413, 0)]), (2, vec![]));
        assert_eq!(pass(&mut m, false, false, 0, vec![k(0, 413, 1), k(0, 413, 0)]), (0, vec![Do::Close]));
    }

    #[test]
    fn a_click_on_the_window_opens_the_player_and_one_on_its_corner_closes_it() {
        use crate::input::{click, pointer, release};
        let mut m = up();
        // Over the window: hovered, and not the card's under it.
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(1500., 900., t(0))]), (0, vec![]));
        assert!(m.hover);
        assert_eq!(pass(&mut m, false, false, 0, vec![click(1500., 900., t(0))]), (0, vec![]));
        assert_eq!(m.press, Some((1500., 900.)));
        // The release is an OK release with no code.
        assert_eq!(pass(&mut m, false, false, 50, vec![release(t(50))]), (0, vec![Do::Expand]));
        assert!(m.press.is_none());
        // The close button: the top right corner.
        let mut m = up();
        let (x, y) = (AT[0] + AT[2] - 10., AT[1] + 10.);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0)), click(x, y, t(0)), release(t(0))]), (0, vec![Do::Close]));
        // Let go far from the press: neither (and still not the page's).
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(1500., 900., t(0)), crate::input::drag(1200., 500., t(0)), release(t(0))]), (0, vec![]));
        // Beside the window everything is the page's, the release too.
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(300., 300., t(0)), click(300., 300., t(0)), release(t(0))]), (3, vec![]));
        assert!(!m.hover);
        // Under a menu the pointer is the menu's.
        assert_eq!(pass(&mut m, true, false, 0, vec![pointer(1500., 900., t(0)), click(1500., 900., t(0)), release(t(0))]), (3, vec![]));
        assert!(!m.hover);
        // A key, or the pointer timing out, ends the hover.
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(1500., 900., t(0))]), (0, vec![]));
        assert!(m.hover);
        assert_eq!(pass(&mut m, false, false, 0, vec![k(81 | ARROW, 0, 1)]), (1, vec![]));
        assert!(!m.hover);
        m.hover = true;
        let hidden = InputEvent { at: t(0), source: plx_machine::machine::Source::Sdl, kind: InputKind::PointerHidden };
        assert_eq!(pass(&mut m, false, false, 0, vec![hidden]), (1, vec![]));
        assert!(!m.hover);
    }

    #[test]
    fn the_input_that_wakes_a_black_page_does_nothing_else() {
        let mut m = up();
        m.focused = true;
        assert_eq!(pass(&mut m, false, true, 0, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![]));
        assert!(m.focused);
        assert_eq!(pass(&mut m, false, true, 0, vec![k(0, 261, 1), k(0, 261, 0)]), (0, vec![]));
        assert_eq!(pass(&mut m, false, true, 0, vec![crate::input::click(300., 300., t(0)), crate::input::release(t(0))]), (0, vec![]));
        assert!(m.swallow_up.is_none() && m.press.is_none());
    }

    #[test]
    fn the_keys_go_back_and_the_page_dims_by_the_clock() {
        let black = 300_000;
        let mut m = up();
        m.focused = true;
        m.touched_ms = 1_000;
        // With the keys: the frame is up and the page eases to its light dimming.
        assert!(tick(&mut m, 1_016, 16, black, 16.));
        assert!(m.focused && m.chrome == 1.0 && m.scrim > 0.0 && m.scrim < 0.35);
        for i in 0..200 {
            tick(&mut m, 1_032 + i * 16, 32 + i * 16, black, 16.);
        }
        assert_eq!(m.scrim, 0.35);
        assert!(!tick(&mut m, 5_000, 4_000, black, 16.), "at rest nothing is due");
        // Six seconds without a key: the keys go back and the frame fades from there.
        assert!(tick(&mut m, 7_001, 6_001, black, 16.));
        assert!(!m.focused && m.chrome == 1.0);
        for i in 0..200 {
            tick(&mut m, 7_017 + i * 16, 6_017 + i * 16, black, 16.);
        }
        assert_eq!((m.scrim, m.chrome), (0.0, 0.0));
        assert!(!tick(&mut m, 20_000, 19_000, black, 16.));
        // Half a minute idle dims, the blank time is black, exactly.
        assert!(tick(&mut m, 31_000, 30_000, black, 16.));
        for i in 0..400 {
            tick(&mut m, 301_000 + i * 16, 300_000 + i * 16, black, 16.);
        }
        assert_eq!(m.scrim, 1.0);
        // The pointer over the window keeps the frame up.
        m.hover = true;
        tick(&mut m, 400_000, 0, black, 16.);
        assert_eq!(m.chrome, 1.0);
    }

    #[test]
    fn a_new_state_is_off_and_full_screen() {
        let m = Mini::default();
        assert!(!m.on && !m.focused && !m.hover && !m.ended_handled && !m.hinted);
        assert_eq!((m.now, m.scrim, m.swallow_up, m.touched_ms), (FULL, 0.0, None, 0));
    }
}
