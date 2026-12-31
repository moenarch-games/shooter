//! The main menu (shooter#154, Atlas D2.i154.1): the first screen natively and in the browser
//! unless the command line or the page's query starts something directly (`--connect` /
//! `?connect`, `--map` / `?map`, the profile runs). Drawn with the client's UI ([`crate::ui`])
//! over a live view of a real arena and the robot the person plays. A tap acts as a click.
//! Native and browser players have the same choices:
//!
//! - **Play Online**: a public match on the deployed host (shooter#156, [`crate::public`]): the
//!   page takes the player name (nothing online starts without one) and whether to play people
//!   only (the default) or in a match bots fill; the app reads the host's match list and joins the
//!   match it chooses; while it looks the page says
//!   so, and if it cannot join, it says why and offers **Play Offline**, an in-process
//!   deathmatch against bots on the assembly works with [`PLAY_ONLINE_FIGHTERS`] fighters,
//!   labelled as the offline match it is.
//! - **Practice**: one of [`PRACTICE_MAPS`] (the small, medium and large kit-built arenas; the
//!   greybox maps stay test fixtures, reachable with `--map` / `?map`), previewed by a render of
//!   the real arena, and how many fighters (the person included) within the map's capacity from
//!   `shooter_sim::maps`, by default its most ([`MapInfo::default_fighters`]).
//! - **Robot Workshop**: the robot builder without a match ([`crate::builder::view::Stage`]).
//! - **Private Match**: a private match on the public host (shooter#157, [`crate::private`]):
//!   created on one of Practice's arenas with the fighters chosen and bots only if asked for, or
//!   joined with a room code, under the player name; if it cannot, the page says why.
//! - **Settings**: graphics, name and look sensitivity ([`crate::prefs`]), and
//!   under the advanced developer connection a hosted match's URL and certificate to join; its
//!   Credits page names who made the sounds, the kits and the font.
//!
//! The menu decides nothing about matches: it hands back a [`Choice`] the app starts with the
//! existing practice session, builder and connection.

use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::balance;
use crate::controls::{REBINDABLE, Stroke};
use crate::gfx::{TextureId, World};
use crate::overlay::palette::{GRAPHITE, MUTED, ORANGE, PALE, RED, SHADOW, STEEL};
use crate::overlay::{Painter, srgb, text_width};
use crate::prefs::{Graphics, PrefStore, Prefs};
use crate::typing::{self, End, Typed};
use crate::ui::Item;
use render_engine::glam::{Vec2, Vec4};
use render_engine::material::{Sampler, TextureData};
use render_engine::wgpu;
use shooter_sim::balance::Balance;
use shooter_sim::handling::{Handling, Preset};
use shooter_sim::session::DEATHMATCH_SLOTS;
use shooter_sim::{MapId, Mode};
use winit::keyboard::KeyCode;

/// Play Offline's map (Play Online's fallback, a bot match).
pub const PLAY_ONLINE_MAP: MapId = MapId::AssemblyWorks;
/// Play Offline's fighters: the person and eleven bots, the default deathmatch's slots.
pub const PLAY_ONLINE_FIGHTERS: u8 = DEATHMATCH_SLOTS;
/// The maps Practice offers: small, medium and large.
pub const PRACTICE_MAPS: [MapId; 8] = [
    MapId::ProvingCell,
    MapId::AssemblyWorks,
    MapId::Drydock,
    MapId::Split,
    MapId::Cargo,
    MapId::Helix,
    MapId::Terminal,
    MapId::Foundry,
];

/// A map's name for people.
#[must_use]
pub const fn map_name(map: MapId) -> &'static str {
    match map {
        MapId::Greybox => "Greybox",
        MapId::GreyboxYard => "Greybox Yard",
        MapId::AssemblyWorks => "Assembly Works",
        MapId::ProvingCell => "Proving Cell",
        MapId::Drydock => "Drydock",
        MapId::Split => "Split",
        MapId::Cargo => "Cargo",
        MapId::Helix => "Helix",
        MapId::Terminal => "Terminal",
        MapId::Foundry => "Foundry",
    }
}

/// A handling preset's name for people (shooter#223).
#[must_use]
pub const fn preset_name(preset: Preset) -> &'static str {
    match preset {
        Preset::Arcade => "Arcade",
        Preset::Assisted => "Assisted",
        Preset::Simulation => "Simulation",
    }
}

/// A mode's name for people (shooter#59).
#[must_use]
pub const fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Deathmatch => "Deathmatch",
        Mode::ControlPoint => "Control Point",
    }
}

/// Who plays in a hosted match, for people: only people unless `bots` were asked for.
#[must_use]
pub const fn opponents(bots: bool) -> &'static str {
    if bots {
        "bots fill empty slots"
    } else {
        "players only"
    }
}

/// What a hosted match is refused with until the person has a name.
const NAME_NEEDED: &str = "Choose a player name to play online";

/// What Practice shows of a map, from the catalog.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MapInfo {
    pub map: MapId,
    /// Interior width and depth in metres.
    pub dimensions: (i32, i32),
    /// The fewest and most fighters Practice offers: the map's capacity, bounded by its spawn
    /// points.
    pub fewest: u8,
    pub most: u8,
}

impl MapInfo {
    #[must_use]
    pub fn of(map: MapId) -> Self {
        let capacity = map.capacity();
        let most = capacity.max.min(map.max_slots());
        Self {
            map,
            dimensions: map.dimensions(),
            fewest: capacity.min.min(most),
            most,
        }
    }

    /// The fighters Practice starts with: the map's most (6 on the proving cell, 12 on the
    /// assembly works and the drydock).
    #[must_use]
    pub const fn default_fighters(&self) -> u8 {
        self.most
    }

    const fn class(&self) -> &'static str {
        match self.map {
            MapId::ProvingCell | MapId::Helix => "Small",
            MapId::AssemblyWorks
            | MapId::Split
            | MapId::Cargo
            | MapId::Terminal
            | MapId::Foundry => "Medium",
            MapId::Drydock => "Large",
            MapId::Greybox | MapId::GreyboxYard => "Test",
        }
    }
}

/// [`PRACTICE_MAPS`]' [`MapInfo`], worked out once.
fn practice_maps() -> &'static [MapInfo; PRACTICE_MAPS.len()] {
    static INFOS: OnceLock<[MapInfo; PRACTICE_MAPS.len()]> = OnceLock::new();
    INFOS.get_or_init(|| PRACTICE_MAPS.map(MapInfo::of))
}

/// The maps' previews (`assets/maps/<map>.png`, rendered from the real arenas with the arena kit
/// by `--example arena_views -- <map> <dir> thumbnail`), in [`PRACTICE_MAPS`]' order.
const PREVIEWS: [&[u8]; PRACTICE_MAPS.len()] = [
    include_bytes!("../assets/maps/proving-cell.png"),
    include_bytes!("../assets/maps/assembly-works.png"),
    include_bytes!("../assets/maps/drydock.png"),
    include_bytes!("../assets/maps/split.png"),
    include_bytes!("../assets/maps/cargo.png"),
    include_bytes!("../assets/maps/helix.png"),
    include_bytes!("../assets/maps/terminal.png"),
    include_bytes!("../assets/maps/foundry.png"),
];

/// The previews as textures of the frame's world.
pub struct Previews {
    textures: [TextureId; PRACTICE_MAPS.len()],
}

impl Previews {
    /// Decodes the previews into `world`.
    ///
    /// # Errors
    ///
    /// If a preview does not decode.
    pub fn new(world: &mut World) -> Result<Self, String> {
        let textures = PREVIEWS
            .iter()
            .map(|bytes| decode(bytes).map(|t| world.add_texture(&t)))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Self {
            textures: textures.try_into().expect("one texture per preview"),
        })
    }
}

/// A PNG (RGB, RGBA or a palette, 8 bits) as an sRGB texture.
pub(crate) fn decode(bytes: &[u8]) -> Result<TextureData, String> {
    let failed = |error: png::DecodingError| format!("a map preview: {error}");
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    // A palette becomes the colours it stands for.
    decoder.set_transformations(png::Transformations::EXPAND);
    let mut reader = decoder.read_info().map_err(failed)?;
    let mut buffer = vec![
        0;
        reader
            .output_buffer_size()
            .ok_or("a map preview is too large")?
    ];
    let info = reader.next_frame(&mut buffer).map_err(failed)?;
    let pixels = &buffer[..info.buffer_size()];
    let rgba = match (info.color_type, info.bit_depth) {
        (png::ColorType::Rgba, png::BitDepth::Eight) => pixels.to_vec(),
        (png::ColorType::Rgb, png::BitDepth::Eight) => pixels
            .chunks(3)
            .flat_map(|rgb| [rgb[0], rgb[1], rgb[2], 255])
            .collect(),
        other => return Err(format!("a map preview is {other:?}, not 8-bit RGB")),
    };
    Ok(TextureData {
        width: info.width,
        height: info.height,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        levels: vec![rgba],
        sampler: Sampler {
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            anisotropy_clamp: None,
        },
    })
}

/// Which page of the menu shows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    Main,
    /// Play Online (shooter#156): the player name, people only or with bots, and the match found.
    Online,
    Practice,
    Settings,
    /// Who made the sounds and the rest, a page of Settings (shooter#357).
    Credits,
    /// Settings' rebound controls (shooter#74).
    Controls,
    /// Private Match (shooter#157): Practice's arenas and fighters, created on the public host, or
    /// a room code to join.
    Private,
    /// The numbers of the matches the person hosts ([`crate::balance`]), from Practice and Private
    /// Match.
    Balance,
}

/// A clickable item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// The Play Online page.
    PlayOnline,
    /// Play Online: finds a public match and joins it.
    FindMatch,
    /// Play Online and Private Match: only people (`false`), or bots in the slots nobody holds.
    Bots(bool),
    /// Play Online's fallback, offered once it could not join: a bot match in this process.
    PlayOffline,
    Practice,
    Workshop,
    /// The Private Match page (shooter#157).
    PrivateMatch,
    /// Private Match: creates a room on the chosen arena with the chosen fighters, and joins it.
    CreatePrivate,
    /// Private Match: the room code to join.
    Code,
    /// Private Match: joins the room the code names.
    JoinPrivate,
    Settings,
    /// Back to the main page.
    Back,
    /// A practice map, by its index in [`PRACTICE_MAPS`].
    Map(usize),
    Fewer,
    More,
    /// Practice and Private Match: the Balance page ([`crate::balance`]), and an item on it.
    Balance,
    BalanceItem(balance::Target),
    /// A handling preset for the match, by its index in [`Preset::ALL`] (shooter#223).
    Handling(usize),
    /// The Custom handling saved from the handling panel ([`crate::tuning`]).
    CustomHandling,
    /// The match's mode, by its index in [`Mode::ALL`] (shooter#59).
    Mode(usize),
    Start,
    Name,
    Slower,
    Faster,
    Graphics(Graphics),
    /// Sees the match from the robot's eye, or over its shoulder.
    FirstPerson(bool),
    /// Shows or hides the advanced developer connection.
    Advanced,
    Url,
    Certificate,
    Connect,
    /// Settings' Credits page.
    Credits,
    /// Settings' Controls page.
    Controls,
    /// Rebinds an action, by its index in [`REBINDABLE`]: the next key or button pressed.
    Rebind(usize),
    /// Every action back on its default keys.
    ResetKeys,
    MouseMode,
}

impl Target {
    /// Its name in the readout ([`Menu::readout`]).
    fn name(self) -> String {
        match self {
            Self::Graphics(graphics) => graphics.name().to_owned(),
            Self::FirstPerson(first) => format!("View:{}", if first { "first" } else { "third" }),
            Self::Bots(bots) => format!("Bots:{}", if bots { "yes" } else { "no" }),
            Self::Map(index) => format!("Map:{}", PRACTICE_MAPS[index]),
            Self::Rebind(index) => format!("Rebind:{}", REBINDABLE[index]),
            Self::Handling(index) => format!("Handling:{}", Preset::ALL[index].as_str()),
            Self::Mode(index) => format!("Mode:{}", Mode::ALL[index].as_str()),
            Self::BalanceItem(target) => format!("Balance:{}", target.name()),
            other => format!("{other:?}"),
        }
    }
}

/// A text the person types into, drawn by the menu while they do ([`crate::typing`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Field {
    Name,
    Url,
    Certificate,
    /// A private match's room code (shooter#157).
    Code,
}

/// What the person chose.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Choice {
    /// Play Online: join the public match the public host's list leads to ([`crate::public`]),
    /// one with `bots` or one without them.
    PlayOnline { bots: bool },
    /// An in-process deathmatch against bots on `map` with `fighters` fighters, the person one of
    /// them: Play Online's offline fallback (`fallback`) or a practice match.
    Play {
        map: MapId,
        fighters: u8,
        fallback: bool,
        /// The match's handling (shooter#223).
        handling: Handling,
        /// The match's mode (shooter#59): Play Online's is always a deathmatch.
        mode: Mode,
        /// The numbers the person changed ([`crate::balance`]).
        balance: Balance,
    },
    /// The robot builder, no match.
    Workshop,
    /// Join the hosted match at `url`, trusting `certificate` (a development host's: natively
    /// its PEM file, in the browser its SHA-256 in hex; empty for a host with a real one).
    Connect { url: String, certificate: String },
    /// Private Match (shooter#157): create a room on the public host and join it, or join one by
    /// its code.
    Private(crate::private::Ask),
}

