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
/// The buttons fade out over this long once the window is neither focused nor under the pointer.
const ROW_FADE_MS: f32 = 200.;
/// The window gives the keys back after this long without one.
const FOCUS_MS: u32 = 6_000;
/// A window that came up with the keys (BACK left the player) gives them back sooner, unless a
/// key came meanwhile.
const FIRST_FOCUS_MS: u32 = 5_000;
/// The red dot and the progress line stay this long after the last key or pointer move, then
/// fade out; they come in over `REMIND_IN_MS`.
const REMIND_MS: u32 = 10_000;
const REMIND_FADE_MS: u32 = 600;
const REMIND_IN_MS: f32 = 200.;
/// The red dot's diameter, for each of the window's sizes, and its distance from the window's
/// top left corner.
const DOT_SIDES: [f32; 3] = [12., 14., 16.];
const DOT_INSET: f32 = 12.;
/// The progress line of a playing video is drawn anew this often while it shows.
const LINE_FRAME_MS: u32 = 1_000;
/// The side of a button on the window, for each of its sizes: fixed, so that a window easing
/// to another size does not draw its icons anew at every width on the way.
const BUTTON_SIDES: [f32; 3] = [44., 52., 64.];
/// The row of buttons stands this far above the strip along the window's bottom edge.
const BUTTON_LIFT: f32 = 4.;
/// The play/pause key's code: what the window's first button asks for.
const TOGGLE: u32 = 261;
/// The pointer's button held and moved no farther than this is a click; past it, a drag.
const CLICK_SLOP: f32 = 24.;
/// The width of the strips along the window's two inner edges (those facing the middle of the
/// screen) that a drag resizes it by.
pub const RESIZE_BAND: f32 = 28.;
/// After the window was asked to open the player, keys are held back this long at most: the
/// player's page takes a few frames to come, and a second OK must not reach the page under it.
const EXPAND_HOLD_MS: u32 = 800;
/// The player's page leaves within this long of the BACK that asked for the mini player (the
/// page transition takes a few frames; a slow frame must not turn the BACK into a Stop).
const MINIMIZE_WITHIN_MS: u32 = 1500;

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

/// The player's page goes at `now`, BACK having left it at `back_at` (none: it goes some other
/// way, as by STOP, a phone or another video). Only a BACK just pressed hands the video to the
/// mini player; a mark that outlived a BACK that led nowhere stops it like any other leaving.
pub fn leaves_minimized(back_at: Option<u32>, now: u32) -> bool {
    back_at.is_some_and(|t| now.wrapping_sub(t) < MINIMIZE_WITHIN_MS)
}

/// The window comes up with the keys (its buttons showing, BACK closing it) when the viewer's
/// BACK shrank the video into it (`by_back`): BACK, BACK leaves the video. A window that came up
/// any other way would take the keys from a viewer who did not ask for it.
pub fn starts_focused(by_back: bool) -> bool {
    by_back
}

/// The key clock the page's dimming goes by (`last_key_ms`), as the window comes up at `now`.
/// The BACK that shrank the video (`by_back`) is a key to it whoever sent it: a phone's is not
/// counted where the remote's are, and after a long watch without one the page would go black
/// under a window that has just come up (its buttons unseen, its second BACK only a waking key).
pub fn key_clock_at_start(by_back: bool, now: u32, last_key_ms: u32) -> u32 {
    if by_back { now } else { last_key_ms }
}

/// How long the window keeps the keys without one: less for the focus it came up with
/// (`first`: no key since) than for one asked for.
pub fn focus_lapse(first: bool) -> u32 {
    if first { FIRST_FOCUS_MS } else { FOCUS_MS }
}

/// What a colour button (`index`: 0 red, 1 green, 2 yellow, 3 blue) set to `mapped` does. While
/// the window is up (`on`) red is the window's whatever it is set to: it moves the keys there
/// and back, as the "mini player" action does. The others, and red without a window, do what
/// they are set to.
pub fn colour_action(on: bool, index: usize, mapped: &str) -> &str {
    if on && index == 0 { "mini player" } else { mapped }
}

/// How much the remote is in use, `idle_ms` after the last key or pointer move (1 in use, 0
/// not): the red dot and the progress line show by it, and fade ten seconds after the last one
/// (nothing stays lit over a window nobody is using).
pub fn remote_alpha(idle_ms: u32) -> f32 {
    if idle_ms <= REMIND_MS {
        1.0
    } else {
        1.0 - ((idle_ms - REMIND_MS) as f32 / REMIND_FADE_MS as f32).min(1.0)
    }
}

/// The red dot's opacity ("the red button is this window's"): with the remote in use
/// (`remind`, eased toward [`remote_alpha`]), not while the buttons show (`row`: they stand for
/// it) and not over a page dimmed to black.
pub fn dot_alpha(remind: f32, row: f32, black: bool) -> f32 {
    if black { 0.0 } else { (remind * (1.0 - row)).clamp(0.0, 1.0) }
}

/// The progress line's opacity: with the frame (`chrome`) or with the remote in use
/// (`remind`), whichever shows more; over a page dimmed to black only with the frame.
pub fn line_alpha(remind: f32, chrome: f32, black: bool) -> f32 {
    chrome.max(if black { 0.0 } else { remind }).clamp(0.0, 1.0)
}

/// The progress line (drawn at `alpha`) is due a frame: it shows, the video moves (`playing`)
/// and the last frame asked for it is `since_ms` old. Once a second, not at every pass.
pub fn line_frame_due(alpha: f32, playing: bool, since_ms: u32) -> bool {
    alpha > 0.0 && playing && since_ms >= LINE_FRAME_MS
}

/// The red dot in the window `r`: `[x, y, diameter]`, near the top left corner. Its size goes
/// by the window's size (not by its width, which eases from the full screen).
pub fn dot(r: [f32; 4]) -> [f32; 3] {
    [r[0] + DOT_INSET, r[1] + DOT_INSET, DOT_SIDES[size_for(r[2]) as usize]]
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
    /// OK on the window: the picked button is pressed ([`press`]).
    Press,
    /// An arrow on the window: the pick moves, or the keys go back ([`arrow`]).
    Arrow(Key),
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
/// presses the picked button, BACK closes the window and an arrow moves the pick or hands the
/// keys back ([`arrow`]).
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
        Key::Ok => KeyAct::Press,
        Key::Back => KeyAct::Close,
        Key::Up | Key::Down | Key::Left | Key::Right => KeyAct::Arrow(key),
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

/// The buttons on the window, in the order they stand in, left to right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Play / pause; on a video that has ended, it plays again.
    Pause,
    /// Back to the full-screen player.
    Expand,
    /// The playback ends and the window goes.
    Close,
}

pub const BUTTONS: [Button; 3] = [Button::Pause, Button::Expand, Button::Close];

/// The buttons' squares in the window `r`, in the order of [`BUTTONS`]: a row centred above the
/// bottom edge, clear of the strips a drag resizes the window by (and of the progress line).
pub fn buttons(r: [f32; 4]) -> [[f32; 4]; 3] {
    let side = BUTTON_SIDES[size_for(r[2]) as usize];
    let gap = (side / 4.).round();
    let x = r[0] + (r[2] - 3. * side - 2. * gap) / 2.;
    let y = r[1] + r[3] - RESIZE_BAND - BUTTON_LIFT - side;
    [0., 1., 2.].map(|i| [x + i * (side + gap), y, side, side])
}

/// The button of the window `r` under the point.
pub fn button_at(r: [f32; 4], x: f32, y: f32) -> Option<Button> {
    let at = buttons(r);
    BUTTONS.into_iter().zip(at).find(|(_, b)| contains(*b, x, y)).map(|(b, _)| b)
}

/// What a button does when it is pressed, by OK or by a click.
pub fn press(b: Button) -> Do {
    match b {
        Button::Pause => Do::Pause(TOGGLE),
        Button::Expand => Do::Expand,
        Button::Close => Do::Close,
    }
}

/// What an arrow does on a window that has the keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowAct {
    /// This button is the picked one now.
    Pick(Button),
    /// Nothing: the arrow points at the screen's edge the window rests at.
    Stay,
    /// The keys go back to the page.
    Unfocus,
}

/// An arrow on the window in `corner`, `pick` being its picked button. LEFT and RIGHT move the
/// pick along the row and stop at its ends. An arrow that moves nothing (those two at an end,
/// UP and DOWN always) hands the keys back when it points away from the window's corner, to
/// the page; toward the corner there is nothing, and the window keeps the keys. An arrow that
/// is no remote's key (`remote_key` false: the wheel) hands them back whichever way it points.
pub fn arrow(corner: u8, pick: Button, key: Key, remote_key: bool) -> ArrowAct {
    if !remote_key {
        return ArrowAct::Unfocus;
    }
    let i = BUTTONS.iter().position(|b| *b == pick).unwrap_or(0);
    match key {
        Key::Left if i > 0 => ArrowAct::Pick(BUTTONS[i - 1]),
        Key::Right if i + 1 < BUTTONS.len() => ArrowAct::Pick(BUTTONS[i + 1]),
        _ if toward(corner, key) => ArrowAct::Stay,
        _ => ArrowAct::Unfocus,
    }
}

/// An arrow that ran off the page's end (`stopped`, as the frame reports it) gives the window the
/// keys: it points at the window's corner, came from a remote's key (`remote_key`: the wheel and
/// the pointer resting at an edge scroll with arrows too, and scrolling to a list's end is not
/// asking for the window) and no menu or panel is open, whose arrow it would be.
pub fn arrow_focuses(m: &Mini, corner: u8, stopped: Option<Key>, remote_key: bool, surface_up: bool) -> bool {
    m.on && !m.focused && remote_key && !surface_up && stopped.is_some_and(|key| toward(corner, key))
}

/// A paused video does not keep a black page (a still picture in a corner would burn in): its
/// window closes once the page has gone black, the viewer having left it alone that long
/// (`idle_ms`). A pause that is itself the first sign of life after that time (a phone's)
/// wakes the page instead.
pub fn closes_paused(scrim: f32, idle_ms: u32, black_after_ms: u32, paused: bool) -> bool {
    paused && scrim >= 1.0 && idle_ms >= black_after_ms
}