/// A rectangle in layout units (720 high).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub(crate) const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    fn contains(self, at: Vec2) -> bool {
        at.x >= self.x
            && at.x < self.x + self.width
            && at.y >= self.y
            && at.y < self.y + self.height
    }

    /// Whether `at` is inside (both in the frame's pixels: [`leave_button`]).
    #[must_use]
    pub fn contains_pixels(self, at: Vec2) -> bool {
        self.contains(at)
    }

    #[must_use]
    pub fn centre(self) -> Vec2 {
        Vec2::new(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }

    pub(crate) fn scaled(self, scale: f32) -> Self {
        Self::new(
            self.x * scale,
            self.y * scale,
            self.width * scale,
            self.height * scale,
        )
    }
}

/// The Leave button's size in layout units.
const LEAVE: Vec2 = Vec2::new(200.0, 44.0);

/// A match's Leave button (back to the main menu, shown while the pointer is free), top
/// centre of a `width` × `height` frame, in its pixels.
#[must_use]
pub fn leave_button(width: u32, height: u32) -> Rect {
    #[allow(clippy::cast_precision_loss)]
    let (width, height) = (width as f32, height as f32);
    let scale = height.max(1.0) / 720.0;
    let centre = width / scale / 2.0;
    Rect::new(centre - LEAVE.x / 2.0, 18.0, LEAVE.x, LEAVE.y).scaled(scale)
}

/// What a match draws of the menu on a `width` × `height` frame: the Leave button (`leave`:
/// where, in the frame's pixels, and whether the pointer is on it) and under it the match's
/// `label` (what it is: Play Offline's bot match says it is not online).
#[must_use]
pub fn match_items(
    width: u32,
    height: u32,
    leave: Option<(Rect, bool)>,
    label: Option<&str>,
    fps: Option<&str>,
) -> Vec<Item> {
    #[allow(clippy::cast_precision_loss)]
    let (frame_width, frame_height) = (width as f32, height as f32);
    let scale = frame_height.max(1.0) / 720.0;
    let mut painter = Painter {
        quads: Vec::new(),
        scale,
    };
    let centre = frame_width / scale / 2.0;
    if let Some((rect, lit)) = leave {
        button(
            &mut painter,
            rect.scaled(1.0 / scale),
            "Leave match",
            lit,
            false,
        );
    }
    if let Some(label) = label {
        let cell = painter.snap_cell(2.0);
        let width = text_width(label, cell);
        let y = if leave.is_some() { 72.0 } else { 22.0 };
        painter.round_rect(
            centre - width / 2.0 - 12.0,
            y,
            width + 24.0,
            28.0,
            6.0,
            srgb(GRAPHITE, 0.8),
        );
        painter.text(centre - width / 2.0, y + 7.0, 2.0, label, srgb(PALE, 1.0));
    }
    // Keep the rate away from the top-centre row of phone controls.
    if let Some(rate) = fps {
        let cell = painter.snap_cell(2.2);
        let width = text_width(rate, cell);
        painter.round_rect(20.0, 100.0, width + 20.0, 32.0, 6.0, srgb(GRAPHITE, 0.8));
        painter.text(30.0, 108.0, cell, rate, srgb(PALE, 1.0));
    }
    painter.quads
}

/// Below this many layout units across, the menu stacks for a narrow (portrait) screen.
const NARROW: f32 = 760.0;
/// Below this many, Practice lists its maps as rows instead of cards side by side.
const CARDS: f32 = 1_220.0;
/// From this many, the Controls page lists its actions in two columns.
const KEY_COLUMNS: f32 = 1_100.0;

/// An action's name on the Controls page (shorter than the catalog's title).
fn key_title(action: &str) -> &'static str {
    use crate::controls::{
        AIM, CROUCH, GRAPPLE, JUMP, MELEE, NEXT, PREVIOUS, REPAIR, SALVAGE, SELECT, SELF_DESTRUCT,
        SPRINT,
    };
    match action {
        JUMP => "Jump",
        SPRINT => "Sprint",
        CROUCH => "Crouch",
        MELEE => "Energy blade",
        GRAPPLE => "Grapple hook",
        AIM => "Precision aim (hold)",
        NEXT => "Next weapon",
        PREVIOUS => "Previous weapon",
        REPAIR => "Repair",
        SALVAGE => "Reassemble",
        SELF_DESTRUCT => "Self-destruct",
        _ => SELECT
            .iter()
            .position(|select| *select == action)
            .map_or("Action", |index| crate::controls::title(SELECT[index])),
    }
}

const ENTRY_HEIGHT: f32 = 62.0;
const ENTRY_GAP: f32 = 12.0;
const MAIN_TOP: f32 = 196.0;
const CARD_GAP: f32 = 20.0;
const ROW_HEIGHT: f32 = 36.0;
const FIELD_HEIGHT: f32 = 44.0;

/// The packs the pinned `shooter-sounds` clips are made of and their authors, all CC0-1.0, as
/// the release's descriptor names them.
pub const SOUND_CREDITS: [(&str, &str); 7] = [
    ("Sci-Fi Sounds", "Kenney (www.kenney.nl)"),
    ("Impact Sounds", "Kenney (www.kenney.nl)"),
    ("Interface Sounds", "Kenney (www.kenney.nl)"),
    ("RPG Audio", "Kenney (www.kenney.nl)"),
    ("RPG Sound Pack", "artisticdude"),
    ("Gun reload sounds (shotguncock)", "SpringySpringo"),
    ("Catching fire", "themightyglider"),
];

/// The Credits page: each heading's works and who made them.
const CREDITS: [(&str, &[(&str, &str)]); 3] = [
    ("Sounds (CC0)", &SOUND_CREDITS),
    (
        "Robots, weapons and arenas",
        &[("asset-tooling", "github.com/moritzbrantner/asset-tooling")],
    ),
    (
        "Font (SIL Open Font License 1.1)",
        &[("Barlow Semi Condensed", "The Barlow Project Authors")],
    ),
];

/// The main page's entries, top to bottom.
const ENTRIES: [Target; 5] = [
    Target::PlayOnline,
    Target::Practice,
    Target::Workshop,
    Target::PrivateMatch,
    Target::Settings,
];

/// Where Play Online is (shooter#156).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Online {
    #[default]
    Idle,
    /// Reading the public host's match list, or joining the match it chose.
    Finding,
    /// It could not join, and why: Play Offline is offered.
    Failed(String),
}

/// The main menu: its page, what Practice has chosen, the preferences and the pointer.
pub struct Menu {
    pub screen: Screen,
    /// The practice map, by its index in [`PRACTICE_MAPS`], and the fighters chosen for each.
    pub selected: usize,
    fighters: [u8; PRACTICE_MAPS.len()],
    pub prefs: Prefs,
    /// The selected quality is saved, but the previous quality is still being drawn.
    pub(crate) graphics_pending: bool,
    store: Rc<dyn PrefStore>,
    /// The advanced developer connection is shown, and what it holds.
    advanced: bool,
    url: String,
    certificate: String,
    /// The field typed into, what it holds so far and what is selected in that (in bytes: empty
    /// at the caret).
    editing: Option<Field>,
    draft: String,
    selection: Range<usize>,
    /// The last thing refused or gone wrong (a connection that ended, a field left empty).
    pub notice: Option<String>,
    /// Where Play Online is: looking for a public match, or why it could not join one.
    online: Online,
    /// Where Private Match is (shooter#157): creating or looking up a room, or why it could not
    /// join one; and the room code typed.
    private: Online,
    code: String,
    /// Hosted matches with bots in the slots nobody holds, asked for on Play Online's and Private
    /// Match's pages. Not kept: every start is players only.
    bots: bool,
    /// The robot the next match is played with, for the main page.
    robot: String,
    /// The pointer (the window's pixels), the window's size (the pointer's space, once known)
    /// and the frame's size (the drawn surface's pixels).
    cursor: Vec2,
    window: Option<(u32, u32)>,
    size: (u32, u32),
    /// The item the pointer went down on: it acts when the pointer comes up on it too (a tap).
    pressed: Option<Target>,
    /// The action the Controls page waits for a key or button for, by its index in
    /// [`REBINDABLE`].
    capturing: Option<usize>,
    /// The Balance page's page, and the page it was opened from.
    balance_tab: balance::Tab,
    balance_from: Screen,
}

impl Menu {
    /// The main page, the preferences read from `store`.
    #[must_use]
    pub fn new(store: Rc<dyn PrefStore>) -> Self {
        let prefs = Prefs::load(store.as_ref());
        let infos = practice_maps();
        Self {
            screen: Screen::Main,
            selected: PRACTICE_MAPS
                .iter()
                .position(|map| *map == PLAY_ONLINE_MAP)
                .unwrap_or(0),
            fighters: infos.map(|info| info.default_fighters()),
            prefs,
            graphics_pending: false,
            store,
            advanced: false,
            url: String::new(),
            certificate: String::new(),
            editing: None,
            draft: String::new(),
            selection: 0..0,
            notice: None,
            online: Online::Idle,
            private: Online::Idle,
            code: String::new(),
            bots: false,
            robot: String::new(),
            cursor: Vec2::ZERO,
            window: None,
            size: (1280, 720),
            pressed: None,
            capturing: None,
            balance_tab: balance::Tab::default(),
            balance_from: Screen::Practice,
        }
    }

    /// The person changed the numbers of the matches they host: kept for the next one.
    pub fn set_balance(&mut self, balance: Balance) {
        self.prefs.balance = balance;
        self.save();
    }

    /// Where the Balance page's numbers are.
    fn balance_place(&self) -> balance::Place {
        let left = self.left();
        balance::Place {
            left,
            top: 100.0,
            width: (self.width() - 2.0 * left).min(balance::WIDTH),
        }
    }

    /// The arena the live view behind the menu shows: Practice's chosen map, else Play Online's.
    #[must_use]
    pub fn backdrop(&self) -> MapId {
        match self.screen {
            Screen::Practice | Screen::Private | Screen::Balance => PRACTICE_MAPS[self.selected],
            Screen::Main
            | Screen::Online
            | Screen::Settings
            | Screen::Controls
            | Screen::Credits => PLAY_ONLINE_MAP,
        }
    }

    /// The robot line on the main page: what the next match is played with.
    pub fn set_robot(&mut self, line: String) {
        self.robot = line;
    }

    /// The fighters Practice has chosen for its map.
    #[must_use]
    pub fn fighters(&self) -> u8 {
        self.fighters[self.selected]
    }

    /// The field being typed into, if any.
    #[must_use]
    pub const fn editing(&self) -> Option<Field> {
        self.editing
    }

    /// Back on the main page, keeping what was chosen (after a match or the Workshop).
    pub fn reopen(&mut self) {
        self.screen = Screen::Main;
        self.editing = None;
        self.pressed = None;
    }

    /// Where Play Online is.
    #[must_use]
    pub const fn online(&self) -> &Online {
        &self.online
    }

    /// Play Online found its match (or the person left it): the page is as before.
    pub fn online_settled(&mut self) {
        self.online = Online::Idle;
    }

    /// Play Online could not join a public match, `reason` saying why: the page says so and
    /// offers Play Offline.
    pub fn online_failed(&mut self, reason: &str) {
        self.reopen();
        self.screen = Screen::Online;
        self.online = Online::Failed(reason.to_owned());
        self.notice = Some(format!("Could not join a public match: {reason}"));
    }

    /// Where Private Match is.
    #[must_use]
    pub const fn private(&self) -> &Online {
        &self.private
    }

    /// Private Match joined its room (or the person left it): the page is as before.
    pub fn private_settled(&mut self) {
        self.private = Online::Idle;
    }

    /// Private Match could not create or join a room, `reason` saying why: the page shows it.
    pub fn private_failed(&mut self, reason: &str) {
        self.reopen();
        self.screen = Screen::Private;
        self.private = Online::Failed(reason.to_owned());
        self.notice = Some(format!("Private match: {reason}"));
    }

    /// Joins the room `code` (an invitation link's or `--room`'s) from the Private Match page.
    pub fn join_room(&mut self, code: &str) -> Option<Choice> {
        self.reopen();
        self.screen = Screen::Private;
        code.trim().clone_into(&mut self.code);
        self.act(Target::JoinPrivate)
    }

    /// Joins the hosted match at `url` (`--connect`, `?connect=` without a player name) from
    /// Settings' developer connection.
    pub fn join_url(&mut self, url: &str, certificate: &str) -> Option<Choice> {
        self.reopen();
        self.screen = Screen::Settings;
        self.advanced = true;
        url.trim().clone_into(&mut self.url);
        certificate.trim().clone_into(&mut self.certificate);
        self.act(Target::Connect)
    }

    /// Whether the person has a name to play online under. Without one its field is typed into,
    /// and the page says it is needed.
    fn named(&mut self) -> bool {
        self.commit();
        if self.prefs.name.is_none() {
            self.edit(Field::Name);
        }
        let named = self.prefs.name.is_some();
        if !named {
            self.notice = Some(NAME_NEEDED.into());
        }
        named
    }

    /// Practice or Private Match shows: the arenas and the fighters.
    fn practising(&self) -> bool {
        matches!(self.screen, Screen::Practice | Screen::Private)
    }

    /// The window is `width` × `height` pixels: the space the pointer arrives in.
    pub const fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.window = Some((width, height));
        }
    }

    /// The pointer moved to `x`, `y` (the window's pixels).
    pub const fn cursor_moved(&mut self, x: f32, y: f32) {
        self.cursor = Vec2::new(x, y);
    }

    fn scale(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let height = self.size.1.max(1) as f32;
        height / 720.0
    }

    /// The frame's width in layout units.
    fn width(&self) -> f32 {
        #[allow(clippy::cast_precision_loss)]
        let width = self.size.0.max(1) as f32;
        width / self.scale()
    }

    /// The pointer in layout units.
    #[allow(clippy::cast_precision_loss)]
    fn pointer(&self) -> Vec2 {
        let pixels = match self.window {
            Some((width, height)) => {
                self.cursor
                    * Vec2::new(
                        self.size.0 as f32 / width.max(1) as f32,
                        self.size.1 as f32 / height.max(1) as f32,
                    )
            }
            None => self.cursor,
        };
        pixels / self.scale()
    }

    /// Where `at` (layout units) is in the window's pixels (the pointer's space).
    #[allow(clippy::cast_precision_loss)]
    fn window_pixels(&self, at: Vec2) -> Vec2 {
        let pixels = at * self.scale();
        match self.window {
            Some((width, height)) => {
                pixels
                    * Vec2::new(
                        width as f32 / self.size.0.max(1) as f32,
                        height as f32 / self.size.1.max(1) as f32,
                    )
            }
            None => pixels,
        }
    }

    /// The left margin.
    fn left(&self) -> f32 {
        if self.width() < NARROW { 20.0 } else { 64.0 }
    }

    /// Every clickable item on the page showing.
    fn targets(&self) -> Vec<(Rect, Target)> {
        let left = self.left();
        let width = self.width();
        match self.screen {
            Screen::Main => {
                let column = (width - 2.0 * left).min(420.0);
                ENTRIES
                    .iter()
                    .enumerate()
                    .map(|(index, target)| {
                        #[allow(clippy::cast_precision_loss)]
                        let y = MAIN_TOP + index as f32 * (ENTRY_HEIGHT + ENTRY_GAP);
                        (Rect::new(left, y, column, ENTRY_HEIGHT), *target)
                    })
                    .collect()
            }
            Screen::Online => {
                let column = (width - 2.0 * left).min(420.0);
                let half = (column - 10.0) / 2.0;
                let mut targets = vec![
                    (self.back(), Target::Back),
                    (Rect::new(left, 140.0, column, FIELD_HEIGHT), Target::Name),
                    (Rect::new(left, 230.0, half, 48.0), Target::Bots(false)),
                    (
                        Rect::new(left + half + 10.0, 230.0, half, 48.0),
                        Target::Bots(true),
                    ),
                    (Rect::new(left, 336.0, column, 56.0), Target::FindMatch),
                ];
                // Play Offline once no public match could be joined.
                if matches!(self.online, Online::Failed(_)) {
                    targets.push((
                        Rect::new(left, 416.0, column, ENTRY_HEIGHT),
                        Target::PlayOffline,
                    ));
                }
                targets
            }
            Screen::Practice | Screen::Private => {
                let mut targets = vec![(self.back(), Target::Back)];
                let cards = self.cards();
                let bottom = cards
                    .iter()
                    .map(|card| card.y + card.height)
                    .fold(0.0, f32::max);
                targets.extend(
                    cards
                        .into_iter()
                        .enumerate()
                        .map(|(index, rect)| (rect, Target::Map(index))),
                );
                let y = bottom + 54.0;
                targets.push((Rect::new(left, y, 48.0, 48.0), Target::Fewer));
                targets.push((Rect::new(left + 150.0, y, 48.0, 48.0), Target::More));
                // The numbers the match starts with, beside the count (beside Start if that is
                // there).
                targets.push((
                    if width >= CARDS {
                        Rect::new(left + 616.0, y - 4.0, 200.0, 56.0)
                    } else {
                        Rect::new(
                            left + 214.0,
                            y,
                            (width - 2.0 * left - 214.0).min(200.0),
                            48.0,
                        )
                    },
                    Target::Balance,
                ));
                let start = if width >= CARDS {
                    Rect::new(left + 240.0, y - 4.0, 360.0, 56.0)
                } else {
                    Rect::new(left, y + 76.0, (width - 2.0 * left).min(360.0), 56.0)
                };
                let row = if width >= CARDS { y + 110.0 } else { y + 172.0 };
                if self.screen == Screen::Private {
                    // Create, and under it the code to join instead (shooter#157).
                    targets.push((start, Target::CreatePrivate));
                    let room = (width - 2.0 * left).min(470.0);
                    let field = (room - 152.0).min(300.0);
                    targets.push((Rect::new(left, row, field, FIELD_HEIGHT), Target::Code));
                    targets.push((
                        Rect::new(left + field + 12.0, row, 140.0, FIELD_HEIGHT),
                        Target::JoinPrivate,
                    ));
                    // Under it, for creating and joining alike, the player name, and beside it
                    // the bots a created match has.
                    let row = row + 66.0;
                    let half = (room - 10.0) / 2.0;
                    let each = (half - 6.0) / 2.0;
                    targets.push((Rect::new(left, row, half, 40.0), Target::Name));
                    let x = left + half + 10.0;
                    targets.push((Rect::new(x, row, each, 40.0), Target::Bots(false)));
                    targets.push((
                        Rect::new(x + each + 6.0, row, each, 40.0),
                        Target::Bots(true),
                    ));
                    return targets;
                }
                targets.push((start, Target::Start));
                // The handling the match is played with (shooter#223), under the count.
                // A fourth, Custom, once the handling panel saved one ([`crate::tuning`]).
                let choices: Vec<Target> = (0..Preset::ALL.len())
                    .map(Target::Handling)
                    .chain(self.prefs.custom.map(|_| Target::CustomHandling))
                    .collect();
                let room = (width - 2.0 * left).min(470.0);
                #[allow(clippy::cast_precision_loss)]
                let count = choices.len() as f32;
                let each = (room - 10.0 * (count - 1.0)) / count;
                targets.extend(choices.into_iter().enumerate().map(|(index, target)| {
                    #[allow(clippy::cast_precision_loss)]
                    let x = left + index as f32 * (each + 10.0);
                    (Rect::new(x, row, each, 40.0), target)
                }));
                // The mode Start plays (shooter#59), under the handling.
                let row = row + 66.0;
                let each = (room - 10.0) / 2.0;
                targets.extend((0..Mode::ALL.len()).map(|index| {
                    #[allow(clippy::cast_precision_loss)]
                    let x = left + index as f32 * (each + 10.0);
                    (Rect::new(x, row, each, 40.0), Target::Mode(index))
                }));
                targets
            }
            Screen::Settings => {
                let mut targets = vec![(self.back(), Target::Back)];
                let rows = self.settings_rows();
                targets.push((rows.control(0, 340.0), Target::Name));
                targets.push((rows.control(1, 48.0), Target::Slower));
                let faster = rows.control(1, 48.0);
                targets.push((
                    Rect::new(faster.x + 170.0, faster.y, 48.0, 48.0),
                    Target::Faster,
                ));
                // Credits shares the row: the rows fill a phone's height.
                let keys = rows.control(2, (rows.room - 124.0).min(340.0));
                targets.push((keys, Target::Controls));
                targets.push((
                    Rect::new(keys.x + keys.width + 12.0, keys.y, 112.0, keys.height),
                    Target::Credits,
                ));
                let row = rows.control(3, 380.0);
                let width = (row.width - 16.0) / 3.0;
                let mut x = row.x;
                for graphics in [Graphics::Standard, Graphics::Balanced, Graphics::Potato] {
                    targets.push((
                        Rect::new(x, row.y, width, row.height),
                        Target::Graphics(graphics),
                    ));
                    x += width + 8.0;
                }
                let row = rows.control(4, 380.0);
                let width = (row.width - 8.0) / 2.0;
                for (index, first) in [false, true].into_iter().enumerate() {
                    let x = if index == 0 {
                        row.x
                    } else {
                        row.x + width + 8.0
                    };
                    let rect = Rect::new(x, row.y, width, row.height);
                    targets.push((rect, Target::FirstPerson(first)));
                }
                targets.push((rows.control(5, 340.0), Target::Advanced));
                if self.advanced {
                    let wide = rows.room.min(520.0);
                    targets.push((rows.control(6, wide), Target::Url));
                    targets.push((rows.control(7, wide), Target::Certificate));
                    targets.push((rows.control(8, 220.0), Target::Connect));
                }
                targets
            }
            Screen::Credits => vec![(self.back(), Target::Back)],
            Screen::Balance => {
                let mut targets = vec![(self.back(), Target::Back)];
                targets.extend(
                    balance::layout(self.balance_place(), self.balance_tab, true)
                        .into_iter()
                        .map(|(rect, target)| (rect, Target::BalanceItem(target))),
                );
                targets
            }
            Screen::Controls => {
                let mut targets = vec![(self.back(), Target::Back)];
                targets.extend(
                    (0..REBINDABLE.len())
                        .filter(|&i| {
                            !self.prefs.keys.paired() || REBINDABLE[i] != crate::controls::AIM
                        })
                        .map(|index| (self.key_row(index).1, Target::Rebind(index))),
                );
                let (_, last) = self.key_row(REBINDABLE.len() - 1);
                let columns = self.key_columns();
                let y = if columns == 1 {
                    last.y + last.height + 14.0
                } else {
                    self.key_row(REBINDABLE.len().div_ceil(2) - 1).1.y + 48.0
                };
                let room = width - 2. * left;
                let stacked = room < 540.;
                targets.push((Rect::new(left, y, 300.0, 40.0), Target::MouseMode));
                let (x, y) = if stacked {
                    (left, y + 46.)
                } else {
                    (left + 312., y)
                };
                targets.push((Rect::new(x, y, 224.0, 40.0), Target::ResetKeys));
                targets
            }
        }
    }

    /// How many columns the Controls page lists its actions in.
    fn key_columns(&self) -> usize {
        if self.width() < KEY_COLUMNS { 1 } else { 2 }
    }

    /// Where the Controls page draws `index`'s title (its top left) and its key button.
    #[allow(clippy::cast_precision_loss)]
    fn key_row(&self, index: usize) -> (Vec2, Rect) {
        let left = self.left();
        let columns = self.key_columns();
        let per_column = REBINDABLE.len().div_ceil(columns);
        let (column, row) = (index / per_column, index % per_column);
        let (top, step, height, title, key) = if columns == 1 {
            let room = self.width() - 2.0 * left;
            (112.0, 26.0, 24.0, (room - 150.0).clamp(150.0, 300.0), 150.0)
        } else {
            (128.0, 44.0, 36.0, 300.0, 180.0)
        };
        let x = left + column as f32 * (title + key + 48.0);
        let y = top + row as f32 * step;
        (
            Vec2::new(x, y + (height - 16.0) / 2.0),
            Rect::new(x + title, y, key, height),
        )
    }

    /// The Back button of Practice and Settings.
    fn back(&self) -> Rect {
        Rect::new(self.left(), 28.0, 112.0, 40.0)
    }

    /// Practice's map cards (side by side) or rows (stacked), in [`PRACTICE_MAPS`]' order.
    fn cards(&self) -> Vec<Rect> {
        let left = self.left();
        let width = self.width();
        if width >= CARDS {
            let count = f32::from(u16::try_from(PRACTICE_MAPS.len()).unwrap());
            let card = ((width - 2.0 * left - (count - 1.) * CARD_GAP) / count).min(340.0);
            let height = (card - 16.0) * 9.0 / 16.0 + 112.0;
            (0..PRACTICE_MAPS.len())
                .map(|index| {
                    #[allow(clippy::cast_precision_loss)]
                    let x = left + index as f32 * (card + CARD_GAP);
                    Rect::new(x, 96.0, card, height)
                })
                .collect()
        } else {
            let columns = if width >= NARROW { 2 } else { 1 };
            let row = if columns == 2 {
                (width - 2. * left - CARD_GAP) * 0.5
            } else {
                width - 2. * left
            };
            // One column of eight maps leaves a phone just room for the match's controls below.
            let gap = if columns == 1 { 1.0 } else { 3.0 };
            (0..PRACTICE_MAPS.len())
                .map(|index| {
                    #[allow(clippy::cast_precision_loss)]
                    let y = 92.0 + (index / columns) as f32 * (ROW_HEIGHT + gap);
                    let x = if index % columns == 0 {
                        left
                    } else {
                        left + row + CARD_GAP
                    };
                    Rect::new(x, y, row, ROW_HEIGHT)
                })
                .collect()
        }
    }

    fn settings_rows(&self) -> SettingsRows {
        let left = self.left();
        if self.width() < NARROW {
            SettingsRows {
                label_x: left,
                control_x: left,
                top: 100.0,
                step: 69.0,
                label_above: true,
                room: self.width() - 2.0 * left,
            }
        } else {
            SettingsRows {
                label_x: left,
                control_x: left + 260.0,
                top: 112.0,
                step: 62.0,
                label_above: false,
                room: self.width() - left - 260.0 - left,
            }
        }
    }

    /// The item under the pointer.
    #[must_use]
    pub fn target(&self) -> Option<Target> {
        let at = self.pointer();
        self.targets()
            .into_iter()
            .find(|(rect, _)| rect.contains(at))
            .map(|(_, target)| target)
    }

    /// The primary button (a finger on a touch screen) went down or came up: an item acts when
    /// the button comes up on the one it went down on.
    pub fn mouse(&mut self, pressed: bool) -> Option<Choice> {
        let target = self.target();
        if pressed {
            self.pressed = target;
            // A click off the actions stops waiting for a key (the primary button is Fire's).
            if !matches!(target, Some(Target::Rebind(_))) {
                self.capturing = None;
            }
            // A click elsewhere ends typing, keeping what was typed.
            if self.editing.is_some()
                && !matches!(
                    target,
                    Some(Target::Name | Target::Url | Target::Certificate | Target::Code)
                )
            {
                self.commit();
            }
            return None;
        }
        let down = self.pressed.take();
        match target {
            Some(target) if down == Some(target) => self.act(target),
            _ => None,
        }
    }

    /// Another mouse button than the primary went down (its W3C index): the key the Controls
    /// page waits for, if it waits.
    pub fn mouse_button(&mut self, button: u16) {
        if self.capturing.is_some() {
            self.rebind(Stroke::Mouse(button));
        }
    }

    /// Binds the action the Controls page waits for to `stroke` and keeps it, or says why not
    /// (and waits on).
    fn rebind(&mut self, stroke: Stroke) {
        let Some(index) = self.capturing else {
            return;
        };
        match self.prefs.keys.bind(REBINDABLE[index], stroke) {
            Ok(()) => {
                self.capturing = None;
                self.notice = None;
                self.save();
            }
            Err(refused) => self.notice = Some(format!("{}: {refused}", stroke.label())),
        }
    }

    /// A key went down, typing `text` (natively): typing into a field, the key the Controls
    /// page waits for (Escape stops waiting), else Escape goes back a page, and Enter starts
    /// what the page offers.
    pub fn key(&mut self, code: KeyCode, text: Option<&str>) -> Option<Choice> {
        if self.capturing.is_some() {
            if code == KeyCode::Escape {
                self.capturing = None;
                self.notice = None;
            } else {
                self.rebind(Stroke::Key(code));
            }
            return None;
        }
        if self.editing.is_some() {
            match code {
                KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::Tab => self.commit(),
                KeyCode::Escape => self.editing = None,
                KeyCode::Backspace => {
                    self.draft.pop();
                }
                _ => {
                    let typed = text.unwrap_or_default();
                    if self.draft.chars().count() < typing::MOST as usize {
                        self.draft
                            .extend(typed.chars().filter(|character| !character.is_control()));
                    }
                }
            }
            self.selection = self.draft.len()..self.draft.len();
            return None;
        }
        match code {
            KeyCode::Escape | KeyCode::Backspace if self.screen != Screen::Main => {
                self.act(Target::Back)
            }
            KeyCode::Enter | KeyCode::NumpadEnter => match self.screen {
                Screen::Main => self.act(Target::PlayOnline),
                Screen::Online => self.act(Target::FindMatch),
                Screen::Practice => self.act(Target::Start),
                Screen::Private if self.code.is_empty() => self.act(Target::CreatePrivate),
                Screen::Private => self.act(Target::JoinPrivate),
                Screen::Settings | Screen::Controls | Screen::Credits | Screen::Balance => None,
            },
            KeyCode::ArrowLeft if self.practising() => {
                self.act(Target::Map(self.selected.saturating_sub(1)))
            }
            KeyCode::ArrowRight if self.practising() => self.act(Target::Map(
                (self.selected + 1).min(PRACTICE_MAPS.len() - 1),
            )),
            KeyCode::ArrowDown | KeyCode::Minus if self.practising() => self.act(Target::Fewer),
            KeyCode::ArrowUp | KeyCode::Equal if self.practising() => self.act(Target::More),
            _ => None,
        }
    }

    /// Does what `target` does.
    pub fn act(&mut self, target: Target) -> Option<Choice> {
        let infos = practice_maps();
        match target {
            Target::PlayOnline => {
                self.open(Screen::Online);
                if self.prefs.name.is_none() {
                    self.edit(Field::Name);
                }
            }
            // Once at a time.
            Target::FindMatch if self.online == Online::Finding => {}
            Target::FindMatch => {
                if !self.named() {
                    return None;
                }
                self.online = Online::Finding;
                self.notice = None;
                return Some(Choice::PlayOnline { bots: self.bots });
            }
            Target::Bots(bots) => self.bots = bots,
            Target::PlayOffline => {
                self.online = Online::Idle;
                self.notice = None;
                return Some(Choice::Play {
                    map: PLAY_ONLINE_MAP,
                    fighters: PLAY_ONLINE_FIGHTERS,
                    fallback: true,
                    handling: self.prefs.match_handling(),
                    balance: self.prefs.balance,
                    mode: Mode::Deathmatch,
                });
            }
            Target::Practice => self.open(Screen::Practice),
            Target::Workshop => return Some(Choice::Workshop),
            Target::PrivateMatch => self.open(Screen::Private),
            // Once at a time.
            Target::CreatePrivate | Target::JoinPrivate if self.private == Online::Finding => {}
            Target::CreatePrivate => {
                if !self.named() {
                    return None;
                }
                self.private = Online::Finding;
                self.notice = None;
                return Some(Choice::Private(crate::private::Ask::Create {
                    map: PRACTICE_MAPS[self.selected],
                    fighters: self.fighters(),
                    bots: self.bots,
                    balance: self.prefs.balance,
                }));
            }
            Target::Code => self.edit(Field::Code),
            Target::JoinPrivate => {
                self.commit();
                if self.code.is_empty() {
                    self.notice = Some("Enter the room code first".into());
                    return None;
                }
                if crate::private::normalise(&self.code).is_none() {
                    self.private = Online::Failed(String::new());
                    self.notice = Some(format!(
                        "Private match: {:?} is not a room code (8 letters and digits, like ABCD-2345)",
                        self.code
                    ));
                    return None;
                }
                if !self.named() {
                    return None;
                }
                self.private = Online::Finding;
                self.notice = None;
                return Some(Choice::Private(crate::private::Ask::Join {
                    code: self.code.clone(),
                }));
            }
            Target::Settings => self.open(Screen::Settings),
            // Controls and Credits are pages of Settings.
            Target::Back if matches!(self.screen, Screen::Controls | Screen::Credits) => {
                self.open(Screen::Settings);
            }
            Target::Back if self.screen == Screen::Balance => self.open(self.balance_from),
            Target::Back => self.open(Screen::Main),
            Target::Balance => {
                self.balance_from = self.screen;
                self.open(Screen::Balance);
            }
            Target::BalanceItem(balance::Target::Tab(tab)) => self.balance_tab = tab,
            Target::BalanceItem(target) => {
                if let Some(balance) = balance::changed(target, self.prefs.balance) {
                    self.set_balance(balance);
                }
            }
            Target::Map(index) => self.selected = index.min(PRACTICE_MAPS.len() - 1),
            Target::Fewer | Target::More => {
                let info = infos[self.selected];
                let fighters = &mut self.fighters[self.selected];
                *fighters = if target == Target::More {
                    fighters.saturating_add(1)
                } else {
                    fighters.saturating_sub(1)
                }
                .clamp(info.fewest, info.most);
            }
            Target::Start => {
                return Some(Choice::Play {
                    map: PRACTICE_MAPS[self.selected],
                    fighters: self.fighters(),
                    fallback: false,
                    handling: self.prefs.match_handling(),
                    balance: self.prefs.balance,
                    mode: self.prefs.mode,
                });
            }
            Target::Handling(index) => {
                self.prefs.handling = Preset::ALL[index.min(Preset::ALL.len() - 1)];
                self.prefs.custom_chosen = false;
                self.save();
            }
            Target::CustomHandling => {
                self.prefs.custom_chosen = self.prefs.custom.is_some();
                self.save();
            }
            Target::Mode(index) => {
                self.prefs.mode = Mode::ALL[index.min(Mode::ALL.len() - 1)];
                self.save();
            }
            Target::Name => self.edit(Field::Name),
            Target::Url => self.edit(Field::Url),
            Target::Certificate => self.edit(Field::Certificate),
            Target::Slower | Target::Faster => {
                self.prefs
                    .step_sensitivity(if target == Target::Faster { 1 } else { -1 });
                self.save();
            }
            Target::Graphics(graphics) => {
                self.prefs.graphics = graphics;
                self.prefs.graphics_chosen = true;
                self.save();
            }
            Target::FirstPerson(first) => {
                self.prefs.first_person = first;
                self.save();
            }
            Target::Advanced => self.advanced = !self.advanced,
            Target::Connect => return self.connect(),
            Target::Controls => self.open(Screen::Controls),
            Target::Credits => self.open(Screen::Credits),
            Target::Rebind(index) => {
                self.capturing = Some(index.min(REBINDABLE.len() - 1));
                self.notice = None;
            }
            Target::MouseMode => match self.prefs.keys.cycle_mouse() {
                Ok(()) => {
                    self.notice = None;
                    self.save();
                }
                Err(reason) => {
                    self.notice = Some(format!("Right mouse {reason}. Rebind it first."))
                }
            },
            Target::ResetKeys => {
                self.prefs.keys.reset();
                self.save();
            }
        }
        None
    }

    fn open(&mut self, screen: Screen) {
        self.commit();
        self.screen = screen;
        self.notice = None;
        self.capturing = None;
    }

    fn save(&mut self) {
        if let Err(error) = self.prefs.save(self.store.as_ref()) {
            crate::log(&format!("could not keep the settings: {error}"));
        }
    }

    /// What `field` holds.
    fn value(&self, field: Field) -> String {
        match field {
            Field::Name => self.prefs.name.clone().unwrap_or_default(),
            Field::Url => self.url.clone(),
            Field::Certificate => self.certificate.clone(),
            Field::Code => self.code.clone(),
        }
    }

    /// Starts typing into `field`, in place (in the browser through the page's unseen input,
    /// [`crate::typing`]).
    fn edit(&mut self, field: Field) {
        self.commit();
        self.draft = self.value(field);
        self.selection = self.draft.len()..self.draft.len();
        self.editing = Some(field);
        #[cfg(target_arch = "wasm32")]
        {
            let (target, label) = match field {
                Field::Name => (Target::Name, "Player name"),
                Field::Url => (Target::Url, "Hosted match URL"),
                Field::Certificate => (Target::Certificate, "Certificate SHA-256"),
                Field::Code => (Target::Code, "Room code"),
            };
            let picture = Vec2::new(self.width(), 720.0);
            let over = self
                .targets()
                .into_iter()
                .find(|(_, item)| *item == target)
                .map(|(rect, _)| {
                    [
                        Vec2::new(rect.x, rect.y) / picture,
                        Vec2::new(rect.width, rect.height) / picture,
                    ]
                })
                .unwrap_or_default();
            crate::web::type_into(label, &self.draft, over);
        }
    }

    /// Takes what the page's input holds; whether a field is typed into at all.
    pub fn typed(&mut self, typed: Typed) -> bool {
        if self.editing.is_none() {
            return false;
        }
        self.draft = typed.text;
        self.selection = typed.selection;
        match typed.end {
            None => {}
            Some(End::Escape) => self.editing = None,
            Some(End::Enter | End::Away) => self.commit(),
        }
        true
    }

    /// Keeps what was typed into the field being edited.
    fn commit(&mut self) {
        if let Some(field) = self.editing.take() {
            let typed = std::mem::take(&mut self.draft);
            self.set(field, &typed);
        }
    }

    fn set(&mut self, field: Field, typed: &str) {
        match field {
            Field::Name => {
                self.prefs.set_name(typed);
                self.save();
                if self.prefs.name.is_some() && self.notice.as_deref() == Some(NAME_NEEDED) {
                    self.notice = None;
                }
            }
            Field::Url => typed.trim().clone_into(&mut self.url),
            Field::Certificate => typed.trim().clone_into(&mut self.certificate),
            Field::Code => typed.trim().clone_into(&mut self.code),
        }
    }

    /// The advanced connection's Connect: the URL (and, in the browser, a certificate hash that
    /// is one) checked before anything connects.
    fn connect(&mut self) -> Option<Choice> {
        self.commit();
        if self.url.is_empty() {
            self.notice = Some("Enter the hosted match's URL first".into());
            return None;
        }
        if cfg!(target_arch = "wasm32")
            && !self.certificate.is_empty()
            && crate::parse_hash(&self.certificate).is_none()
        {
            self.notice = Some("The certificate is not a SHA-256 in hex".into());
            return None;
        }
        if !self.named() {
            return None;
        }
        Some(Choice::Connect {
            url: self.url.clone(),
            certificate: self.certificate.clone(),
        })
    }

    /// What the menu shows, for scripted checks of the page (`window.shooterMenu`): the page,
    /// where every item is (the window's pixels), Practice's choice and the preferences.
    #[must_use]
    pub fn readout(&self) -> String {
        let info = practice_maps()[self.selected];
        let targets: Vec<_> = self
            .targets()
            .into_iter()
            .map(|(rect, target)| {
                let at = self.window_pixels(rect.centre());
                serde_json::json!({
                    "name": target.name(),
                    "at": [at.x.round(), at.y.round()],
                })
            })
            .collect();
        serde_json::json!({
            "screen": format!("{:?}", self.screen),
            "map": info.map.as_str(),
            "fighters": self.fighters(),
            "range": [info.fewest, info.most],
            "name": self.prefs.name,
            "sensitivity": self.prefs.sensitivity,
            "graphics": self.prefs.graphics.name(),
            "graphicsPending": self.graphics_pending,
            "firstPerson": self.prefs.first_person,
            "handling": if self.prefs.custom_chosen && self.prefs.custom.is_some() {
                "custom"
            } else {
                self.prefs.handling.as_str()
            },
            "mode": self.prefs.mode.as_str(),
            "balance": self.prefs.balance.text(),
            "advanced": self.advanced,
            "keys": REBINDABLE
                .iter()
                .map(|action| ((*action).to_owned(), self.prefs.keys.label(action).into()))
                .collect::<serde_json::Map<String, serde_json::Value>>(),
            "capturing": self.capturing.map(|index| REBINDABLE[index]),
            "editing": self.editing.map(|field| format!("{field:?}")),
            "notice": self.notice,
            "online": match &self.online {
                Online::Idle => "idle",
                Online::Finding => "finding",
                Online::Failed(_) => "failed",
            },
            "private": match &self.private {
                Online::Idle => "idle",
                Online::Finding => "working",
                Online::Failed(_) => "failed",
            },
            "code": self.code,
            "bots": self.bots,
            "robot": self.robot,
            "targets": targets,
        })
        .to_string()
    }

    /// The menu's items for a `width` × `height` frame, over the live view; `previews` the maps'
    /// (once the GPU is up), `note` what is still loading.
    pub fn frame(
        &mut self,
        width: u32,
        height: u32,
        previews: Option<&Previews>,
        note: Option<&str>,
    ) -> Vec<Item> {
        self.size = (width.max(1), height.max(1));
        let mut painter = Painter {
            quads: Vec::with_capacity(2_048),
            scale: self.scale(),
        };
        let hovered = self.target();
        match self.screen {
            Screen::Main => self.draw_main(&mut painter, hovered),
            Screen::Online => self.draw_online(&mut painter, hovered),
            Screen::Practice | Screen::Private => {
                self.draw_practice(&mut painter, hovered, previews);
            }
            Screen::Settings => self.draw_settings(&mut painter, hovered),
            Screen::Controls => self.draw_controls(&mut painter, hovered),
            Screen::Credits => self.draw_credits(&mut painter, hovered),
            Screen::Balance => self.draw_balance(&mut painter, hovered),
        }
        let left = self.left();
        let bottom = 720.0 - 40.0;
        if let Some(notice) = &self.notice {
            let y = match self.screen {
                // On the main page under the robot line.
                Screen::Main => bottom + 4.0,
                Screen::Online => 500.0,
                // A phone's rows reach the bottom: under the title instead.
                Screen::Private if self.width() < NARROW => 72.0,
                _ => bottom - 26.0,
            };
            painter.label(left, y, 2.0, notice, srgb(RED, 1.0));
        }
        if let Some(note) = note {
            painter.label_right(self.width() - 24.0, bottom, 1.6, note, srgb(MUTED, 1.0));
        }
        painter.quads
    }

    /// The shade behind the page's column, fading out over the live view.
    fn shade(&self, painter: &mut Painter, column: f32) {
        let width = (self.left() + column + 48.0).min(self.width());
        painter.rect(0.0, 0.0, width, 720.0, srgb(SHADOW, 0.74));
        for step in 0..24 {
            #[allow(clippy::cast_precision_loss)]
            let step = step as f32;
            painter.rect(
                width + step * 4.0,
                0.0,
                4.0,
                720.0,
                srgb(SHADOW, 0.74 * (1.0 - (step + 1.0) / 25.0)),
            );
        }
    }

    fn draw_main(&self, painter: &mut Painter, hovered: Option<Target>) {
        let left = self.left();
        let targets = self.targets();
        let column = targets.first().map_or(420.0, |(rect, _)| rect.width);
        self.shade(painter, column);
        painter.text(left, 64.0, 6.0, "Shooter", srgb(PALE, 1.0));
        painter.rect(left, 118.0, 56.0, 4.0, srgb(ORANGE, 1.0));
        painter.text(left, 132.0, 2.0, "Robot arena deathmatch", srgb(MUTED, 1.0));
        let online = match &self.online {
            Online::Finding => "Finding a public match...",
            _ => "Public matches on moenarch.com against other players",
        };
        for (rect, target) in targets {
            let (title, detail, look) = match target {
                Target::PlayOnline => ("Play Online", online, Look::Strong),
                Target::Practice => ("Practice", "Choose an arena and face bots", Look::Normal),
                Target::Workshop => ("Robot Workshop", "Build and tune your robot", Look::Normal),
                Target::PrivateMatch => (
                    "Private Match",
                    "Create one for friends, or join with a code",
                    Look::Normal,
                ),
                _ => (
                    "Settings",
                    "Name, mouse, controls, developer connection",
                    Look::Normal,
                ),
            };
            entry(painter, rect, title, detail, hovered == Some(target), look);
        }
        if !self.robot.is_empty() {
            painter.label(left, 720.0 - 66.0, 2.0, &self.robot, srgb(PALE, 0.9));
        }
    }

    /// Play Online's page: the player name, who to play against, and the match to find; Play
    /// Offline once none could be joined.
    fn draw_online(&self, painter: &mut Painter, hovered: Option<Target>) {
        let left = self.left();
        self.shade(painter, 420.0);
        self.header(painter, hovered, "Play Online");
        for (rect, target) in self.targets() {
            let lit = hovered == Some(target);
            match target {
                Target::Name => {
                    let label = "Player name (needed online)";
                    painter.text(left, rect.y - 24.0, 2.0, label, srgb(MUTED, 1.0));
                    let name = self.prefs.name.as_deref();
                    self.field(painter, rect, Field::Name, name, "Enter your name", lit);
                }
                Target::Bots(bots) => {
                    if !bots {
                        painter.text(left, rect.y - 24.0, 2.0, "Opponents", srgb(MUTED, 1.0));
                        let line = if self.bots {
                            "Bots fill the slots nobody holds"
                        } else {
                            "No bots: you may wait for others to join"
                        };
                        painter.text(left, rect.y + 58.0, 1.8, line, srgb(MUTED, 1.0));
                    }
                    let label = if bots { "With bots" } else { "Players only" };
                    button(painter, rect, label, lit, self.bots == bots);
                }
                Target::FindMatch => {
                    let label = if self.online == Online::Finding {
                        "Finding a match..."
                    } else {
                        "Find a match"
                    };
                    button(painter, rect, label, lit, true);
                }
                Target::PlayOffline => {
                    let detail = format!(
                        "Not online · bots only · {} · {PLAY_ONLINE_FIGHTERS} fighters",
                        map_name(PLAY_ONLINE_MAP)
                    );
                    entry(painter, rect, "Play Offline", &detail, lit, Look::Normal);
                }
                _ => {}
            }
        }
    }

    /// A page's Back button and title.
    fn header(&self, painter: &mut Painter, hovered: Option<Target>, title: &str) {
        let back = self.back();
        button(painter, back, "Back", hovered == Some(Target::Back), false);
        painter.text(
            back.x + back.width + 24.0,
            32.0,
            4.0,
            title,
            srgb(PALE, 1.0),
        );
    }

    fn draw_practice(
        &self,
        painter: &mut Painter,
        hovered: Option<Target>,
        previews: Option<&Previews>,
    ) {
        let left = self.left();
        painter.rect(0.0, 0.0, self.width(), 720.0, srgb(SHADOW, 0.45));
        let private = self.screen == Screen::Private;
        self.header(
            painter,
            hovered,
            if private { "Private Match" } else { "Practice" },
        );
        // A narrow page's notice takes this line.
        if private && (self.notice.is_none() || self.width() >= NARROW) {
            painter.text(
                self.back().x + self.back().width + 24.0,
                70.0,
                1.6,
                "On the public host · anyone with the code can join",
                srgb(MUTED, 1.0),
            );
        }
        let targets = self.targets();
        let side_by_side = self.width() >= CARDS;
        for (rect, target) in &targets {
            let Target::Map(index) = *target else {
                continue;
            };
            let info = practice_maps()[index];
            let chosen = index == self.selected;
            let lit = hovered == Some(*target);
            painter.round_rect(
                rect.x,
                rect.y,
                rect.width,
                rect.height,
                10.0,
                srgb(GRAPHITE, if lit { 0.96 } else { 0.88 }),
            );
            if chosen {
                painter.frame(
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    2.0,
                    srgb(ORANGE, 1.0),
                );
            }
            let picture = if side_by_side {
                Rect::new(
                    rect.x + 8.0,
                    rect.y + 8.0,
                    rect.width - 16.0,
                    (rect.width - 16.0) * 9.0 / 16.0,
                )
            } else {
                Rect::new(rect.x + 7.0, rect.y + 2.0, 57.0, 32.0)
            };
            if let Some(previews) = previews {
                image(painter, picture, previews.textures[index]);
            }
            let (text_x, text_y) = if side_by_side {
                (rect.x + 16.0, picture.y + picture.height + 12.0)
            } else {
                (picture.x + picture.width + 10.0, rect.y + 2.0)
            };
            let (w, h) = info.dimensions;
            let size = if w == h {
                format!("{w} m")
            } else {
                format!("{w} × {h} m")
            };
            painter.text(
                text_x,
                text_y,
                if side_by_side {
                    (rect.width / 85.).min(2.15)
                } else {
                    1.8
                },
                map_name(info.map),
                srgb(PALE, 1.0),
            );
            let count = format!("{}–{} fighters", info.fewest, info.most);
            if side_by_side {
                painter.text(
                    text_x,
                    text_y + 28.0,
                    1.6,
                    &format!("{} · {size}", info.class()),
                    srgb(MUTED, 1.0),
                );
                painter.text(
                    text_x,
                    text_y + 49.0,
                    1.8,
                    &count,
                    srgb(if chosen { ORANGE } else { MUTED }, 1.0),
                );
            } else {
                painter.text(
                    text_x,
                    text_y + 17.0,
                    1.5,
                    &format!("{size} · {count}"),
                    srgb(MUTED, 1.0),
                );
            }
        }
        // How many fight, the person included, and Start.
        let info = practice_maps()[self.selected];
        let fighters = self.fighters();
        for (rect, target) in &targets {
            match target {
                Target::Fewer => {
                    painter.text(left, rect.y - 26.0, 2.0, "Fighters", srgb(MUTED, 1.0));
                    button(painter, *rect, "-", hovered == Some(*target), false);
                    let value = fighters.to_string();
                    let cell = painter.snap_cell(4.0);
                    let centre = rect.x + 48.0 + 51.0;
                    painter.text(
                        centre - text_width(&value, cell) / 2.0,
                        rect.y + 6.0,
                        4.0,
                        &value,
                        srgb(PALE, 1.0),
                    );
                    let bots = fighters.saturating_sub(1);
                    let line = if private {
                        format!(
                            "Slots for you {} · {} to {}",
                            if self.bots {
                                "and friends, bots in the rest"
                            } else {
                                "and friends"
                            },
                            info.fewest,
                            info.most
                        )
                    } else {
                        format!(
                            "You + {bots} {} · {} to {}",
                            if bots == 1 { "bot" } else { "bots" },
                            info.fewest,
                            info.most
                        )
                    };
                    painter.text(left, rect.y + 58.0, 1.8, &line, srgb(MUTED, 1.0));
                }
                Target::More => button(painter, *rect, "+", hovered == Some(*target), false),
                Target::Balance => {
                    let label = match self.prefs.balance.changed().count() {
                        0 => "Balance".to_owned(),
                        changed => format!("Balance · {changed}"),
                    };
                    button(painter, *rect, &label, hovered == Some(*target), false);
                }
                Target::Handling(index) => {
                    let preset = Preset::ALL[*index];
                    if *index == 0 {
                        painter.text(
                            left,
                            rect.y - 22.0,
                            2.0,
                            "Handling (everyone in the match)",
                            srgb(MUTED, 1.0),
                        );
                    }
                    button(
                        painter,
                        *rect,
                        preset_name(preset),
                        hovered == Some(*target),
                        !self.prefs.custom_chosen && self.prefs.handling == preset,
                    );
                }
                Target::CustomHandling => button(
                    painter,
                    *rect,
                    "Custom",
                    hovered == Some(*target),
                    self.prefs.custom_chosen,
                ),
                Target::Mode(index) => {
                    let mode = Mode::ALL[*index];
                    if *index == 0 {
                        painter.text(left, rect.y - 22.0, 2.0, "Mode", srgb(MUTED, 1.0));
                    }
                    button(
                        painter,
                        *rect,
                        mode_name(mode),
                        hovered == Some(*target),
                        self.prefs.mode == mode,
                    );
                }
                Target::Start => button(
                    painter,
                    *rect,
                    &format!("Start · {}", map_name(info.map)),
                    hovered == Some(*target),
                    true,
                ),
                Target::CreatePrivate => button(
                    painter,
                    *rect,
                    &if self.private == Online::Finding {
                        "Working...".to_owned()
                    } else {
                        format!("Create · {}", map_name(info.map))
                    },
                    hovered == Some(*target),
                    true,
                ),
                Target::Code => {
                    painter.text(
                        left,
                        rect.y - 22.0,
                        2.0,
                        "Or join with a room code",
                        srgb(MUTED, 1.0),
                    );
                    let code = (!self.code.is_empty()).then_some(self.code.as_str());
                    self.field(
                        painter,
                        *rect,
                        Field::Code,
                        code,
                        "ABCD-2345",
                        hovered == Some(*target),
                    );
                }
                Target::JoinPrivate => button(
                    painter,
                    *rect,
                    "Join",
                    hovered == Some(*target),
                    !self.code.is_empty(),
                ),
                Target::Name => {
                    let label = "Player name";
                    painter.text(left, rect.y - 22.0, 2.0, label, srgb(MUTED, 1.0));
                    self.field(
                        painter,
                        *rect,
                        Field::Name,
                        self.prefs.name.as_deref(),
                        "Enter it",
                        hovered == Some(*target),
                    );
                }
                Target::Bots(bots) => {
                    if !bots {
                        let label = "New match with";
                        painter.text(rect.x, rect.y - 22.0, 2.0, label, srgb(MUTED, 1.0));
                    }
                    button(
                        painter,
                        *rect,
                        if *bots { "Bots" } else { "No bots" },
                        hovered == Some(*target),
                        self.bots == *bots,
                    );
                }
                _ => {}
            }
        }
    }

    fn draw_settings(&self, painter: &mut Painter, hovered: Option<Target>) {
        let rows = self.settings_rows();
        let column = if rows.label_above {
            self.width()
        } else {
            860.0
        };
        self.shade(painter, column);
        self.header(painter, hovered, "Settings");
        let name = self.prefs.name.clone();
        let sensitivity = format!("{} %", self.prefs.sensitivity);
        for (rect, target) in self.targets() {
            let lit = hovered == Some(target);
            match target {
                Target::Credits => button(painter, rect, "Credits", lit, false),
                Target::Name => {
                    rows.label(painter, 0, "Name (online)");
                    self.field(
                        painter,
                        rect,
                        Field::Name,
                        name.as_deref(),
                        "Not set: needed to play online",
                        lit,
                    );
                }
                Target::Slower => {
                    rows.label(painter, 1, "Look sensitivity");
                    button(painter, rect, "-", lit, false);
                    let cell = painter.snap_cell(3.0);
                    let centre = rect.x + 48.0 + 61.0;
                    painter.text(
                        centre - text_width(&sensitivity, cell) / 2.0,
                        rect.y + 12.0,
                        3.0,
                        &sensitivity,
                        srgb(PALE, 1.0),
                    );
                }
                Target::Faster => button(painter, rect, "+", lit, false),
                Target::Controls => {
                    rows.label(painter, 2, "Controls");
                    let rebound = if self.prefs.keys.is_default() {
                        "Keys and buttons"
                    } else {
                        "Keys and buttons (changed)"
                    };
                    button(painter, rect, rebound, lit, false);
                }
                Target::Graphics(graphics) => {
                    if graphics == Graphics::Standard {
                        rows.label(painter, 3, "Graphics");
                    }
                    button(
                        painter,
                        rect,
                        graphics.name(),
                        lit,
                        self.prefs.graphics == graphics,
                    );
                }
                Target::FirstPerson(first) => {
                    if !first {
                        rows.label(painter, 4, "View");
                    }
                    let name = if first {
                        "First person"
                    } else {
                        "Third person"
                    };
                    button(painter, rect, name, lit, self.prefs.first_person == first);
                }
                Target::Advanced => {
                    rows.label(painter, 5, "Advanced");
                    let label = if self.advanced {
                        "Hide developer connection"
                    } else {
                        "Developer connection"
                    };
                    button(painter, rect, label, lit, false);
                }
                Target::Url => {
                    rows.label(painter, 6, "Match URL");
                    let url = (!self.url.is_empty()).then_some(self.url.as_str());
                    self.field(
                        painter,
                        rect,
                        Field::Url,
                        url,
                        "https://host:4433/shooter/matches/dm",
                        lit,
                    );
                }
                Target::Certificate => {
                    rows.label(painter, 7, "Certificate");
                    let placeholder = if cfg!(target_arch = "wasm32") {
                        "SHA-256 of a development host's (optional)"
                    } else {
                        "PEM file of a development host's (optional)"
                    };
                    let certificate =
                        (!self.certificate.is_empty()).then_some(self.certificate.as_str());
                    self.field(
                        painter,
                        rect,
                        Field::Certificate,
                        certificate,
                        placeholder,
                        lit,
                    );
                }
                Target::Connect => {
                    button(painter, rect, "Connect", lit, !self.url.is_empty());
                    painter.text(
                        rect.x + rect.width + 16.0,
                        rect.y + 16.0,
                        1.8,
                        "Joins a match on a host you run (scripts/dev.sh)",
                        srgb(MUTED, 1.0),
                    );
                }
                _ => {}
            }
        }
    }

    /// Settings' Controls page (shooter#74): every rebindable action and the key or button it is
    /// on, one waiting for a key while it is chosen, and the way back to the defaults.
    fn draw_controls(&self, painter: &mut Painter, hovered: Option<Target>) {
        let column = if self.key_columns() == 1 {
            self.width()
        } else {
            1_080.0
        };
        self.shade(painter, column);
        self.header(painter, hovered, "Controls");
        let notes: &[&str] = if self.key_columns() == 1 {
            &["Click one, press its new key or button"]
        } else {
            &[
                "Click an action, then press its new key or mouse button (Escape keeps it).",
                "Auto pairs twin SMGs. Press Z in a match to switch between dual hip fire and single with aim.",
            ]
        };
        for (line, note) in notes.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let y = 80.0 + line as f32 * 18.0;
            painter.text(self.left(), y, 1.6, note, srgb(MUTED, 1.0));
        }
        if self.prefs.keys.paired()
            && let Some(index) = REBINDABLE.iter().position(|&id| id == crate::controls::AIM)
        {
            let (at, rect) = self.key_row(index);
            painter.text(at.x, at.y, 1.8, "Precision aim", srgb(MUTED, 1.0));
            painter.text(rect.x, at.y, 1.8, "Hip fire only", srgb(MUTED, 1.0));
        }
        for (rect, target) in self.targets() {
            let lit = hovered == Some(target);
            match target {
                Target::Rebind(index) => {
                    let action = REBINDABLE[index];
                    let (at, _) = self.key_row(index);
                    painter.text(at.x, at.y, 1.8, key_title(action), srgb(PALE, 1.0));
                    let waiting = self.capturing == Some(index);
                    let label = if waiting {
                        "Press a key".to_owned()
                    } else {
                        self.prefs.keys.label(action)
                    };
                    button(painter, rect, &label, lit, waiting);
                }
                Target::MouseMode => {
                    let paired = self.prefs.keys.paired();
                    button(
                        painter,
                        rect,
                        match self.prefs.keys.preference() {
                            Some(true) => "Mouse  /  Guns 1 + 2",
                            Some(false) => "Mouse  /  Held gun",
                            None => "Mouse  /  Auto",
                        },
                        lit,
                        paired,
                    );
                }
                Target::ResetKeys => {
                    button(painter, rect, "Reset to defaults", lit, false);
                }
                _ => {}
            }
        }
    }

    /// The Balance page ([`crate::balance`]): the numbers of the matches the person hosts.
    fn draw_balance(&self, painter: &mut Painter, hovered: Option<Target>) {
        let place = self.balance_place();
        self.shade(painter, place.width);
        self.header(painter, hovered, "Balance");
        painter.text(
            self.back().x + self.back().width + 24.0,
            70.0,
            1.6,
            "For Practice and private matches you create",
            srgb(MUTED, 1.0),
        );
        let on = match hovered {
            Some(Target::BalanceItem(target)) => Some(target),
            _ => None,
        };
        balance::draw(
            painter,
            place,
            self.balance_tab,
            &self.prefs.balance,
            on,
            true,
        );
    }

    /// Settings' Credits page: the recordings the sounds are made of, then the kits and the font.
    fn draw_credits(&self, painter: &mut Painter, hovered: Option<Target>) {
        self.shade(painter, 480.0);
        self.header(painter, hovered, "Credits");
        let mut y = 100.0;
        for (heading, credits) in CREDITS {
            painter.text(self.left(), y, 2.0, heading, srgb(ORANGE, 1.0));
            y += 28.0;
            for (title, author) in credits {
                painter.text(self.left(), y, 2.0, title, srgb(PALE, 1.0));
                painter.text(self.left(), y + 20.0, 1.6, author, srgb(MUTED, 1.0));
                y += 44.0;
            }
            y += 14.0;
        }
    }

    /// A text field: what it holds (or, muted, `placeholder`), the draft with a caret while it
    /// is typed into.
    fn field(
        &self,
        painter: &mut Painter,
        rect: Rect,
        field: Field,
        value: Option<&str>,
        placeholder: &str,
        lit: bool,
    ) {
        let editing = self.editing == Some(field);
        painter.round_rect(
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            6.0,
            srgb(GRAPHITE, 0.92),
        );
        let edge = if editing {
            srgb(ORANGE, 1.0)
        } else if lit {
            srgb(PALE, 0.8)
        } else {
            srgb(STEEL, 1.0)
        };
        painter.frame(rect.x, rect.y, rect.width, rect.height, 1.5, edge);
        let cell = 2.0;
        let room = rect.width - 24.0;
        let (text, colour) = if editing {
            (self.draft.as_str(), srgb(PALE, 1.0))
        } else {
            match value {
                Some(value) => (value, srgb(PALE, 1.0)),
                None => (placeholder, srgb(MUTED, 1.0)),
            }
        };
        let selection = if editing {
            self.selection.clone()
        } else {
            text.len()..text.len()
        };
        let snapped = painter.snap_cell(cell);
        let shown = typing::shown(text, selection.end, room, |text| text_width(text, snapped));
        let x = rect.x + 12.0;
        if editing {
            let at = |byte: usize| text_width(&text[shown.start..byte.max(shown.start)], snapped);
            let (from, to) = (at(selection.start), at(selection.end));
            let (top, height) = (rect.y + 11.0, rect.height - 22.0);
            if from < to {
                painter.rect(x + from, top, to - from, height, srgb(ORANGE, 0.4));
            }
            painter.rect(x + to + 1.0, top, 2.0, height, srgb(ORANGE, 1.0));
        }
        painter.text(x, rect.y + 15.0, cell, &text[shown], colour);
    }
}