/// The app is in front again with the window up: its video plays on when it was the app going
/// behind another one that paused it (`away_paused`) and it is still paused. A video the viewer
/// paused before leaving stays paused, and one that ended or failed meanwhile is not played.
pub fn resumes_on_return(on: bool, away_paused: bool, paused: bool) -> bool {
    on && away_paused && paused
}

/// A video whose decoder the TV took back starts again paused when it was paused then
/// (`revoked_paused`), unless that pause was only the app's own for the background under a
/// window (`on`, `away_paused`): nothing shows a paused window for what it is, so it plays.
pub fn restarts_paused(revoked_paused: bool, on: bool, away_paused: bool) -> bool {
    revoked_paused && !(on && away_paused)
}

/// How long a pause that was asked for may take to show in what the player reports (the system
/// player answers over the TV's bus); after that it is taken as not coming.
pub const PAUSE_LANDS_MS: u32 = 3000;

/// The pause sent because the app went behind another one counts as the app's own (the video
/// plays on at the return) unless it only repeats a pause of the viewer's: one asked for
/// `viewer_pause_ago` ms ago that the player has not reported yet, or the one waiting for a
/// restarted video to play (`restart_paused`).
pub fn background_pause_is_own(viewer_pause_ago: Option<u32>, restart_paused: bool) -> bool {
    !restart_paused && viewer_pause_ago.is_none_or(|ms| ms >= PAUSE_LANDS_MS)
}

/// A phone's Pause or Play is for the restart, not for a pipeline, only while the video whose
/// decoder was taken back (`pending`) is still the one the player holds (`same_video`) and
/// that playback is over (`failed`). Another video started meanwhile takes them as ever.
pub fn phone_tells_restart(pending: bool, same_video: bool, failed: bool) -> bool {
    pending && same_video && failed
}

/// A phone's Pause or Play while the video waits to start again (its decoder was taken back,
/// no pipeline is there to pause): whether the restart comes back paused. A Pause: paused. A
/// Play: under the mini player it plays; the player's page keeps the video paused as it was
/// (behind another app a Play does not last there either).
pub fn restart_paused_after(want_play: bool, on: bool, was_paused: bool) -> bool {
    if want_play { !on && was_paused } else { true }
}

/// The app came back in front while its own pause for the background was not reported yet:
/// playing the video on has to wait for that pause to land.
pub fn resumes_late(on: bool, away_paused: bool, playing: bool) -> bool {
    on && away_paused && playing
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Late {
    Wait,
    Resume,
    Drop,
}

/// What becomes of a late resume (`resumes_late`), `waited_ms` after the return: the video plays
/// on once it reports the pause; the wait is given up when the window is gone, another video
/// plays in it, the video neither plays nor is paused (ended, failed, starting again) or the
/// pause did not come in time. (The viewer's own pause and the app leaving again drop it too,
/// where they happen.)
pub fn late_resume(on: bool, same_video: bool, playing: bool, paused: bool, waited_ms: u32) -> Late {
    if !on || !same_video || waited_ms >= PAUSE_LANDS_MS || !(playing || paused) {
        Late::Drop
    } else if paused {
        Late::Resume
    } else {
        Late::Wait
    }
}

/// The picture of a video started in the window (the next one, a restart) is placed once more
/// when it first plays: the placement made right after its start comes before the pipeline has
/// loaded, and one made that early may not hold.
pub fn places_again(on: bool, fresh: bool, playing: bool) -> bool {
    on && fresh && playing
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
    /// The window's corner and size are these now (a drag). `save`: the drag is over and
    /// changed one of them, so the settings are written; a size passed through while the edge
    /// is still held is not.
    Place { corner: u8, size: u8, save: bool },
}

/// Whether the point is in the rectangle `[x, y, w, h]`.
pub fn contains(r: [f32; 4], x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}

/// The part of the window a point is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// The picture: a click opens the player, a drag moves the window.
    Body,
    /// One of the buttons ([`buttons`]): a click presses it, a drag from it moves the window
    /// like the picture.
    Button(Button),
    /// An inner edge: a drag resizes the window.
    Resize,
    Outside,
}

/// Which of the window's inner edges (`[left or right, top or bottom]`) the point is on: a
/// strip [`RESIZE_BAND`] wide along the two edges that face the middle of the screen, both
/// where they meet. The outer edges are at the screen's margin, where nothing can grow.
fn inner_edges(r: [f32; 4], corner: u8, x: f32, y: f32) -> [bool; 2] {
    let corner = corner.min(3);
    let h = if corner & 1 == 1 { x < r[0] + RESIZE_BAND } else { x >= r[0] + r[2] - RESIZE_BAND };
    let v = if corner & 2 == 2 { y < r[1] + RESIZE_BAND } else { y >= r[1] + r[3] - RESIZE_BAND };
    [h, v]
}

/// The part of the window `r`, resting in `corner`, under the point. (The buttons stand clear
/// of the inner edges' strips.)
pub fn zone(r: [f32; 4], corner: u8, x: f32, y: f32) -> Zone {
    if !contains(r, x, y) {
        Zone::Outside
    } else if let Some(b) = button_at(r, x, y) {
        Zone::Button(b)
    } else if inner_edges(r, corner, x, y) != [false, false] {
        Zone::Resize
    } else {
        Zone::Body
    }
}

/// The size (an index into [`SIZES`]) whose width is nearest to `width`.
pub fn size_for(width: f32) -> u8 {
    let mut best = 0;
    for (i, (w, _)) in SIZES.iter().enumerate() {
        if (w - width).abs() < (SIZES[best].0 - width).abs() {
            best = i;
        }
    }
    best as u8
}

/// What the held pointer asks of the window as it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pull {
    /// The window is here now (it follows the pointer).
    To([f32; 4]),
    /// The window is this size now (the host eases it there, its outer corner in place).
    Size(u8),
}

/// How a held pointer ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drop {
    /// It never left its place: a click on this part.
    Click(Zone),
    /// The window was moved: it settles in this corner.
    Moved(u8),
    /// The window was resized to this size.
    Sized(u8),
}

/// The pointer's button held on the window: from where, and what it has done since.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grab {
    /// The part of the window the button went down on.
    pub zone: Zone,
    /// Where it went down.
    start: (f32, f32),
    /// From the window's top left corner to there (the window follows the pointer by it).
    offset: (f32, f32),
    /// The window's rectangle, corner and size at that time: a resize is measured from them,
    /// and only a change from them is worth saving.
    rest: [f32; 4],
    pub corner: u8,
    pub size: u8,
    /// The inner edges held ([`inner_edges`]).
    edges: [bool; 2],
    /// The pointer went past [`CLICK_SLOP`]: a drag, also if it comes back.
    pub moved: bool,
    /// The size a resize has reached.
    sized: u8,
}

impl Grab {
    /// The button goes down at the point, on the window resting at `rect(corner, size)`; `None`
    /// beside it.
    pub fn press(corner: u8, size: u8, x: f32, y: f32) -> Option<Grab> {
        let (corner, size) = (corner.min(3), size.min(SIZES.len() as u8 - 1));
        let rest = rect(corner, size);
        let zone = zone(rest, corner, x, y);
        (zone != Zone::Outside).then(|| Grab {
            zone,
            start: (x, y),
            offset: (x - rest[0], y - rest[1]),
            rest,
            corner,
            size,
            edges: inner_edges(rest, corner, x, y),
            moved: false,
            sized: size,
        })
    }

    /// The pointer is at the point now. Nothing until it has left [`CLICK_SLOP`]; then the
    /// picture (or a button) takes the window along, kept whole on the screen, and an
    /// inner edge sets the size: the width the window would have with that edge under the
    /// pointer (the height through 16:9; the larger of the two at the inner corner), as the
    /// nearest of the three sizes.
    pub fn drag(&mut self, x: f32, y: f32) -> Option<Pull> {
        let (dx, dy) = (x - self.start.0, y - self.start.1);
        if !self.moved && dx.hypot(dy) <= CLICK_SLOP {
            return None;
        }
        self.moved = true;
        let [_, _, w, h] = self.rest;
        if self.zone != Zone::Resize {
            let nx = (x - self.offset.0).clamp(0., FULL[2] - w);
            let ny = (y - self.offset.1).clamp(0., FULL[3] - h);
            return Some(Pull::To([nx, ny, w, h]));
        }
        // Toward the middle of the screen grows it.
        let grow_x = if self.corner & 1 == 1 { -dx } else { dx };
        let grow_y = if self.corner & 2 == 2 { -dy } else { dy };
        let by_x = if self.edges[0] { w + grow_x } else { 0. };
        let by_y = if self.edges[1] { (h + grow_y) * 16. / 9. } else { 0. };
        self.sized = size_for(by_x.max(by_y));
        Some(Pull::Size(self.sized))
    }

    /// The button is let go, the window being at `now`.
    pub fn release(&self, now: [f32; 4]) -> Drop {
        if !self.moved {
            Drop::Click(self.zone)
        } else if self.zone == Zone::Resize {
            Drop::Sized(self.sized)
        } else {
            Drop::Moved(nearest_corner(now[0] + now[2] / 2., now[1] + now[3] / 2.))
        }
    }
}

/// The held pointer's end, by its release or without one (a key, the pointer timing out, a new
/// press: the window is never left where a drag had it). A moved window settles in the nearest
/// corner and a resized one keeps its size; `corner` and `size` follow. The part clicked, when
/// it was a click after all.
fn let_go(m: &mut Mini, corner: &mut u8, size: &mut u8, out: &mut Vec<Do>) -> Option<Zone> {
    let g = m.grab.take()?;
    match g.release(m.now) {
        Drop::Click(zone) => return Some(zone),
        Drop::Moved(c) => *corner = c,
        Drop::Sized(s) => *size = s,
    }
    out.push(Do::Place { corner: *corner, size: *size, save: (*corner, *size) != (g.corner, g.size) });
    m.hover = contains(rect(*corner, *size), m.pointer.0, m.pointer.1);
    None
}