/// Where Settings' rows are.
struct SettingsRows {
    label_x: f32,
    control_x: f32,
    top: f32,
    step: f32,
    /// Narrow: each row's label above its control.
    label_above: bool,
    /// The width left for a control.
    room: f32,
}

impl SettingsRows {
    #[allow(clippy::cast_precision_loss)]
    fn control(&self, row: usize, width: f32) -> Rect {
        let y = self.top + row as f32 * self.step + if self.label_above { 24.0 } else { 0.0 };
        let height = if width <= 48.0 { 48.0 } else { FIELD_HEIGHT };
        Rect::new(self.control_x, y, width.min(self.room), height)
    }

    #[allow(clippy::cast_precision_loss)]
    fn label(&self, painter: &mut Painter, row: usize, text: &str) {
        let y = self.top + row as f32 * self.step + if self.label_above { 0.0 } else { 14.0 };
        painter.text(self.label_x, y, 2.0, text, srgb(MUTED, 1.0));
    }
}

/// How a main page entry looks.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Look {
    /// The primary action: filled orange.
    Strong,
    Normal,
    /// Shown, not available.
    Disabled,
}

/// A main page entry: its title and, smaller, what it does.
fn entry(painter: &mut Painter, rect: Rect, title: &str, detail: &str, lit: bool, look: Look) {
    let (fill, title_colour, detail_colour) = match look {
        Look::Strong => (
            srgb(ORANGE, if lit { 1.0 } else { 0.9 }),
            srgb(GRAPHITE, 1.0),
            srgb(GRAPHITE, 0.8),
        ),
        Look::Normal => (
            srgb(if lit { STEEL } else { GRAPHITE }, 0.92),
            srgb(PALE, 1.0),
            srgb(MUTED, 1.0),
        ),
        Look::Disabled => (srgb(GRAPHITE, 0.6), srgb(MUTED, 0.8), srgb(MUTED, 0.8)),
    };
    painter.round_rect(rect.x, rect.y, rect.width, rect.height, 8.0, fill);
    if look == Look::Normal && lit {
        painter.round_rect(
            rect.x,
            rect.y + 10.0,
            4.0,
            rect.height - 20.0,
            2.0,
            srgb(ORANGE, 1.0),
        );
    }
    painter.text(rect.x + 20.0, rect.y + 10.0, 3.0, title, title_colour);
    painter.text(rect.x + 20.0, rect.y + 38.0, 1.6, detail, detail_colour);
    if look == Look::Disabled {
        painter.text_right(
            rect.x + rect.width - 16.0,
            rect.y + 14.0,
            1.6,
            "Later",
            srgb(ORANGE, 0.9),
        );
    }
}