/// A button is pressed, by OK or by a click: what it asks for goes to `out`, and the window's
/// own state follows (opening the player gives the keys back and holds the next ones; a close
/// makes the rest of the pass the page's). Play / pause leaves the window as it is.
fn pressed(m: &mut Mini, b: Button, now: u32, out: &mut Vec<Do>, on: &mut bool) {
    match b {
        Button::Pause => {}
        Button::Expand => {
            m.focused = false;
            m.expanding = Some(now);
        }
        Button::Close => *on = false,
    }
    m.touched_ms = now;
    out.push(press(b));
}

/// Takes the mini player's keys and pointer events out of one pass's `inputs`, before the page
/// sees them, and returns what they ask for. `corner`, `size`: where the window rests
/// ([`rect`]); `surface_up`: a menu or panel is open over the page; `black`: the page was dimmed to black
/// (the input that wakes it does nothing else, as with the idle blank).
///
/// A press taken here takes its repeats and its release with it, also when the window is gone
/// by then (the release of the BACK that closed it must not reach the page). The pointer over
/// the window is the window's: a card under it is neither hovered nor clicked. A click on one
/// of the window's buttons presses it and one elsewhere on it opens the player; held and moved,
/// the pointer takes the window to another corner, or by an inner edge to another size ([`Grab`]).
pub fn filter(m: &mut Mini, corner: u8, size: u8, surface_up: bool, black: bool, now: u32, inputs: &mut Vec<InputEvent<u32>>) -> Vec<Do> {
    let mut out = Vec::new();
    if !m.on && m.swallow_up.is_none() && m.grab.is_none() {
        return out;
    }
    // A drag in this pass changes them for the events after it.
    let (mut corner, mut size) = (corner, size);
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
                    if m.grab.is_none() {
                        return true;
                    }
                    if !on {
                        m.grab = None; // the window went while the button was held
                        return false;
                    }
                    match let_go(m, &mut corner, &mut size, &mut out) {
                        Some(Zone::Button(b)) => pressed(m, b, now, &mut out, &mut on),
                        Some(_) => pressed(m, Button::Expand, now, &mut out, &mut on),
                        None => {}
                    }
                    return false;
                }
                if !on {
                    return true;
                }
                // A key while the pointer drags the window: the drag ends where it is. (A press
                // that has not moved stays: its release is still a click.)
                if down && m.grab.is_some_and(|g| g.moved) {
                    let_go(m, &mut corner, &mut size, &mut out);
                }
                m.hover = false; // a key puts the pointer away
                if down {
                    m.first = false; // the keys are in use: the usual lapse from here
                }
                let held = m.expanding.is_some_and(|t| now.wrapping_sub(t) < EXPAND_HOLD_MS);
                let act = if down && (black || held) { KeyAct::Swallow } else { key(true, m.focused, surface_up, k, wcode, down) };
                match act {
                    KeyAct::Pass => return true,
                    KeyAct::Swallow => {}
                    KeyAct::Focus => m.focus(now),
                    KeyAct::Unfocus => m.focused = false,
                    KeyAct::Press => {
                        let pick = m.pick;
                        pressed(m, pick, now, &mut out, &mut on);
                    }
                    KeyAct::Arrow(k) => match arrow(corner, m.pick, k, sym != 0 || wcode != 0) {
                        ArrowAct::Pick(b) => m.pick = b,
                        ArrowAct::Stay => {}
                        ArrowAct::Unfocus => m.focused = false,
                    },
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
                match m.grab.as_mut() {
                    // With the button down on the window the pointer stays the window's.
                    Some(g) => {
                        match g.drag(x, y) {
                            Some(Pull::To(r)) => m.now = r,
                            Some(Pull::Size(s)) if s != size => {
                                size = s;
                                out.push(Do::Place { corner, size, save: false });
                            }
                            _ => {}
                        }
                        m.touched_ms = now;
                        true
                    }
                    None => {
                        m.hover = !surface_up && contains(rect(corner, size), x, y);
                        if m.hover {
                            m.touched_ms = now;
                            // The button under the pointer is the picked one.
                            if let Some(b) = button_at(rect(corner, size), x, y) {
                                m.pick = b;
                            }
                        }
                        m.hover
                    }
                }
            }
            InputKind::Click { x, y, .. } if on => {
                m.pointer = (x, y);
                // A button held before and never seen let go.
                let_go(m, &mut corner, &mut size, &mut out);
                if black {
                    m.swallow_up = Some((Key::Ok, 0, 0));
                    true
                } else if !surface_up && contains(rect(corner, size), x, y) {
                    m.touched_ms = now;
                    if m.expanding.is_some_and(|t| now.wrapping_sub(t) < EXPAND_HOLD_MS) {
                        m.swallow_up = Some((Key::Ok, 0, 0));
                    } else {
                        m.grab = Grab::press(corner, size, x, y);
                    }
                    true
                } else {
                    false
                }
            }
            InputKind::PointerHidden => {
                if on {
                    let_go(m, &mut corner, &mut size, &mut out);
                }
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
/// while without one ([`focus_lapse`]), the page's dimming eases toward [`scrim`] over `dt_ms`,
/// and the frame's opacity follows [`chrome_alpha`]; the buttons come at once and fade when the
/// window is let alone ([`Mini::in_use`]); the red dot and the progress line follow the remote's
/// use ([`remote_alpha`]). True while something is still changing (a frame is due), the pass
/// that takes the last of it away included.
pub fn tick(m: &mut Mini, now: u32, idle_ms: u32, black_after_ms: u32, dt_ms: f32) -> bool {
    if m.focused && now.wrapping_sub(m.touched_ms) > focus_lapse(m.first) {
        m.focused = false;
        m.first = false;
        m.touched_ms = now.wrapping_sub(CHROME_MS); // the frame fades from here
    }
    // The button held on the window without a move, and no pointer event since: its release
    // was lost (the app went behind another one meanwhile), and the frame must not stay lit
    // for it. A release that comes after all is the page's, which makes nothing of it.
    if m.grab.is_some_and(|g| !g.moved) && now.wrapping_sub(m.touched_ms) > CHROME_MS {
        m.grab = None;
        m.hover = false;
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
    let chrome = if m.focused || m.hover || m.grab.is_some() { 1.0 } else { chrome_alpha(now, m.touched_ms) };
    if m.chrome != chrome {
        m.chrome = chrome;
        moving = true;
    }
    let row = if m.in_use() { 1.0 } else { 0.0 };
    if m.row != row {
        m.row = if row > m.row { row } else { m.row - (dt_ms / ROW_FADE_MS).min(m.row) };
        moving = true;
    }
    // In over a few frames; out by the clock's own ramp.
    let remind = remote_alpha(idle_ms);
    if m.remind != remind {
        m.remind = if remind > m.remind { (m.remind + dt_ms / REMIND_IN_MS).min(remind) } else { remind };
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
    /// The window has the keys because it came up with them ([`starts_focused`]) and no key
    /// came since: it gives them back sooner ([`focus_lapse`]).
    pub first: bool,
    /// How much the remote is in use (eased toward [`remote_alpha`] by [`tick`]): the red dot
    /// and the progress line are drawn by it ([`dot_alpha`], [`line_alpha`]).
    pub remind: f32,
    /// When a frame was last asked for the progress line ([`line_frame_due`]).
    pub line_at: u32,
    /// A press the mini player took (key, sym, code): its repeats and release go with it, also
    /// after the window has gone.
    pub swallow_up: Option<(Key, u32, u32)>,
    /// The pointer's button held on the window, until it is let go.
    pub grab: Option<Grab>,
    /// Where the pointer was last seen (a button release carries no position).
    pub pointer: (f32, f32),
    /// When the window was asked to open the player ([`EXPAND_HOLD_MS`]).
    pub expanding: Option<u32>,
    /// The opacity the window's frame is drawn at ([`tick`]).
    pub chrome: f32,
    /// The button OK presses; the one under the pointer when it is over one.
    pub pick: Button,
    /// How much of the buttons shows (1 while the window is in use, then faded out; [`tick`]).
    /// They are drawn at this times `chrome`.
    pub row: f32,
    /// The video was paused or ended when the host last looked: the play / pause button and the
    /// pause bars follow it, so a change of it is worth a frame.
    pub halted: bool,
}

impl Mini {
    /// The page under the window is dimmed to black: the input that wakes it does nothing else.
    pub fn black(&self) -> bool {
        self.on && self.scrim >= 1.0
    }

    /// The window takes the keys; OK is on play / pause first.
    pub fn focus(&mut self, now: u32) {
        self.focused = true;
        self.first = false;
        self.pick = Button::Pause;
        self.touched_ms = now;
    }

    /// The window comes up with the keys ([`starts_focused`]): as [`Mini::focus`], given back
    /// sooner while no key comes.
    pub fn focus_first(&mut self, now: u32) {
        self.focus(now);
        self.first = true;
    }

    /// The app goes behind another one: the keys go back to the page, however the window got
    /// them. Its clocks stand still there ([`tick`] is not run), so the time to give them back
    /// would never come, and a window still holding them at the return would take the viewer's
    /// first BACK for a close.
    pub fn goes_behind(&mut self) {
        self.focused = false;
        self.first = false;
    }

    /// The window has the keys or the pointer: its buttons show. Never otherwise (nothing
    /// stays lit over a window nobody is using).
    pub fn in_use(&self) -> bool {
        self.focused || self.hover || self.grab.is_some()
    }

    /// The button drawn as the picked one, the window resting at `rest`: the one under the
    /// pointer while the pointer is on the window (none beside the buttons, or once it drags the
    /// window), else the keys' pick while the window has them.
    pub fn lit(&self, rest: [f32; 4]) -> Option<Button> {
        match self.grab {
            Some(Grab { zone: Zone::Button(b), moved: false, .. }) => Some(b),
            Some(_) => None,
            None if self.hover => button_at(rest, self.pointer.0, self.pointer.1),
            None => self.focused.then_some(self.pick),
        }
    }

    /// The pointer is taking the window along: it is where the pointer has it, not easing
    /// toward its corner.
    pub fn carried(&self) -> bool {
        self.grab.is_some_and(|g| g.moved && g.zone != Zone::Resize)
    }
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
            first: false,
            remind: 0.0,
            line_at: 0,
            swallow_up: None,
            grab: None,
            pointer: (0., 0.),
            expanding: None,
            chrome: 0.0,
            pick: Button::Pause,
            row: 0.0,
            halted: false,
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
    fn with_the_keys_ok_presses_back_closes_and_an_arrow_is_the_windows() {
        assert_eq!(key(true, true, false, Key::Ok, 0, true), KeyAct::Press);
        assert_eq!(key(true, true, false, Key::Back, 0, true), KeyAct::Close);
        assert_eq!(key(true, true, false, Key::Back, 482, true), KeyAct::Close);
        for k in ARROWS {
            assert_eq!(key(true, true, false, k, 0, true), KeyAct::Arrow(k), "{k:?}");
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
    /// The middle of a rectangle.
    fn mid(r: [f32; 4]) -> (f32, f32) {
        (r[0] + r[2] / 2., r[1] + r[3] / 2.)
    }
    /// One pass of the filter; what was left for the page (as kinds) and what was asked for.
    fn pass(m: &mut Mini, surface_up: bool, black: bool, now: u32, evs: Vec<InputEvent<u32>>) -> (usize, Vec<Do>) {
        let mut evs = evs;
        let out = filter(m, 3, 1, surface_up, black, now, &mut evs);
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
    fn ok_on_the_full_screen_button_opens_the_player_once() {
        let mut m = up();
        m.focused = true;
        m.pick = Button::Expand;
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
    fn a_click_on_the_window_opens_the_player_and_one_on_its_close_button_closes_it() {
        use crate::input::{click, pointer, release};
        let mut m = up();
        // Over the window: hovered, and not the card's under it.
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(1500., 900., t(0))]), (0, vec![]));
        assert!(m.hover);
        assert_eq!(pass(&mut m, false, false, 0, vec![click(1500., 900., t(0))]), (0, vec![]));
        assert_eq!(m.grab.map(|g| g.zone), Some(Zone::Body));
        // The release is an OK release with no code.
        assert_eq!(pass(&mut m, false, false, 50, vec![release(t(50))]), (0, vec![Do::Expand]));
        assert!(m.grab.is_none());
        // The close button: the last of the row.
        let mut m = up();
        let (x, y) = mid(buttons(AT)[2]);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0)), click(x, y, t(0)), release(t(0))]), (0, vec![Do::Close]));
        // Let go far from the press: neither (and still not the page's); the window went along.
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(1500., 900., t(0)), crate::input::drag(1200., 500., t(0)), release(t(0))]), (0, vec![Do::Place { corner: 1, size: 1, save: true }]));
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
    fn every_corners_window_has_two_inner_edges() {
        for size in 0..3u8 {
            for corner in 0..4u8 {
                let r = rect(corner, size);
                let [x, y, w, h] = r;
                let (mx, my) = (x + w / 2., y + h / 2.);
                let why = format!("corner {corner} size {size}");
                assert_eq!(zone(r, corner, mx, my), Zone::Body, "{why}");
                // The outer corner is the picture's (the close button that was there is gone).
                let (ox, oy) = (if corner & 1 == 1 { x + w - 5. } else { x + 5. }, if corner & 2 == 2 { y + h - 5. } else { y + 5. });
                assert_eq!(zone(r, corner, ox, oy), Zone::Body, "{why}");
                assert_eq!(zone(r, corner, x - 1., my), Zone::Outside, "{why}");
                assert_eq!(zone(r, corner, mx, y + h), Zone::Outside, "{why}");
                // The edges facing the middle of the screen resize; the outer ones are the picture.
                let (left, right) = (zone(r, corner, x + 5., y + h * 0.6), zone(r, corner, x + w - 5., y + h * 0.6));
                let (top, bottom) = (zone(r, corner, x + w * 0.4, y + 5.), zone(r, corner, x + w * 0.4, y + h - 5.));
                let inner = |is: bool| if is { Zone::Resize } else { Zone::Body };
                assert_eq!((left, right), (inner(corner & 1 == 1), inner(corner & 1 == 0)), "{why}");
                assert_eq!((top, bottom), (inner(corner & 2 == 2), inner(corner & 2 == 0)), "{why}");
                // Just inside the strip's width, and just past it.
                let edge_x = if corner & 1 == 1 { x + RESIZE_BAND - 1. } else { x + w - RESIZE_BAND };
                let past_x = if corner & 1 == 1 { x + RESIZE_BAND } else { x + w - RESIZE_BAND - 1. };
                assert_eq!((zone(r, corner, edge_x, my), zone(r, corner, past_x, my)), (Zone::Resize, Zone::Body), "{why}");
            }
        }
        // The inner corner resizes, in every corner.
        for (corner, (cx, cy)) in [(0u8, (1., 1.)), (1, (0., 1.)), (2, (1., 0.)), (3, (0., 0.))] {
            let [x, y, w, h] = rect(corner, 1);
            assert_eq!(zone(rect(corner, 1), corner, x + (w - 6.) * cx + 3., y + (h - 6.) * cy + 3.), Zone::Resize, "corner {corner}");
        }
    }

    #[test]
    fn a_width_is_the_nearest_of_the_three_sizes() {
        assert_eq!((size_for(0.), size_for(384.), size_for(431.)), (0, 0, 0));
        assert_eq!((size_for(433.), size_for(480.), size_for(559.)), (1, 1, 1));
        assert_eq!((size_for(561.), size_for(640.), size_for(5000.)), (2, 2, 2));
    }

    #[test]
    fn the_pointer_held_within_24_px_is_a_click_and_past_it_a_drag_for_good() {
        let mut g = Grab::press(3, 1, 1600., 900.).unwrap();
        assert_eq!(g.drag(1600., 924.), None);
        assert_eq!(g.drag(1584., 884.), None, "the distance, not each axis");
        assert_eq!(g.zone, Zone::Body);
        assert_eq!(g.release(AT), Drop::Click(Zone::Body));
        assert!(g.drag(1600., 925.).is_some());
        // Back where it began: still a drag.
        assert_eq!(g.drag(1600., 900.), Some(Pull::To(AT)));
        assert_eq!(g.release(AT), Drop::Moved(3));
        assert!(Grab::press(3, 1, 300., 300.).is_none(), "beside the window");
        // From a button a click presses it and a drag moves the window.
        let (x, y) = mid(buttons(AT)[2]);
        let mut g = Grab::press(3, 1, x, y).unwrap();
        assert_eq!(g.release(AT), Drop::Click(Zone::Button(Button::Close)));
        assert!(matches!(g.drag(1000., 500.), Some(Pull::To(_))));
    }

    #[test]
    fn a_dragged_window_follows_the_pointer_and_stays_on_the_screen() {
        let mut g = Grab::press(3, 1, 1600., 900.).unwrap();
        // The point of the picture that was pressed stays under the pointer.
        assert_eq!(g.drag(1000., 500.), Some(Pull::To([1000. - 208., 500. - 138., 480., 270.])));
        assert_eq!(g.drag(-50., -50.), Some(Pull::To([0., 0., 480., 270.])));
        assert_eq!(g.drag(5000., 5000.), Some(Pull::To([1440., 810., 480., 270.])));
    }

    #[test]
    fn a_moved_window_settles_in_the_nearest_corner() {
        use crate::input::{click, drag, release};
        for (to, corner) in [((400., 300.), 0u8), ((1500., 300.), 1), ((400., 800.), 2), ((1200., 800.), 3)] {
            let mut m = up();
            assert_eq!(pass(&mut m, false, false, 0, vec![click(1600., 900., t(0))]), (0, vec![]));
            assert_eq!(pass(&mut m, false, false, 10, vec![drag(to.0, to.1, t(10))]), (0, vec![]));
            assert!(m.carried() && m.now != AT, "corner {corner}");
            // Saved only when the corner is another one.
            assert_eq!(pass(&mut m, false, false, 20, vec![release(t(20))]), (0, vec![Do::Place { corner, size: 1, save: corner != 3 }]));
            assert!(m.grab.is_none() && !m.carried());
        }
        // The hover follows the window: the pointer is over its new place or not.
        let mut m = up();
        pass(&mut m, false, false, 0, vec![click(1600., 900., t(0)), drag(300., 200., t(0)), release(t(0))]);
        assert!(m.hover);
        let mut m = up();
        pass(&mut m, false, false, 0, vec![click(1600., 900., t(0)), drag(900., 500., t(0)), release(t(0))]);
        assert!(!m.hover);
    }

    #[test]
    fn an_inner_edge_dragged_picks_one_of_the_three_sizes() {
        use crate::input::{click, drag, release};
        let place = |size, save| Do::Place { corner: 3, size, save };
        // Bottom right, medium: the left edge. 48 px to the middle of the screen is nearer large.
        let (x, y) = (AT[0] + 10., AT[1] + 150.);
        let mut m = up();
        // One pass, the size following each `Place` as the main loop's setting does.
        let mut size = 1;
        let mut step = |m: &mut Mini, evs: Vec<InputEvent<u32>>| {
            let mut evs = evs;
            let out = filter(m, 3, size, false, false, 0, &mut evs);
            assert!(evs.is_empty());
            for d in &out {
                if let Do::Place { size: s, .. } = d {
                    size = *s;
                }
            }
            out
        };
        assert_eq!(step(&mut m, vec![click(x, y, t(0))]), vec![]);
        assert_eq!(m.grab.map(|g| g.zone), Some(Zone::Resize));
        assert_eq!(step(&mut m, vec![drag(x - 79., y, t(0))]), vec![]);
        assert!(!m.carried() && m.now == AT, "the host eases a resize, the pointer does not carry it");
        // Each size once as it is passed, not saved while the edge is held.
        assert_eq!(step(&mut m, vec![drag(x - 81., y, t(0)), drag(x - 300., y, t(0))]), vec![place(2, false)]);
        assert_eq!(step(&mut m, vec![drag(x + 47., y, t(0))]), vec![place(1, false)]);
        assert_eq!(step(&mut m, vec![drag(x + 49., y, t(0))]), vec![place(0, false)]);
        assert_eq!(step(&mut m, vec![release(t(0))]), vec![place(0, true)]);
        // Back at the size it had: nothing to save. (The caller's size follows each `Place`.)
        let mut m = up();
        let mut evs = vec![click(x, y, t(0)), drag(x - 200., y, t(0)), drag(x - 30., y, t(0)), release(t(0))];
        assert_eq!(filter(&mut m, 3, 1, false, false, 0, &mut evs), vec![place(2, false), place(1, false), place(1, false)]);
        // The top edge: the height through 16:9 (27 px of height are 48 px of width).
        let (x, y) = (AT[0] + 200., AT[1] + 10.);
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(x, y, t(0)), drag(x + 500., y - 44., t(0))]), (0, vec![]));
        assert_eq!(pass(&mut m, false, false, 0, vec![drag(x + 500., y - 46., t(0))]), (0, vec![place(2, false)]));
        // The inner corner: the larger of the two.
        let (x, y) = (AT[0] + 10., AT[1] + 10.);
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(x, y, t(0)), drag(x + 200., y - 46., t(0))]), (0, vec![place(2, false)]));
        // Top left, small: the right edge grows to the right.
        let [x, y, w, _] = rect(0, 0);
        let mut m = Mini { on: true, now: rect(0, 0), ..Default::default() };
        let mut evs = vec![click(x + w - 5., y + 100., t(0)), drag(x + w + 60., y + 100., t(0)), release(t(0))];
        assert_eq!(filter(&mut m, 0, 0, false, false, 0, &mut evs), vec![Do::Place { corner: 0, size: 1, save: false }, Do::Place { corner: 0, size: 1, save: true }]);
        assert!(evs.is_empty());
    }

    #[test]
    fn a_drag_that_is_never_let_go_still_ends() {
        use crate::input::{click, drag, release};
        let held = || {
            let mut m = up();
            pass(&mut m, false, false, 0, vec![click(1600., 900., t(0)), drag(400., 300., t(0))]);
            assert!(m.carried());
            m
        };
        // A key: the window settles, and the key is the page's.
        let mut m = held();
        assert_eq!(pass(&mut m, false, false, 0, vec![k(81 | ARROW, 0, 1)]), (1, vec![Do::Place { corner: 0, size: 1, save: true }]));
        assert!(m.grab.is_none() && !m.hover);
        // The pointer timing out.
        let mut m = held();
        let hidden = InputEvent { at: t(0), source: plx_machine::machine::Source::Sdl, kind: InputKind::PointerHidden };
        assert_eq!(pass(&mut m, false, false, 0, vec![hidden]), (1, vec![Do::Place { corner: 0, size: 1, save: true }]));
        assert!(m.grab.is_none() && !m.hover);
        // A new press beside the window: that click and its release are the page's.
        let mut m = held();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(900., 500., t(0)), release(t(0))]), (2, vec![Do::Place { corner: 0, size: 1, save: true }]));
        // The window went meanwhile (its video ended): the release goes with the press.
        let mut m = held();
        m.on = false;
        assert_eq!(pass(&mut m, false, false, 0, vec![release(t(0))]), (0, vec![]));
        assert!(m.grab.is_none());
        // A press that has not moved is still a click after a key; never let go, the next
        // press takes its place.
        let mut m = up();
        pass(&mut m, false, false, 0, vec![click(1600., 900., t(0))]);
        assert_eq!(pass(&mut m, false, false, 0, vec![k(81 | ARROW, 0, 1)]), (1, vec![]));
        assert_eq!(pass(&mut m, false, false, 0, vec![click(900., 500., t(0)), release(t(0))]), (2, vec![]));
        assert!(m.grab.is_none());
        let mut m = up();
        assert_eq!(pass(&mut m, false, false, 0, vec![click(1600., 900., t(0)), k(81 | ARROW, 0, 1), release(t(0))]), (1, vec![Do::Expand]));
    }

    #[test]
    fn the_input_that_wakes_a_black_page_does_nothing_else() {
        let mut m = up();
        m.focused = true;
        assert_eq!(pass(&mut m, false, true, 0, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![]));
        assert!(m.focused);
        assert_eq!(pass(&mut m, false, true, 0, vec![k(0, 261, 1), k(0, 261, 0)]), (0, vec![]));
        assert_eq!(pass(&mut m, false, true, 0, vec![crate::input::click(300., 300., t(0)), crate::input::release(t(0))]), (0, vec![]));
        assert!(m.swallow_up.is_none() && m.grab.is_none());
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
        // The red dot and the line go ten seconds after the last key; then nothing is due.
        assert!(tick(&mut m, 20_000, 19_000, black, 16.));
        assert!(!tick(&mut m, 20_016, 19_016, black, 16.));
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
    fn a_press_whose_release_never_comes_does_not_keep_the_frame_lit() {
        let (corner, size) = (3, 1);
        let [x, y, w, h] = rect(corner, size);
        let mut m = up();
        let mut evs = vec![crate::input::pointer(x + w / 2., y + h / 2., t(1000)), crate::input::click(x + w / 2., y + h / 2., t(1000))];
        filter(&mut m, corner, size, false, false, 1000, &mut evs);
        assert!(m.hover && m.grab.is_some_and(|g| !g.moved));
        tick(&mut m, 2000, 1000, 300_000, 16.0);
        assert!(m.grab.is_some() && m.chrome == 1.0, "held: the frame shows");
        // No release, no move: the press lapses and the frame fades as after any other use.
        tick(&mut m, 1000 + CHROME_MS + 1, CHROME_MS + 1, 300_000, 16.0);
        assert!(m.grab.is_none() && !m.hover);
        tick(&mut m, 1000 + CHROME_MS + CHROME_FADE_MS, CHROME_MS + CHROME_FADE_MS, 300_000, 16.0);
        assert_eq!(m.chrome, 0.0);
        // The next click on the window is a click again: nothing of the lost one is left.
        let mut evs = vec![crate::input::click(x + w / 2., y + h / 2., t(9000)), crate::input::release(t(9050))];
        assert_eq!(filter(&mut m, corner, size, false, false, 9000, &mut evs), vec![Do::Expand]);
        assert!(evs.is_empty());
        // A window being dragged is not let go by the clock.
        let mut m = up();
        let mut evs = vec![crate::input::click(x + w / 2., y + h / 2., t(1000)), crate::input::drag(x - 200., y - 200., t(1010))];
        filter(&mut m, corner, size, false, false, 1000, &mut evs);
        tick(&mut m, 1000 + 2 * CHROME_MS, 2 * CHROME_MS, 300_000, 16.0);
        assert!(m.carried() && m.chrome == 1.0);
    }

    #[test]
    fn only_a_back_just_pressed_leaves_the_player_minimised() {
        assert!(leaves_minimized(Some(1000), 1000), "the lounge sends BACK down and up in one batch");
        assert!(leaves_minimized(Some(1000), 1000 + MINIMIZE_WITHIN_MS - 1), "a slow page transition");
        assert!(!leaves_minimized(Some(1000), 1000 + MINIMIZE_WITHIN_MS), "a BACK that led nowhere, long ago");
        assert!(!leaves_minimized(None, 1000), "STOP, a phone's stop, another video: it stops");
        assert!(leaves_minimized(Some(u32::MAX - 10), 20), "the clock wrapping round");
    }

    #[test]
    fn an_arrow_off_the_pages_end_reaches_the_window_only_from_a_remote_and_toward_it() {
        let m = up();
        assert!(arrow_focuses(&m, 3, Some(Key::Down), true, false));
        assert!(arrow_focuses(&m, 3, Some(Key::Right), true, false));
        assert!(!arrow_focuses(&m, 3, Some(Key::Up), true, false), "away from the window");
        assert!(!arrow_focuses(&m, 3, None, true, false), "the arrow moved the focus");
        assert!(!arrow_focuses(&m, 3, Some(Key::Down), false, false), "the wheel scrolled to the list's end");
        assert!(!arrow_focuses(&m, 3, Some(Key::Down), true, true), "a menu's arrow");
        assert!(!arrow_focuses(&Mini { focused: true, ..up() }, 3, Some(Key::Down), true, false), "it has the keys already");
        assert!(!arrow_focuses(&Mini::default(), 3, Some(Key::Down), true, false), "no window");
    }

    #[test]
    fn a_paused_window_closes_on_a_page_left_alone_until_black() {
        assert!(closes_paused(1.0, 300_000, 300_000, true));
        assert!(!closes_paused(1.0, 300_000, 300_000, false), "a playing video stays over the black page");
        assert!(!closes_paused(0.55, 299_000, 300_000, true), "only dimmed yet");
        assert!(!closes_paused(0.99, 300_000, 300_000, true), "still fading to black");
        // Paused from a phone on a black page: that is the viewer back, and the page wakes.
        assert!(!closes_paused(1.0, 0, 300_000, true));
        assert!(Mini { scrim: 1.0, ..up() }.black());
        assert!(!Mini { scrim: 0.55, ..up() }.black());
        assert!(!Mini { scrim: 1.0, ..Mini::default() }.black(), "no window, nothing to wake");
    }

    #[test]
    fn back_in_front_only_the_apps_own_pause_is_undone() {
        assert!(resumes_on_return(true, true, true));
        assert!(!resumes_on_return(true, false, true), "the viewer paused it before leaving");
        assert!(!resumes_on_return(true, true, false), "ended, failed or starting again: nothing to play on");
        assert!(!resumes_on_return(false, true, true), "the player's page keeps its video paused");
        // The decoder taken back meanwhile: the same answer for the restart.
        assert!(!restarts_paused(true, true, true), "paused by the app under a window: it plays");
        assert!(restarts_paused(true, true, false), "paused by the viewer: paused again");
        assert!(restarts_paused(true, false, true), "the player's page finds it paused, as before");
        assert!(restarts_paused(true, false, false));
        for on in [false, true] {
            for away in [false, true] {
                assert!(!restarts_paused(false, on, away), "it was playing");
            }
        }
    }

    #[test]
    fn a_pause_of_the_viewers_is_not_taken_for_the_apps_own() {
        // Behind another app, the video still reported as playing is paused: the app's own pause.
        assert!(background_pause_is_own(None, false));
        // The viewer paused just before leaving and the player has not said so yet.
        assert!(!background_pause_is_own(Some(0), false));
        assert!(!background_pause_is_own(Some(PAUSE_LANDS_MS - 1), false));
        // That pause never landed: the video plays, and the pause that stops it is the app's.
        assert!(background_pause_is_own(Some(PAUSE_LANDS_MS), false));
        // A restarted video about to be paused again as the viewer left it.
        assert!(!background_pause_is_own(None, true));
        assert!(!background_pause_is_own(Some(PAUSE_LANDS_MS), true));
        // A phone's Pause and Play on a video waiting to start again.
        assert!(phone_tells_restart(true, true, true));
        assert!(!phone_tells_restart(true, false, false), "another video is playing: the phone's pause reaches it");
        assert!(!phone_tells_restart(true, false, true));
        assert!(!phone_tells_restart(true, true, false), "started again already: it has a pipeline");
        assert!(!phone_tells_restart(false, true, true), "a plain error: nothing waits");
        for on in [false, true] {
            for was in [false, true] {
                assert!(restart_paused_after(false, on, was), "Pause: it comes back paused");
            }
        }
        assert!(!restart_paused_after(true, true, true), "Play under the window: it plays");
        assert!(!restart_paused_after(true, true, false));
        assert!(restart_paused_after(true, false, true), "the player's page finds it paused, as before");
        assert!(!restart_paused_after(true, false, false));
    }

    #[test]
    fn back_in_front_before_the_pause_landed_the_video_plays_on_after_it() {
        assert!(resumes_late(true, true, true));
        assert!(!resumes_late(true, false, true), "it just plays");
        assert!(!resumes_late(true, true, false), "paused already (played on at once), or nothing to play");
        assert!(!resumes_late(false, true, true), "the player's page keeps its video paused");
        // Still reported as playing: wait. Paused: play on.
        assert_eq!(late_resume(true, true, true, false, 0), Late::Wait);
        assert_eq!(late_resume(true, true, true, false, PAUSE_LANDS_MS - 1), Late::Wait);
        assert_eq!(late_resume(true, true, false, true, 40), Late::Resume);
        // Given up: too late (a pause now is someone's new one), the window closed, another
        // video, or one that ended or failed meanwhile.
        assert_eq!(late_resume(true, true, true, false, PAUSE_LANDS_MS), Late::Drop);
        assert_eq!(late_resume(true, true, false, true, PAUSE_LANDS_MS), Late::Drop);
        assert_eq!(late_resume(false, true, false, true, 40), Late::Drop);
        assert_eq!(late_resume(true, false, false, true, 40), Late::Drop);
        assert_eq!(late_resume(true, true, false, false, 40), Late::Drop);
    }

    #[test]
    fn a_video_started_in_the_window_is_placed_again_when_it_plays() {
        assert!(places_again(true, true, true));
        assert!(!places_again(true, true, false), "still loading");
        assert!(!places_again(true, false, true), "placed already: once per start");
        assert!(!places_again(false, true, true), "full screen: the player's page places it");
    }

    #[test]
    fn the_buttons_fit_every_window_clear_of_each_other_and_of_the_edges() {
        for corner in 0..4u8 {
            for size in 0..3u8 {
                let r = rect(corner, size);
                let at = buttons(r);
                let why = format!("corner {corner} size {size}");
                for (i, b) in at.iter().enumerate() {
                    let [bx, by, bw, bh] = *b;
                    assert!(bw >= 40. && bw == bh, "{why}: a square the pointer can hit");
                    // Inside the window, and off every edge by the resize strip's width: no
                    // inner edge's strip in any corner, nor the progress line, is under one.
                    assert!(bx >= r[0] + RESIZE_BAND && bx + bw <= r[0] + r[2] - RESIZE_BAND, "{why}");
                    assert!(by >= r[1] + RESIZE_BAND && by + bh <= r[1] + r[3] - RESIZE_BAND, "{why}");
                    // In the lower half, under where the pause bars are drawn.
                    assert!(by > r[1] + r[3] * 0.62, "{why}");
                    if i > 0 {
                        assert!(bx >= at[i - 1][0] + at[i - 1][2] + 8., "{why}: apart from the one before");
                        assert_eq!(by, at[i - 1][1], "{why}: one row");
                    }
                    let (x, y) = mid(*b);
                    assert_eq!(button_at(r, x, y), Some(BUTTONS[i]), "{why}");
                    assert_eq!(zone(r, corner, x, y), Zone::Button(BUTTONS[i]), "{why}");
                    for (x, y) in [(bx, by), (bx + bw - 1., by), (bx, by + bh - 1.), (bx + bw - 1., by + bh - 1.)] {
                        assert_eq!(zone(r, corner, x, y), Zone::Button(BUTTONS[i]), "{why}: its corners too");
                    }
                }
                // The row is centred.
                assert!(((at[0][0] - r[0]) - (r[0] + r[2] - at[2][0] - at[2][2])).abs() < 0.01, "{why}");
                // Between two buttons, and beside the row: the picture.
                assert_eq!(button_at(r, at[0][0] + at[0][2] + 2., at[0][1] + 5.), None, "{why}");
                assert_eq!(zone(r, corner, at[0][0] - 2., at[0][1] + 5.), Zone::Body, "{why}");
            }
        }
        // A window still shrinking from the full screen: the largest buttons, no larger.
        assert_eq!(buttons(FULL)[0][2], buttons(rect(3, 2))[0][2]);
        assert_eq!(BUTTONS, [Button::Pause, Button::Expand, Button::Close]);
    }

    #[test]
    fn each_button_asks_for_its_own_action() {
        assert_eq!(press(Button::Pause), Do::Pause(261), "the play/pause toggle");
        assert_eq!(press(Button::Expand), Do::Expand);
        assert_eq!(press(Button::Close), Do::Close);
    }

    #[test]
    fn left_and_right_move_the_pick_and_stop_at_the_rows_ends() {
        use ArrowAct::*;
        for corner in 0..4u8 {
            assert_eq!(arrow(corner, Button::Pause, Key::Right, true), Pick(Button::Expand));
            assert_eq!(arrow(corner, Button::Expand, Key::Right, true), Pick(Button::Close));
            assert_eq!(arrow(corner, Button::Close, Key::Left, true), Pick(Button::Expand));
            assert_eq!(arrow(corner, Button::Expand, Key::Left, true), Pick(Button::Pause));
            // At an end, and up or down from any button: back to the page when the arrow
            // points away from the window's corner, nothing when it points at the screen's edge.
            let dead = |key| if toward(corner, key) { Stay } else { Unfocus };
            assert_eq!(arrow(corner, Button::Pause, Key::Left, true), dead(Key::Left), "corner {corner}");
            assert_eq!(arrow(corner, Button::Close, Key::Right, true), dead(Key::Right), "corner {corner}");
            for b in BUTTONS {
                assert_eq!(arrow(corner, b, Key::Up, true), dead(Key::Up), "corner {corner}");
                assert_eq!(arrow(corner, b, Key::Down, true), dead(Key::Down), "corner {corner}");
                // The wheel's arrows carry no code: they give the keys back, as they always did.
                for k in ARROWS {
                    assert_eq!(arrow(corner, b, k, false), Unfocus);
                }
            }
        }
        // Bottom right, spelled out.
        assert_eq!((arrow(3, Button::Pause, Key::Left, true), arrow(3, Button::Close, Key::Right, true)), (Unfocus, Stay));
        assert_eq!((arrow(3, Button::Expand, Key::Up, true), arrow(3, Button::Expand, Key::Down, true)), (Unfocus, Stay));
        assert_eq!((arrow(0, Button::Pause, Key::Left, true), arrow(0, Button::Close, Key::Right, true)), (Stay, Unfocus));
    }

    #[test]
    fn with_the_keys_ok_presses_the_picked_button() {
        const RIGHT: u32 = 79 | ARROW;
        const LEFT: u32 = 80 | ARROW;
        // The red button: the keys are the window's, and OK is on play / pause.
        let mut m = up();
        m.pick = Button::Close; // left there by the pointer, earlier
        assert_eq!(pass(&mut m, false, false, 10, vec![k(0, 403, 1), k(0, 403, 0)]), (0, vec![]));
        assert!(m.focused && m.pick == Button::Pause);
        assert_eq!(m.lit(AT), Some(Button::Pause));
        // OK pauses and plays, and the window keeps the keys.
        assert_eq!(pass(&mut m, false, false, 20, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Pause(261)]));
        assert_eq!(pass(&mut m, false, false, 30, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Pause(261)]));
        assert!(m.focused && m.on && m.expanding.is_none() && m.touched_ms == 30);
        // OK held: its repeats and its release do nothing more.
        assert_eq!(pass(&mut m, false, false, 35, vec![k(13, 0, 1), k(13, 0, 0x101), k(13, 0, 0x101), k(13, 0, 0)]), (0, vec![Do::Pause(261)]));
        assert!(m.focused && m.pick == Button::Pause);
        // RIGHT twice: close. A third RIGHT (the screen's edge is there) changes nothing, and
        // none of them moves the page.
        assert_eq!(pass(&mut m, false, false, 40, vec![k(RIGHT, 0, 1), k(RIGHT, 0, 0)]), (0, vec![]));
        assert_eq!(m.pick, Button::Expand);
        assert_eq!(pass(&mut m, false, false, 50, vec![k(RIGHT, 0, 1), k(RIGHT, 0, 0)]), (0, vec![]));
        assert_eq!(pass(&mut m, false, false, 60, vec![k(RIGHT, 0, 1), k(RIGHT, 0, 0x101), k(RIGHT, 0, 0)]), (0, vec![]));
        assert!(m.focused && m.pick == Button::Close && m.touched_ms == 60, "every key restarts the lapse");
        assert_eq!(pass(&mut m, false, false, 70, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Close]));
        // LEFT comes back along the row, and from its first button hands the keys back.
        let mut m = up();
        m.focus(0);
        m.pick = Button::Close;
        assert_eq!(pass(&mut m, false, false, 0, vec![k(LEFT, 0, 1), k(LEFT, 0, 0), k(LEFT, 0, 1), k(LEFT, 0, 0)]), (0, vec![]));
        assert!(m.focused && m.pick == Button::Pause);
        assert_eq!(pass(&mut m, false, false, 0, vec![k(LEFT, 0, 1), k(LEFT, 0, 0)]), (0, vec![]));
        assert!(!m.focused);
        // The full screen button: the player opens and the keys are given back.
        let mut m = up();
        m.focus(0);
        assert_eq!(pass(&mut m, false, false, 5, vec![k(RIGHT, 0, 1), k(RIGHT, 0, 0), k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Expand]));
        assert!(!m.focused && m.expanding == Some(5));
        // The wheel on a window with the keys: they go back, the pick stays.
        let mut m = up();
        m.focus(0);
        assert_eq!(pass(&mut m, false, false, 0, crate::input::wheel(-1, t(0))), (0, vec![]));
        assert!(!m.focused && m.pick == Button::Pause);
        // Every way to the keys starts on play / pause.
        m.pick = Button::Expand;
        m.focus(7);
        assert_eq!((m.focused, m.pick, m.touched_ms), (true, Button::Pause, 7));
    }

    #[test]
    fn a_click_on_a_button_presses_it_and_one_beside_them_opens_the_player() {
        use crate::input::{click, drag, pointer, release};
        let at = buttons(AT);
        // Play / pause: the window stays as it is, and can be clicked again.
        let mut m = up();
        let (x, y) = mid(at[0]);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0))]), (0, vec![]));
        assert!(m.hover && m.in_use() && m.lit(AT) == Some(Button::Pause));
        assert_eq!(pass(&mut m, false, false, 10, vec![click(x, y, t(10))]), (0, vec![]));
        assert_eq!(m.lit(AT), Some(Button::Pause), "held");
        assert_eq!(pass(&mut m, false, false, 20, vec![release(t(20))]), (0, vec![Do::Pause(261)]));
        assert!(m.on && m.hover && !m.focused && m.expanding.is_none() && m.grab.is_none() && m.touched_ms == 20);
        assert_eq!(pass(&mut m, false, false, 30, vec![click(x, y, t(30)), release(t(30))]), (0, vec![Do::Pause(261)]));
        // Full screen, and close.
        let (x, y) = mid(at[1]);
        assert_eq!(pass(&mut m, false, false, 40, vec![pointer(x, y, t(40))]), (0, vec![]));
        assert_eq!((m.pick, m.lit(AT)), (Button::Expand, Some(Button::Expand)), "under the pointer: the pick");
        assert_eq!(pass(&mut m, false, false, 50, vec![click(x, y, t(50)), release(t(50))]), (0, vec![Do::Expand]));
        assert_eq!(m.expanding, Some(50));
        let mut m = up();
        let (x, y) = mid(at[2]);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0)), click(x, y, t(0)), release(t(0))]), (0, vec![Do::Close]));
        // Beside the buttons (between two of them too) the window is the picture: no button
        // is lit, the pick stays, and a click opens the player.
        let mut m = up();
        let (x, y) = (at[0][0] + at[0][2] + 3., at[0][1] + 10.);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0))]), (0, vec![]));
        assert!(m.hover && m.in_use() && m.lit(AT).is_none());
        assert_eq!(pass(&mut m, false, false, 0, vec![click(x, y, t(0)), release(t(0))]), (0, vec![Do::Expand]));
        // A button held and moved past the click's reach takes the window along: no press.
        let mut m = up();
        let (x, y) = mid(at[0]);
        assert_eq!(pass(&mut m, false, false, 0, vec![click(x, y, t(0)), drag(x - 10., y, t(0))]), (0, vec![]));
        assert_eq!(m.lit(AT), Some(Button::Pause), "within the click's reach");
        assert_eq!(pass(&mut m, false, false, 0, vec![drag(x - 100., y - 500., t(0))]), (0, vec![]));
        assert!(m.carried() && m.lit(AT).is_none());
        assert_eq!(pass(&mut m, false, false, 0, vec![release(t(0))]), (0, vec![Do::Place { corner: 1, size: 1, save: true }]));
        // The pointer on a window with the keys: the button under it, none beside them; a key
        // puts the pointer away and the keys' pick shows again.
        let mut m = up();
        m.focus(0);
        let (x, y) = mid(at[2]);
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y - 100., t(0))]), (0, vec![]));
        assert_eq!((m.lit(AT), m.pick), (None, Button::Pause));
        assert_eq!(pass(&mut m, false, false, 0, vec![pointer(x, y, t(0))]), (0, vec![]));
        assert_eq!((m.lit(AT), m.pick), (Some(Button::Close), Button::Close));
        assert_eq!(pass(&mut m, false, false, 0, vec![k(80 | ARROW, 0, 1), k(80 | ARROW, 0, 0)]), (0, vec![]));
        assert_eq!((m.lit(AT), m.hover), (Some(Button::Expand), false));
        // Nobody using the window: nothing is lit.
        assert!(!up().in_use() && up().lit(AT).is_none());
    }

    #[test]
    fn the_buttons_show_only_while_the_window_is_in_use() {
        let black = 300_000;
        let mut m = up();
        m.touched_ms = 1_000;
        // The frame alone (back from another app, a media key): no buttons.
        tick(&mut m, 1_016, 16, black, 16.);
        assert_eq!((m.chrome, m.row), (1.0, 0.0));
        // With the keys they are there at once, and stay while the keys do.
        m.focus(2_000);
        assert!(tick(&mut m, 2_016, 16, black, 16.));
        assert_eq!(m.row, 1.0);
        tick(&mut m, 7_000, 5_000, black, 16.);
        assert_eq!(m.row, 1.0);
        // The keys lapse: they fade, and are gone before the frame is.
        assert!(tick(&mut m, 8_001, 6_001, black, 16.));
        assert!(!m.focused && m.row > 0.0 && m.row < 1.0 && m.chrome == 1.0);
        for i in 1..=20 {
            tick(&mut m, 8_001 + i * 16, 6_001 + i * 16, black, 16.);
        }
        assert!(m.row == 0.0 && m.chrome > 0.0);
        // Under the pointer, and with its button held.
        m.hover = true;
        tick(&mut m, 20_000, 0, black, 16.);
        assert_eq!(m.row, 1.0);
        m.hover = false;
        for i in 1..=20 {
            tick(&mut m, 20_000 + i * 16, i * 16, black, 16.);
        }
        assert_eq!(m.row, 0.0);
        assert!(!tick(&mut m, 30_000, 10_000, black, 16.), "at rest nothing is due");
        m.grab = Grab::press(3, 1, 1600., 900.);
        m.touched_ms = 30_000;
        tick(&mut m, 30_016, 0, black, 16.);
        assert_eq!(m.row, 1.0);
    }

    #[test]
    fn a_new_state_is_off_and_full_screen() {
        let m = Mini::default();
        assert!(!m.on && !m.focused && !m.hover && !m.ended_handled && !m.first);
        assert_eq!((m.now, m.scrim, m.swallow_up, m.touched_ms), (FULL, 0.0, None, 0));
        assert_eq!((m.remind, m.line_at), (0.0, 0));
    }

    #[test]
    fn only_the_viewers_back_brings_the_window_up_with_the_keys() {
        assert!(starts_focused(true));
        assert!(!starts_focused(false));
        assert_eq!((focus_lapse(true), focus_lapse(false)), (5_000, 6_000));
    }

    #[test]
    fn the_first_focus_lapses_after_five_seconds_and_a_key_makes_it_the_usual_one() {
        let black = 300_000;
        let mut m = up();
        m.focus_first(1_000);
        assert!(m.focused && m.first && m.pick == Button::Pause);
        tick(&mut m, 1_016, 16, black, 16.);
        assert_eq!((m.chrome, m.row), (1.0, 1.0), "its buttons show");
        tick(&mut m, 6_000, 5_000, black, 16.);
        assert!(m.focused, "five seconds, to the millisecond");
        assert!(tick(&mut m, 6_001, 5_001, black, 16.));
        assert!(!m.focused && !m.first);
        // The keys are the page's again.
        assert_eq!(pass(&mut m, false, false, 6_100, vec![k(13, 0, 1), k(13, 0, 0), k(0, 482, 1), k(0, 482, 0)]), (4, vec![]));
        // A key on the window meanwhile: six seconds from that key.
        let mut m = up();
        m.focus_first(1_000);
        assert_eq!(pass(&mut m, false, false, 3_000, vec![k(79 | ARROW, 0, 1), k(79 | ARROW, 0, 0)]), (0, vec![]));
        assert!(m.focused && !m.first && m.pick == Button::Expand);
        tick(&mut m, 8_500, 5_500, black, 16.);
        assert!(m.focused);
        tick(&mut m, 9_001, 6_001, black, 16.);
        assert!(!m.focused);
        // A focus asked for (a colour button, an arrow run off the page) is never the short one.
        let mut m = up();
        m.focus_first(1_000);
        m.focus(1_500);
        assert!(!m.first);
    }

    #[test]
    fn the_back_that_minimised_does_not_close_the_window_and_the_next_one_does() {
        // The window came up with the keys while the BACK that shrank the video is still held.
        let mut m = up();
        m.focus_first(1_000);
        // Its repeats and its release are no press: nothing closes (they pass, as ever).
        assert_eq!(pass(&mut m, false, false, 1_050, vec![k(0, 482, 0x101), k(0, 482, 0x101)]), (2, vec![]));
        assert_eq!(pass(&mut m, false, false, 1_300, vec![k(0, 482, 0)]), (1, vec![]));
        assert!(m.on && m.focused && m.first && m.swallow_up.is_none());
        // A BACK pressed anew closes it, and takes its own release along.
        assert_eq!(pass(&mut m, false, false, 2_000, vec![k(0, 482, 1)]), (0, vec![Do::Close]));
        m.on = false;
        assert_eq!(pass(&mut m, false, false, 2_100, vec![k(0, 482, 0)]), (0, vec![]));
        // OK presses the picked button (play / pause first); an arrow away from the corner
        // gives the keys back without moving the page.
        let mut m = up();
        m.focus_first(1_000);
        assert_eq!(pass(&mut m, false, false, 1_500, vec![k(13, 0, 1), k(13, 0, 0)]), (0, vec![Do::Pause(261)]));
        assert!(m.focused && !m.first);
        let mut m = up();
        m.focus_first(1_000);
        assert_eq!(pass(&mut m, false, false, 1_500, vec![k(82 | ARROW, 0, 1), k(82 | ARROW, 0, 0)]), (0, vec![]));
        assert!(!m.focused);
        // After the lapse BACK is the page's.
        let mut m = up();
        m.focus_first(1_000);
        tick(&mut m, 6_001, 5_001, 300_000, 16.);
        assert_eq!(pass(&mut m, false, false, 6_100, vec![k(0, 482, 1), k(0, 482, 0)]), (2, vec![]));
        assert!(m.on);
    }

    #[test]
    fn a_window_brought_up_after_a_long_watch_without_a_key_is_not_black() {
        let black = 300_000;
        // A phone's BACK after ten minutes of watching: the remote's key clock is that old.
        let (now, last_key) = (700_000, 100_000);
        assert_eq!(key_clock_at_start(true, now, last_key), now, "the BACK is a key");
        assert_eq!(key_clock_at_start(false, now, last_key), last_key, "no key, no waking");
        // By the old clock the page goes black under the window that has just come up, and the
        // second BACK only wakes it.
        let mut m = up();
        m.focus_first(now);
        let stale = now - last_key;
        for i in 1..=60 {
            tick(&mut m, now + i * 16, stale + i * 16, black, 16.);
        }
        assert!(m.black());
        assert_eq!(remote_alpha(stale), 0.0);
        let dark = m.black();
        assert_eq!(pass(&mut m, false, dark, now + 1_000, vec![k(0, 482, 1), k(0, 482, 0)]), (0, vec![]));
        assert!(closes_paused(m.scrim, stale + 960, black, true), "and a paused one closes at once");
        // By the clock the BACK set: dimmed as under any window with the keys, the line showing,
        // BACK closing it.
        let mut m = up();
        m.focus_first(now);
        let from = key_clock_at_start(true, now, last_key);
        for i in 1..=60 {
            let at = now + i * 16;
            tick(&mut m, at, at - from, black, 16.);
            assert!(!m.black(), "{i}");
            assert!(!closes_paused(m.scrim, at - from, black, true), "{i}");
        }
        assert_eq!((m.scrim, m.remind, m.row), (0.35, 1.0, 1.0));
        assert_eq!(line_alpha(m.remind, m.chrome, m.black()), 1.0);
        let dark = m.black();
        assert_eq!(pass(&mut m, false, dark, now + 1_000, vec![k(0, 482, 1), k(0, 482, 0)]), (0, vec![Do::Close]));
    }

    #[test]
    fn behind_another_app_the_window_gives_the_keys_back() {
        let black = 300_000;
        // The focus it came up with, and one asked for: neither outlives the time away.
        for first in [true, false] {
            let mut m = up();
            if first { m.focus_first(1_000) } else { m.focus(1_000) }
            tick(&mut m, 1_016, 16, black, 16.);
            assert_eq!(m.row, 1.0);
            // HOME two seconds later; back minutes after (no tick meanwhile), the frame shown
            // for a moment as the return asks.
            m.goes_behind();
            assert!(!m.focused && !m.first);
            m.touched_ms = 400_000;
            tick(&mut m, 400_016, 16, black, 16.);
            assert!(!m.focused && !m.in_use(), "{first}");
            assert_eq!(m.chrome, 1.0, "the frame shows on the return");
            assert!(m.row < 1.0, "the buttons go");
            // BACK and OK are the page's.
            assert_eq!(pass(&mut m, false, false, 401_000, vec![k(0, 482, 1), k(0, 482, 0)]), (2, vec![]), "{first}");
            assert_eq!(pass(&mut m, false, false, 401_100, vec![k(13, 0, 1), k(13, 0, 0)]), (2, vec![]), "{first}");
            assert!(m.on);
            for i in 2..=40 {
                tick(&mut m, 400_000 + i * 16, i * 16, black, 16.);
            }
            assert_eq!((m.row, m.scrim), (0.0, 0.0));
        }
        // Without it the window would hold the keys for another five seconds after the return.
        let mut m = up();
        m.focus_first(1_000);
        m.touched_ms = 400_000;
        tick(&mut m, 400_016, 16, black, 16.);
        assert_eq!(pass(&mut m, false, false, 401_000, vec![k(0, 482, 1)]), (0, vec![Do::Close]));
    }

    #[test]
    fn red_is_the_windows_while_it_is_up_whatever_it_is_set_to() {
        for mapped in ["none", "chapters", "video info", "subtitles", "comments", "screen off", "mini player"] {
            // Up: red moves the keys; the other three do what they are set to.
            assert_eq!(colour_action(true, 0, mapped), "mini player", "{mapped}");
            for i in 1..4 {
                assert_eq!(colour_action(true, i, mapped), mapped, "{i} {mapped}");
            }
            // No window: every button does what it is set to.
            for i in 0..4 {
                assert_eq!(colour_action(false, i, mapped), mapped, "{i} {mapped}");
            }
        }
    }

    #[test]
    fn the_red_dot_and_the_line_show_while_the_remote_is_in_use() {
        assert_eq!(remote_alpha(0), 1.0);
        assert_eq!(remote_alpha(10_000), 1.0);
        assert!((remote_alpha(10_300) - 0.5).abs() < 1e-6);
        assert_eq!(remote_alpha(10_600), 0.0);
        assert_eq!(remote_alpha(u32::MAX), 0.0);
        // The dot: hidden with the buttons, and over a black page.
        assert_eq!(dot_alpha(1.0, 0.0, false), 1.0);
        assert_eq!(dot_alpha(1.0, 1.0, false), 0.0);
        assert!((dot_alpha(1.0, 0.25, false) - 0.75).abs() < 1e-6);
        assert_eq!(dot_alpha(0.0, 0.0, false), 0.0);
        assert_eq!(dot_alpha(1.0, 0.0, true), 0.0);
        // The line: the larger of the two; a black page leaves it to the frame.
        assert_eq!(line_alpha(1.0, 0.0, false), 1.0);
        assert_eq!(line_alpha(0.0, 1.0, false), 1.0);
        assert_eq!(line_alpha(0.3, 0.6, false), 0.6);
        assert_eq!(line_alpha(0.0, 0.0, false), 0.0);
        assert_eq!(line_alpha(1.0, 0.0, true), 0.0);
        assert_eq!(line_alpha(1.0, 0.4, true), 0.4);
    }

    #[test]
    fn the_reminder_comes_with_a_key_and_goes_ten_seconds_after_the_last() {
        let black = 300_000;
        let mut m = up();
        m.touched_ms = 0;
        // A key: in over a few frames, each of them due.
        assert!(tick(&mut m, 50_000, 0, black, 16.));
        assert!(m.remind > 0.0 && m.remind < 1.0);
        for i in 1..=20 {
            tick(&mut m, 50_000 + i * 16, i * 16, black, 16.);
        }
        assert_eq!(m.remind, 1.0);
        assert_eq!((m.chrome, m.row), (0.0, 0.0), "the frame and the buttons are not asked for");
        assert_eq!((dot_alpha(m.remind, m.row, m.black()), line_alpha(m.remind, m.chrome, m.black())), (1.0, 1.0));
        // At rest for ten seconds: nothing is due.
        assert!(!tick(&mut m, 59_000, 9_000, black, 16.));
        assert!(!tick(&mut m, 60_000, 10_000, black, 16.));
        // Then out, a frame due at each step and at the one that takes the last of it away.
        assert!(tick(&mut m, 60_300, 10_300, black, 16.));
        assert!((m.remind - 0.5).abs() < 1e-6);
        assert!(tick(&mut m, 60_700, 10_700, black, 16.));
        assert_eq!(m.remind, 0.0);
        assert!(!tick(&mut m, 60_716, 10_716, black, 16.), "gone: nothing stays lit, nothing is due");
        // With the keys on the window its buttons stand for the dot; the line stays.
        m.focus(70_000);
        for i in 0..=20 {
            tick(&mut m, 70_000 + i * 16, i * 16, black, 16.);
        }
        assert_eq!((m.remind, m.row), (1.0, 1.0));
        assert_eq!((dot_alpha(m.remind, m.row, m.black()), line_alpha(m.remind, m.chrome, m.black())), (0.0, 1.0));
        // An idle blank sooner than ten seconds: black hides both.
        let mut m = up();
        for i in 0..=200 {
            tick(&mut m, 5_000 + i * 16, 5_000 + i * 16, 5_000, 16.);
        }
        assert!(m.black() && m.remind > 0.0);
        assert_eq!((dot_alpha(m.remind, m.row, m.black()), line_alpha(m.remind, m.chrome, m.black())), (0.0, 0.0));
    }

    #[test]
    fn the_line_asks_for_a_frame_once_a_second_while_it_shows_and_the_video_plays() {
        assert!(line_frame_due(1.0, true, 1_000));
        assert!(line_frame_due(0.2, true, 5_000));
        assert!(!line_frame_due(1.0, true, 999), "not at every pass");
        assert!(!line_frame_due(1.0, false, 5_000), "a paused video's line stands");
        assert!(!line_frame_due(0.0, true, 5_000), "nothing shows");
    }

    #[test]
    fn the_red_dot_sits_inside_the_top_left_corner_clear_of_the_buttons() {
        for corner in 0..4u8 {
            for size in 0..3u8 {
                let r = rect(corner, size);
                let [x, y, d] = dot(r);
                assert_eq!((x, y), (r[0] + 12., r[1] + 12.));
                assert_eq!(d, [12., 14., 16.][size as usize]);
                assert!(x + d < r[0] + r[2] && y + d < r[1] + r[3]);
                for b in buttons(r) {
                    assert!(y + d < b[1], "above the row: {corner} {size}");
                }
            }
        }
        // A window still shrinking from the full screen: the largest dot, in its corner.
        assert_eq!(dot(FULL), [12., 12., 16.]);
    }
}