// A portrait screen can leave less room than a full-size preset label.
// Use the largest half-pixel cell that fits, as Painter::text will snap it.
fn button_text(painter: &Painter, rect: Rect, label: &str) -> (f32, f32) {
    let cell = painter.snap_cell(if rect.height >= 48.0 { 3.0 } else { 2.4 });
    let width = text_width(label, cell);
    let room = rect.width - 8.0;
    if width <= room || width == 0.0 {
        return (cell, width);
    }
    let half_pixels = 2.0 * painter.scale;
    let fitted = (cell * half_pixels * room / width).floor().max(1.0) / half_pixels;
    (fitted, text_width(label, fitted))
}

/// A button with an orange fill when selected.
pub(crate) fn button(painter: &mut Painter, rect: Rect, label: &str, lit: bool, strong: bool) {
    let fill = match (strong, lit) {
        (true, true) => srgb(ORANGE, 1.0),
        (true, false) => srgb(ORANGE, 0.88),
        (false, true) => srgb(STEEL, 1.0),
        (false, false) => srgb(GRAPHITE, 0.9),
    };
    painter.round_rect(rect.x, rect.y, rect.width, rect.height, 6.0, fill);
    if !strong {
        painter.frame(
            rect.x,
            rect.y,
            rect.width,
            rect.height,
            1.0,
            srgb(STEEL, 1.0),
        );
    }
    let (cell, width) = button_text(painter, rect, label);
    let colour = if strong { GRAPHITE } else { PALE };
    painter.text(
        rect.x + (rect.width - width) / 2.0,
        rect.y + (rect.height - 7.0 * cell) / 2.0,
        cell,
        label,
        srgb(colour, 1.0),
    );
}

/// `texture` stretched over `rect` (layout units), snapped to whole pixels.
fn image(painter: &mut Painter, rect: Rect, texture: TextureId) {
    let snap = |value: f32| (value * painter.scale).round();
    let (left, top) = (snap(rect.x), snap(rect.y));
    painter.quads.push(Item::Image {
        position: Vec2::new(left, top),
        size: Vec2::new(
            snap(rect.x + rect.width) - left,
            snap(rect.y + rect.height) - top,
        ),
        radius: 6.0 * painter.scale,
        texture,
        color: Vec4::ONE,
    });
}

/// The main page's robot line for the active `build`: the save it was readied as (`saved`,
/// shooter#155), else the named loadout it is, else a custom build.
#[must_use]
pub fn robot_line(build: &shooter_sim::Assembly, saved: Option<&str>) -> String {
    let parts = build.parts().len();
    if let Some(name) = saved {
        return format!("Your robot: {name}, {parts} parts");
    }
    shooter_sim::robot::LOADOUTS
        .iter()
        .find(|(_, loadout)| loadout == build)
        .map_or_else(
            || format!("Your robot: custom build, {parts} parts"),
            |(name, _)| format!("Your robot: {name} loadout, {parts} parts"),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::MemoryPrefs;

    /// A menu of someone who has a name.
    fn menu() -> Menu {
        let mut menu = Menu::new(Rc::new(MemoryPrefs::default()));
        menu.prefs.set_name("Ada");
        menu.frame(1280, 720, None, None);
        menu
    }

    /// Clicks `target` (down and up on its middle).
    fn click(menu: &mut Menu, target: Target) -> Option<Choice> {
        let (rect, _) = menu
            .targets()
            .into_iter()
            .find(|(_, at)| *at == target)
            .unwrap_or_else(|| panic!("{target:?} is not on {:?}", menu.screen));
        let at = menu.window_pixels(rect.centre());
        menu.cursor_moved(at.x, at.y);
        assert_eq!(menu.target(), Some(target));
        assert_eq!(menu.mouse(true), None);
        let choice = menu.mouse(false);
        menu.frame(menu.size.0, menu.size.1, None, None);
        choice
    }

    #[test]
    fn play_online_looks_for_a_public_match_and_offers_play_offline_when_it_cannot_join() {
        let mut menu = menu();
        let entries = |menu: &Menu| -> Vec<Target> {
            menu.targets()
                .into_iter()
                .map(|(_, target)| target)
                .collect()
        };
        assert_eq!(click(&mut menu, Target::PlayOnline), None);
        assert_eq!(menu.screen, Screen::Online);
        assert!(
            !entries(&menu).contains(&Target::PlayOffline),
            "nothing failed yet"
        );
        assert_eq!(
            click(&mut menu, Target::FindMatch),
            Some(Choice::PlayOnline { bots: false }),
            "no bots unless asked for"
        );
        assert_eq!(*menu.online(), Online::Finding);
        assert!(menu.readout().contains("\"online\":\"finding\""));
        // Once at a time, from the keyboard too.
        assert_eq!(menu.key(KeyCode::Enter, None), None);
        // It could not join: the menu says why and offers the offline bot match, never claiming
        // it is online.
        menu.online_failed("cannot reach moenarch.com:4433");
        assert!(
            menu.notice
                .as_deref()
                .unwrap()
                .contains("cannot reach moenarch.com:4433")
        );
        assert_eq!(
            entries(&menu)[4..],
            [Target::FindMatch, Target::PlayOffline],
            "Play Offline right under Find a match"
        );
        assert_eq!(
            click(&mut menu, Target::PlayOffline),
            Some(Choice::Play {
                map: MapId::AssemblyWorks,
                fighters: 12,
                fallback: true,
                handling: Handling::SIMULATION,
                balance: Balance::STANDARD,
                mode: Mode::Deathmatch,
            })
        );
        assert_eq!(*menu.online(), Online::Idle);
        assert_eq!(menu.notice, None);
        // Play Online can be tried again, with bots once they are chosen.
        click(&mut menu, Target::Bots(true));
        assert_eq!(
            menu.key(KeyCode::Enter, None),
            Some(Choice::PlayOnline { bots: true })
        );
    }

    #[test]
    fn a_field_takes_what_the_page_types() {
        let mut menu = Menu::new(Rc::new(MemoryPrefs::default()));
        menu.frame(1280, 720, None, None);
        let holds = |text: &str, end| Typed {
            text: text.into(),
            selection: 1..text.len(),
            end,
        };
        assert!(!menu.typed(holds("Eve", None)), "no field is typed into");
        click(&mut menu, Target::PlayOnline);
        assert!(menu.typed(holds("Ada", None)));
        assert_eq!(menu.prefs.name, None, "still typing");
        menu.frame(1280, 720, None, None);
        assert!(menu.typed(holds("Ada", Some(End::Escape))));
        assert_eq!((menu.editing(), menu.prefs.name.as_deref()), (None, None));
        for (end, name) in [(End::Enter, "Ada"), (End::Away, "Eve")] {
            click(&mut menu, Target::Name);
            assert!(menu.typed(holds(name, Some(end))));
            assert_eq!(menu.editing(), None);
            assert_eq!(menu.prefs.name.as_deref(), Some(name), "{end:?} keeps it");
        }
    }

    #[test]
    fn nothing_online_starts_without_a_player_name() {
        let unnamed = || {
            let mut menu = Menu::new(Rc::new(MemoryPrefs::default()));
            menu.frame(1280, 720, None, None);
            menu
        };
        // Play Online: its field is typed into at once; left empty, no match is looked for.
        let mut menu = unnamed();
        click(&mut menu, Target::PlayOnline);
        assert_eq!(menu.editing(), Some(Field::Name));
        assert_eq!(click(&mut menu, Target::FindMatch), None);
        assert_eq!(*menu.online(), Online::Idle);
        assert_eq!(menu.notice.as_deref(), Some(NAME_NEEDED));
        assert_eq!(menu.editing(), Some(Field::Name));
        // Nothing usable typed is no name either.
        menu.key(KeyCode::Digit1, Some("!"));
        assert_eq!(click(&mut menu, Target::FindMatch), None);
        for text in ["A", "d", "a"] {
            menu.key(KeyCode::KeyA, Some(text));
        }
        assert_eq!(
            click(&mut menu, Target::FindMatch),
            Some(Choice::PlayOnline { bots: false })
        );
        assert_eq!(menu.notice, None);
        assert_eq!(
            Prefs::load(menu.store.as_ref()).name.as_deref(),
            Some("Ada"),
            "kept"
        );

        // A private match, created or joined from its invitation.
        let mut menu = unnamed();
        click(&mut menu, Target::PrivateMatch);
        assert_eq!(click(&mut menu, Target::CreatePrivate), None);
        assert_eq!(menu.notice.as_deref(), Some(NAME_NEEDED));
        let mut menu = unnamed();
        assert_eq!(menu.join_room("ab2c-d3ef"), None);
        assert_eq!(menu.screen, Screen::Private);
        assert_eq!(*menu.private(), Online::Idle);
        menu.frame(1280, 720, None, None);
        menu.key(KeyCode::KeyA, Some("Ada"));
        assert!(matches!(
            click(&mut menu, Target::JoinPrivate),
            Some(Choice::Private(crate::private::Ask::Join { .. }))
        ));

        // The developer connection, and `--connect` through it.
        let mut menu = unnamed();
        let url = "https://localhost:4433/shooter/matches/dm";
        assert_eq!(menu.join_url(url, "cert.pem"), None);
        assert_eq!(menu.notice.as_deref(), Some(NAME_NEEDED));
        menu.frame(1280, 720, None, None);
        menu.key(KeyCode::KeyA, Some("Ada"));
        assert_eq!(
            click(&mut menu, Target::Connect),
            Some(Choice::Connect {
                url: url.into(),
                certificate: "cert.pem".into(),
            })
        );
    }

    #[test]
    fn catalog_and_match_controls_fit_the_screen() {
        for width in [405, 760, 960, 1220, 1280, 1920] {
            let mut menu = menu();
            menu.frame(width, 720, None, None);
            for screen in [
                Screen::Online,
                Screen::Practice,
                Screen::Private,
                Screen::Balance,
            ] {
                menu.screen = screen;
                for (rect, target) in menu.targets() {
                    assert!(
                        rect.x >= 0.
                            && rect.x + rect.width <= menu.width() + 0.01
                            && rect.y + rect.height <= 720.,
                        "{width} {target:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn practice_offers_all_arenas_within_their_capacity() {
        let infos = practice_maps();
        assert_eq!(
            infos.map(|info| (info.map, info.fewest, info.most, info.default_fighters())),
            [
                (MapId::ProvingCell, 2, 6, 6),
                (MapId::AssemblyWorks, 4, 12, 12),
                (MapId::Drydock, 8, 12, 12),
                (MapId::Split, 4, 8, 8),
                (MapId::Cargo, 4, 8, 8),
                (MapId::Helix, 2, 6, 6),
                (MapId::Terminal, 4, 8, 8),
                (MapId::Foundry, 4, 8, 8),
            ]
        );
        let mut menu = menu();
        assert_eq!(click(&mut menu, Target::Practice), None);
        assert_eq!(menu.screen, Screen::Practice);
        assert_eq!(menu.backdrop(), MapId::AssemblyWorks);
        for (index, info) in infos.iter().enumerate() {
            click(&mut menu, Target::Map(index));
            assert_eq!(
                menu.backdrop(),
                info.map,
                "the live view follows the choice"
            );
            // Never fewer or more than the map takes.
            for _ in 0..20 {
                click(&mut menu, Target::Fewer);
            }
            assert_eq!(menu.fighters(), info.fewest);
            for _ in 0..20 {
                click(&mut menu, Target::More);
            }
            assert_eq!(menu.fighters(), info.most);
            click(&mut menu, Target::Fewer);
            assert_eq!(
                click(&mut menu, Target::Start),
                Some(Choice::Play {
                    map: info.map,
                    fighters: info.most - 1,
                    fallback: false,
                    handling: Handling::SIMULATION,
                    balance: Balance::STANDARD,
                    mode: Mode::Deathmatch,
                })
            );
        }
        // Each map keeps its own count; Escape goes back.
        click(&mut menu, Target::Map(0));
        assert_eq!(menu.fighters(), 5);
        // The handling (shooter#223): Arcade is played by Start and Play Offline, and kept (a public
        // match is played with its host's).
        click(&mut menu, Target::Handling(0));
        assert_eq!(menu.prefs.handling, Preset::Arcade);
        assert!(menu.readout().contains("\"handling\":\"arcade\""));
        assert!(matches!(
            click(&mut menu, Target::Start),
            Some(Choice::Play { handling, .. }) if handling == Handling::ARCADE
        ));
        let store = menu.store.clone();
        assert_eq!(Prefs::load(store.as_ref()).handling, Preset::Arcade);
        assert!(matches!(
            menu.act(Target::PlayOffline),
            Some(Choice::Play { handling, fallback: true, .. }) if handling == Handling::ARCADE
        ));
        click(&mut menu, Target::Handling(2));
        assert_eq!(menu.prefs.handling, Preset::Simulation);
        // A Custom handling saved from the handling panel (crate::tuning) is a fourth choice.
        assert!(
            !menu
                .targets()
                .iter()
                .any(|(_, target)| *target == Target::CustomHandling)
        );
        let tuned = Handling {
            turn: 9_000,
            ..Handling::ASSISTED
        };
        menu.prefs.custom = Some(tuned);
        click(&mut menu, Target::CustomHandling);
        assert!(menu.readout().contains("\"handling\":\"custom\""));
        assert!(matches!(
            click(&mut menu, Target::Start),
            Some(Choice::Play { handling, .. }) if handling == tuned
        ));
        let kept = Prefs::load(menu.store.as_ref());
        assert!(kept.custom_chosen && kept.match_handling() == tuned);
        click(&mut menu, Target::Handling(2));
        assert_eq!(menu.prefs.match_handling(), Handling::SIMULATION);
        // The mode (shooter#59): Control Point is played by Start and kept; Play Offline stays
        // a deathmatch.
        assert!(
            menu.targets()
                .iter()
                .any(|(_, target)| *target == Target::Mode(1))
        );
        click(&mut menu, Target::Mode(1));
        assert!(menu.readout().contains("\"mode\":\"control-point\""));
        assert!(matches!(
            click(&mut menu, Target::Start),
            Some(Choice::Play {
                mode: Mode::ControlPoint,
                ..
            })
        ));
        assert_eq!(Prefs::load(menu.store.as_ref()).mode, Mode::ControlPoint);
        assert!(matches!(
            menu.act(Target::PlayOffline),
            Some(Choice::Play {
                mode: Mode::Deathmatch,
                ..
            })
        ));
        click(&mut menu, Target::Mode(0));
        assert_eq!(Prefs::load(menu.store.as_ref()).mode, Mode::Deathmatch);
        assert_eq!(menu.key(KeyCode::Escape, None), None);
        assert_eq!(menu.screen, Screen::Main);
        // Greybox maps are not offered.
        assert!(!PRACTICE_MAPS.contains(&MapId::GreyboxYard));
        assert!(!PRACTICE_MAPS.contains(&MapId::Greybox));
    }

    #[test]
    fn private_match_creates_on_the_chosen_arena_or_joins_by_code() {
        use crate::private::Ask;
        let mut menu = menu();
        assert_eq!(click(&mut menu, Target::PrivateMatch), None);
        assert_eq!(menu.screen, Screen::Private);
        assert_eq!(menu.backdrop(), MapId::AssemblyWorks);
        // Practice's arenas and ranges.
        click(&mut menu, Target::Map(0));
        for _ in 0..10 {
            click(&mut menu, Target::Fewer);
        }
        assert_eq!(menu.fighters(), 2);
        assert_eq!(
            click(&mut menu, Target::CreatePrivate),
            Some(Choice::Private(Ask::Create {
                map: MapId::ProvingCell,
                fighters: 2,
                bots: false,
                balance: Balance::STANDARD,
            }))
        );
        assert_eq!(menu.private(), &Online::Finding);
        assert_eq!(
            click(&mut menu, Target::CreatePrivate),
            None,
            "once at a time"
        );
        menu.private_settled();
        click(&mut menu, Target::Bots(true));
        assert!(matches!(
            click(&mut menu, Target::CreatePrivate),
            Some(Choice::Private(Ask::Create { bots: true, .. }))
        ));
        // The host's numbers go with it, and Back leads here again.
        menu.private_settled();
        let knob = shooter_sim::balance::Knob::General(shooter_sim::balance::General::Respawn);
        click(&mut menu, Target::Balance);
        assert_eq!(menu.screen, Screen::Balance);
        let tab = balance::Target::Tab(balance::Tab::Match);
        click(&mut menu, Target::BalanceItem(tab));
        click(&mut menu, Target::BalanceItem(balance::Target::Up(knob)));
        click(&mut menu, Target::Back);
        assert_eq!(menu.screen, Screen::Private);
        let tuned = Balance::STANDARD.with(knob, 110);
        assert_eq!(Prefs::load(menu.store.as_ref()).balance, tuned);
        assert!(matches!(
            click(&mut menu, Target::CreatePrivate),
            Some(Choice::Private(Ask::Create { balance, .. })) if balance == tuned
        ));
        menu.private_failed("every private match the host allows is in use");
        assert_eq!(menu.screen, Screen::Private);
        assert_eq!(
            menu.notice.as_deref(),
            Some("Private match: every private match the host allows is in use")
        );
        // A code: nothing typed, one that is no code, then one.
        assert_eq!(click(&mut menu, Target::JoinPrivate), None);
        assert_eq!(menu.notice.as_deref(), Some("Enter the room code first"));
        click(&mut menu, Target::Code);
        assert_eq!(menu.editing(), Some(Field::Code));
        for text in ["h", "i"] {
            menu.key(KeyCode::KeyH, Some(text));
        }
        menu.key(KeyCode::Enter, None);
        assert_eq!(click(&mut menu, Target::JoinPrivate), None);
        assert!(
            menu.notice
                .as_deref()
                .is_some_and(|notice| notice.contains("\"hi\" is not a room code")),
            "{:?}",
            menu.notice
        );
        assert_eq!(
            menu.join_room("ab2c-d3ef"),
            Some(Choice::Private(Ask::Join {
                code: "ab2c-d3ef".into()
            }))
        );
        assert!(menu.readout().contains("\"code\":\"ab2c-d3ef\""));
        assert!(menu.readout().contains("\"private\":\"working\""));
        menu.private_settled();
        // Enter joins once a code is typed.
        assert_eq!(
            menu.key(KeyCode::Enter, None),
            Some(Choice::Private(Ask::Join {
                code: "ab2c-d3ef".into()
            }))
        );
    }

    #[test]
    fn the_workshop_is_a_choice() {
        let mut menu = menu();
        assert_eq!(click(&mut menu, Target::Workshop), Some(Choice::Workshop));
    }

    #[test]
    fn a_tap_acts_only_where_it_went_down() {
        let mut menu = menu();
        let (practice, _) = menu.targets()[1];
        let at = menu.window_pixels(practice.centre());
        menu.cursor_moved(at.x, at.y);
        menu.mouse(true);
        // Dragged off before lifting: nothing.
        menu.cursor_moved(5.0, 5.0);
        assert_eq!(menu.mouse(false), None);
        assert_eq!(menu.screen, Screen::Main);
    }

    #[test]
    fn graphics_survive_restart_and_fit_phone_and_desktop_settings() {
        let store = Rc::new(MemoryPrefs::default());
        for (width, height) in [(390, 844), (360, 800), (844, 390), (1280, 720)] {
            let mut menu = Menu::new(store.clone());
            menu.frame(width, height, None, None);
            click(&mut menu, Target::Settings);
            assert_eq!(menu.prefs.graphics, Graphics::Standard);
            click(&mut menu, Target::Graphics(Graphics::Balanced));
            assert_eq!(Menu::new(store.clone()).prefs.graphics, Graphics::Balanced);
            click(&mut menu, Target::Graphics(Graphics::Potato));
            assert_eq!(Menu::new(store.clone()).prefs.graphics, Graphics::Potato);
            click(&mut menu, Target::Graphics(Graphics::Standard));
            assert_eq!(Prefs::load(store.as_ref()).graphics, Graphics::Standard);
            assert!(
                Prefs::load(store.as_ref()).graphics_chosen,
                "Standard was picked"
            );
            assert!(!menu.prefs.first_person, "third person unless chosen");
            click(&mut menu, Target::FirstPerson(true));
            assert!(Prefs::load(store.as_ref()).first_person);
            click(&mut menu, Target::FirstPerson(false));
            assert!(!Prefs::load(store.as_ref()).first_person);
            click(&mut menu, Target::Advanced);
            for (rect, target) in menu.targets() {
                if let Target::Graphics(graphics) = target {
                    let painter = Painter {
                        quads: Vec::new(),
                        scale: menu.scale(),
                    };
                    let (_, width) = button_text(&painter, rect, graphics.name());
                    assert!(
                        width + 8.0 <= rect.width,
                        "{graphics:?} needs {width} in {rect:?}"
                    );
                }
                assert!(
                    rect.x + rect.width <= menu.width() && rect.y + rect.height <= 720.0,
                    "{target:?}"
                );
            }
        }
    }

    #[test]
    fn settings_keep_the_name_and_sensitivity_and_hide_the_connection() {
        let store = Rc::new(MemoryPrefs::default());
        let mut menu = Menu::new(store.clone());
        menu.frame(1280, 720, None, None);
        click(&mut menu, Target::Settings);
        assert_eq!(menu.screen, Screen::Settings);
        // The developer connection is behind Advanced.
        assert!(
            !menu
                .targets()
                .iter()
                .any(|(_, target)| *target == Target::Url)
        );
        click(&mut menu, Target::Name);
        assert_eq!(menu.editing(), Some(Field::Name));
        for (code, text) in [
            (KeyCode::KeyA, "A"),
            (KeyCode::KeyD, "d"),
            (KeyCode::KeyA, "a"),
        ] {
            menu.key(code, Some(text));
        }
        menu.key(KeyCode::Enter, None);
        click(&mut menu, Target::Faster);
        click(&mut menu, Target::Faster);
        assert_eq!(Prefs::load(store.as_ref()).name.as_deref(), Some("Ada"));
        assert_eq!(Prefs::load(store.as_ref()).sensitivity, 120);
        // A new menu (back from a match) has them.
        let again = Menu::new(store);
        assert_eq!(again.prefs.name.as_deref(), Some("Ada"));
        assert_eq!(again.prefs.sensitivity, 120);

        click(&mut menu, Target::Advanced);
        assert_eq!(click(&mut menu, Target::Connect), None, "no URL yet");
        assert!(menu.notice.is_some());
        click(&mut menu, Target::Url);
        for character in "https://localhost:4433/shooter/matches/dm".chars() {
            menu.key(KeyCode::KeyA, Some(&character.to_string()));
        }
        assert_eq!(
            click(&mut menu, Target::Connect),
            Some(Choice::Connect {
                url: "https://localhost:4433/shooter/matches/dm".into(),
                certificate: String::new(),
            })
        );
    }

    /// Settings → Controls (shooter#74): a click waits for a key, the key or mouse button
    /// pressed binds the action and is kept, a taken one is refused with the reason (and it
    /// waits on), Escape keeps the old key, and Reset brings every default back.
    #[test]
    fn controls_rebind_an_action_to_the_next_key_and_keep_it() {
        use crate::controls::{AIM, SALVAGE};
        let store = Rc::new(MemoryPrefs::default());
        let mut menu = Menu::new(store.clone());
        menu.frame(1280, 720, None, None);
        click(&mut menu, Target::Settings);
        click(&mut menu, Target::Controls);
        assert_eq!(menu.screen, Screen::Controls);
        let salvage = REBINDABLE.iter().position(|id| *id == SALVAGE).unwrap();
        let aim = REBINDABLE.iter().position(|id| *id == AIM).unwrap();
        click(&mut menu, Target::Rebind(salvage));
        assert!(menu.readout().contains("\"capturing\":\"robot.salvage\""));
        // R is the repair's: refused, still waiting.
        assert_eq!(menu.key(KeyCode::KeyR, Some("r")), None);
        assert!(menu.notice.as_deref().unwrap().contains("already bound"));
        menu.key(KeyCode::KeyH, Some("h"));
        assert_eq!(menu.notice, None);
        assert_eq!(menu.prefs.keys.label(SALVAGE), "H");
        // A mouse button binds too; Escape keeps the old one.
        click(&mut menu, Target::Rebind(aim));
        menu.mouse_button(4);
        assert_eq!(menu.prefs.keys.label(AIM), "Mouse 5");
        click(&mut menu, Target::Rebind(aim));
        menu.key(KeyCode::Escape, None);
        assert_eq!(menu.screen, Screen::Controls);
        assert_eq!(menu.prefs.keys.label(AIM), "Mouse 5");
        // Kept: a new menu (and the next match) plays them.
        let again = Menu::new(store.clone());
        assert_eq!(again.prefs.keys.label(SALVAGE), "H");
        assert!(again.readout().contains("\"robot.salvage\":\"H\""));
        click(&mut menu, Target::MouseMode);
        assert!(Prefs::load(store.as_ref()).keys.paired());
        assert!(
            !menu
                .targets()
                .iter()
                .any(|(_, target)| *target == Target::Rebind(aim))
        );
        click(&mut menu, Target::MouseMode);
        assert_eq!(menu.prefs.keys.label(AIM), "Mouse 5");
        click(&mut menu, Target::MouseMode);
        click(&mut menu, Target::ResetKeys);
        assert!(menu.prefs.keys.is_default());
        assert!(Prefs::load(store.as_ref()).keys.is_default());
        // Back to Settings, then the main page.
        menu.key(KeyCode::Escape, None);
        assert_eq!(menu.screen, Screen::Settings);
    }

    #[test]
    fn credits_open_from_settings_and_fit_a_phone() {
        let mut menu = Menu::new(Rc::new(MemoryPrefs::default()));
        menu.frame(390, 844, None, None);
        click(&mut menu, Target::Settings);
        click(&mut menu, Target::Credits);
        assert_eq!(menu.screen, Screen::Credits);
        let room = menu.width() - 2.0 * menu.left();
        for (heading, credits) in CREDITS {
            assert!(text_width(heading, 2.0) <= room, "{heading}");
            for (title, author) in credits {
                assert!(text_width(title, 2.0) <= room, "{title}");
                assert!(text_width(author, 1.6) <= room, "{author}");
            }
        }
        click(&mut menu, Target::Back);
        assert_eq!(menu.screen, Screen::Settings);
    }

    #[test]
    fn a_narrow_screen_stacks_the_menu_inside_it() {
        for (width, height) in [(390, 844), (844, 390), (1024, 768), (1920, 1080)] {
            let mut menu = Menu::new(Rc::new(MemoryPrefs::default()));
            for screen in [
                Target::PlayOnline,
                Target::Practice,
                Target::PrivateMatch,
                Target::Settings,
                Target::Controls,
            ] {
                menu.reopen();
                menu.frame(width, height, None, None);
                menu.act(screen);
                menu.act(Target::Advanced);
                menu.frame(width, height, None, None);
                let room = menu.width();
                for (rect, target) in menu.targets() {
                    assert!(
                        rect.x >= 0.0
                            && rect.x + rect.width <= room + 0.5
                            && rect.y + rect.height <= 720.0,
                        "{target:?} {rect:?} outside {width}x{height}"
                    );
                }
            }
        }
    }

    #[test]
    fn the_previews_decode() {
        for bytes in PREVIEWS {
            let texture = decode(bytes).unwrap();
            assert_eq!((texture.width, texture.height), (400, 225));
            assert_eq!(texture.levels[0].len(), 400 * 225 * 4);
        }
    }

    #[test]
    fn the_robot_line_names_a_loadout_or_a_custom_build() {
        use shooter_sim::robot::{BULWARK, STARTER};
        assert!(robot_line(&STARTER, None).contains("ranger loadout"));
        assert!(robot_line(&BULWARK, None).contains("bulwark loadout"));
        assert_eq!(
            robot_line(&BULWARK, Some("SCOUT")),
            format!("Your robot: SCOUT, {} parts", BULWARK.parts().len())
        );
    }
}
