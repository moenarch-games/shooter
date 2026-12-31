//! The window, the fixed-tick loop and the frame: input in, the match ticks (in-process practice
//! or a hosted match), render out.

use crate::arena_art::ArenaArt;
use crate::audio::Sounds;
use crate::builder::pictures::Pictures;
use crate::builder::saved::{self, SavedBuild, SavedBuilds};
use crate::builder::view::{Action, Builder, Finger, Stage, death_prompt};
use crate::camera::{self, Follow};
use crate::controls::{
    Controls, Look, LookInput, PRIMARY_BUTTON, PadState, Selection, WheelDelta, standard,
};
use crate::effects::Effects;
use crate::game::Game;
use crate::gpu::Gpu;
use crate::hud::{Hud, HudText};
use crate::menu::{Choice, Menu, Previews};
use crate::ordnance::{DECK, Rope};
use crate::overlay::{Overlay, Vitals, repair_panel};
use crate::prefs::PrefStore;
use crate::repair_menu::RepairMenu;
use crate::robots::{self, RobotState, RobotView, Robots, track::Tracker};
use crate::scene::{
    self, Actors, DrawnArena, EYE_ABOVE_CENTER, FighterView, METRES_PER_UNIT, SWING_SECONDS,
};
use render_engine::glam::{Mat4, Vec3};
use shooter_sim::damage::{Hitboxes, PartDamage};
use shooter_sim::physics::Vec3i;
use shooter_sim::pickups::Item;
use shooter_sim::player::{EYE_HEIGHT_UNITS, PLAYER_HALF_EXTENTS};
use shooter_sim::robot::PartId;
use shooter_sim::scenarios::{Staged, scripted_intent};
use shooter_sim::{ArenaModule, Event, FighterState, Intent, MapId, Select, TICK_HZ, Weapon};
use std::rc::Rc;
use std::sync::Arc;
use web_time::Instant;
use winit::application::ApplicationHandler;
use winit::event::{
    DeviceEvent, DeviceId, ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent,
};
use winit::event_loop::{ActiveEventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Window, WindowId};

/// The GPU arrives as a user event: in the browser it is created asynchronously.
pub type GpuReady = Result<Gpu, String>;

/// The browser's robot kit fetch result, filled in when it finishes.
#[cfg(target_arch = "wasm32")]
type KitInbox = std::rc::Rc<std::cell::RefCell<Option<Result<robots::load::Prepared, String>>>>;

/// Where the browser fetches the kits: `kits/<name>.kit.tar` under this, beside the page
/// (`scripts/build-web.sh`).
#[cfg(target_arch = "wasm32")]
const KIT_URL: &str = "";

/// The HUD's note while the kit is not drawn yet.
const KIT_LOADING: &str = "robot kit loading: box placeholders stand in";

/// Starts the browser's fetch of `bundles` (one load).
#[cfg(target_arch = "wasm32")]
fn fetch_kit(bundles: &'static [robots::kit::Bundle]) -> KitInbox {
    let inbox = KitInbox::default();
    let filled = inbox.clone();
    wasm_bindgen_futures::spawn_local(async move {
        let fetched = robots::load::Prepared::fetch(KIT_URL, bundles).await;
        *filled.borrow_mut() = Some(fetched);
    });
    inbox
}

/// Never simulate more than this many ticks in one frame (after a stall, time is dropped).
const MAX_TICKS_PER_FRAME: u32 = 8;

/// How long a match started from the menu says what it is (and always while the pointer is
/// free).
const MATCH_LABEL_SECONDS: f32 = 6.0;

/// `build` if the beta catalog takes it, else the starter build: a match from the menu always
/// starts on a valid robot.
fn valid_or_starter(build: shooter_sim::Assembly) -> shooter_sim::Assembly {
    match shooter_sim::robot::BETA.validate(&build.candidate()) {
        Ok(build) => build,
        Err(error) => {
            crate::log(&format!(
                "the build is refused ({error}): the starter build plays"
            ));
            shooter_sim::robot::STARTER
        }
    }
}

/// Standing eye height (units) as `f32`.
#[allow(clippy::cast_precision_loss)]
const EYE: f32 = EYE_HEIGHT_UNITS as f32;

/// A `shooter_sim::trig` yaw in radians.
fn radians(yaw: u16) -> f32 {
    f32::from(yaw) / 65_536.0 * std::f32::consts::TAU
}

/// Where a yaw and pitch (`trig` steps) look.
fn looking(yaw: u16, pitch: i16) -> Vec3 {
    let (sy, cy) = radians(yaw).sin_cos();
    let (sp, cp) = (f32::from(pitch) / 65_536.0 * std::f32::consts::TAU).sin_cos();
    Vec3::new(sy * cp, sp, cy * cp)
}

/// How far through its drawn swing a blade is (0..=1), `seconds` after the swing began.
fn swing_progress(seconds: f32) -> Option<f32> {
    (seconds < SWING_SECONDS).then_some(seconds / SWING_SECONDS)
}

pub struct App {
    /// None in the offscreen profile run, which has no event loop.
    proxy: Option<EventLoopProxy<GpuReady>>,
    /// The offscreen profile run's tick: the local fighter plays
    /// [`scripted_intent`]`(0, tick)` instead of the controls.
    scripted: Option<u32>,
    /// The profile run's staged scene, if any: the local fighter stands where it says and plays
    /// its intent instead of [`scripted_intent`] (the `cover` scene, shooter#102; `swing`, #104).
    stage: Option<Staged>,
    window: Option<Arc<Window>>,
    gpu: Option<Gpu>,
    /// The match, while one plays; none in the main menu and the Workshop (shooter#154).
    game: Option<Game>,
    /// The main menu: shown while there is neither a match nor the builder.
    menu: Menu,
    /// The maps' previews in the GPU's world, once it is up.
    previews: Option<Previews>,
    /// The parts' pictures there too, once the builder has been open.
    pictures: Option<Rc<Pictures>>,
    /// An offscreen app draws its builder as on a phone, with this many pixels to a CSS pixel
    /// ([`Self::as_phone`]).
    touch_look: bool,
    density: f32,
    /// The robot the next match from the menu plays (the Workshop's Done, the last Ready; kept
    /// across restarts, shooter#155), the save it was readied as (empty: none), and its control
    /// layout is the driver's.
    active: shooter_sim::Assembly,
    active_name: String,
    /// Where the preferences and the active build are kept, and the saved builds.
    prefs: Rc<dyn PrefStore>,
    builds: Rc<dyn SavedBuilds>,
    /// Seconds the menu's live view has run (its camera's slow turn).
    menu_seconds: f32,
    /// What the match started from the menu is (Play Offline's bot match says it is not online),
    /// and seconds since it started.
    match_label: Option<String>,
    match_seconds: f32,
    /// Play Online looking for its public match (shooter#156).
    lookup: Option<crate::public::Lookup>,
    /// The public host Play Online asks instead of [`crate::public::host`] (checks).
    public_host: Option<String>,
    /// The match playing is Play Online's public match: its end goes back to the menu, which
    /// offers Play Offline.
    public_match: bool,
    /// Private Match creating or looking up its room (shooter#157).
    private_request: Option<crate::public::Pending<crate::private::Joining>>,
    /// The match playing is a private match: its end goes back to Private Match, which says why.
    private_match: bool,
    /// That match is one the person made: they may change its balance.
    hosting: Option<crate::private::Hosting>,
    /// The pointer in the window's pixels (the Leave button while the pointer is free).
    cursor: render_engine::glam::Vec2,
    /// The map drawn in the GPU's world (the match's, or the menu's live view's), once the GPU
    /// is up, and where its robot stands in the menu's view.
    drawn: Option<MapId>,
    /// The drawn map's resupply stations (shooter#129), for the prompt and their lights.
    stations: Vec<shooter_sim::resupply::Station>,
    backdrop: Backdrop,
    /// Its instances; its kit-built modules drawn as the match's snapshots say they stand
    /// (broken or whole).
    arena: Option<DrawnArena>,
    /// What the page last published of the menu or match (`window.shooterMenu`).
    #[cfg(target_arch = "wasm32")]
    menu_readout: String,
    /// What the page shows (`data-menu` on its body while the menu or Workshop is open).
    #[cfg(target_arch = "wasm32")]
    page_menu: bool,
    /// And `data-balance`, while the balance panel is open over a match.
    #[cfg(target_arch = "wasm32")]
    page_balance: bool,
    /// Queue the alternate preset behind the first browser menu draw.
    #[cfg(target_arch = "wasm32")]
    prime_after_menu: bool,
    controls: Controls,
    look: Look,
    look_input: LookInput,
    pads: Option<gilrs::Gilrs>,
    sounds: Sounds,
    hud: Hud,
    /// The drawn HUD: the weapon panel and the chassis and energy bars.
    overlay: Overlay,
    combat: crate::overlay::combat::Combat,
    /// The weapon the controls ask for (a select key, or the next and previous steps).
    selection: Selection,
    repair_menu: RepairMenu,
    shown: HudText,
    /// Tab held: the scoreboard shows.
    board: bool,
    /// The handling panel (shooter#223, [`crate::tuning`]).
    panel: crate::tuning::Panel,
    /// The balance panel ([`crate::balance`]).
    balance: crate::balance::Panel,
    /// Weapon effects and the moving actors, once the GPU is up.
    effects: Option<Effects>,
    actors: Option<Actors>,
    /// The fighters drawn as their robot builds, once the kit is in the GPU's world.
    robots: Option<Robots>,
    /// Why the fighters are boxes, while they are (the kit loading or unavailable): in the HUD.
    kit_status: Option<String>,
    /// The browser's kit fetch, once it is done.
    #[cfg(target_arch = "wasm32")]
    kit_inbox: KitInbox,
    /// The arena kit in the GPU's world (a kit-built map waits for it), or why not; None while
    /// it loads.
    arena_art: Option<Result<ArenaArt, String>>,
    /// The browser's arena kit fetch, once it is done.
    #[cfg(target_arch = "wasm32")]
    arena_inbox: KitInbox,
    /// Shots and deaths per slot, for the robots' poses.
    tracker: Tracker,
    /// What acid has done to each fighter's parts, to draw.
    corrosion: robots::corrosion::Corrosion,
    /// This frame's ticks' events, rockets and pellets, whose effects start once the robots are
    /// posed (shots are drawn from their weapons' muzzles).
    pending: Vec<Pending>,
    /// Each slot's hit glow, 1 when just hit.
    glows: Vec<f32>,
    /// Seconds since each slot's last blade swing (others', from the match's events), and since
    /// the local fighter's (as predicted).
    swings: Vec<f32>,
    local_swing: f32,
    started: Instant,
    last_frame: Instant,
    fps: FrameRate,
    slowdown: Slowdown,
    trace: Option<crate::trace::Trace>,
    /// Seconds not yet simulated.
    accumulator: f32,
    previous_center: [f32; 3],
    center: [f32; 3],
    /// Eye height above the feet (units).
    previous_eye: f32,
    eye: f32,
    /// The third-person camera following the local fighter.
    follow: Follow,
    /// Precision aim's zoom (shooter#132): held, the view narrows and the mouse slows.
    precision: camera::Precision,
    shot_rise: f32,
    handoff: camera::Handoff,
    /// The last input the local fighter sent (the page's match readout reads it).
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    sent: Intent,
    /// The robot builder while it is open: before the match (nothing plays) or between lives
    /// (the robot dead, its respawn held until Ready).
    builder: Option<Builder>,
    /// Whether the page shows the builder (the browser hides its own overlays then).
    #[cfg(target_arch = "wasm32")]
    builder_shown: Option<bool>,
    /// What the page last published of the open builder (`window.shooterBuilder`).
    #[cfg(target_arch = "wasm32")]
    builder_readout: String,
    /// The page's touch controls held as keys and buttons (phones and tablets).
    #[cfg(target_arch = "wasm32")]
    touch: crate::touch::Touch,
    /// What the page's touch controls last showed ([`crate::touch::readout`]).
    #[cfg(target_arch = "wasm32")]
    touch_readout: String,
    /// The pointer is locked to the game (native: grabbed; web: Pointer Lock), or the touch
    /// controls play.
    captured: bool,
    #[cfg(target_arch = "wasm32")]
    pointer_requested: bool,
    /// The person's control layout for the robot's actuators (shooter#74).
    driver: Driver,
    /// The browser profile run (`?frames=<n>`), timing each animation frame.
    #[cfg(target_arch = "wasm32")]
    profile: Option<crate::web::Profile>,
}

/// The person's control layout (Atlas D2.i70.7, [`shooter_sim::bindings`]) and what it needs
/// between ticks: the layout edited in the builder (none: the build's preset), its toggles and
/// cursor offsets, the mouse's movement since the last tick, and the robot's connected
/// actuators with the layout pruned to them. The same natively and in the browser: the mouse
/// counts arrive as the look's do (pointer-locked movement), so a cursor offset is the sum of
/// that movement, not a screen position.
#[derive(Debug, Default)]
struct Driver {
    layout: Option<shooter_sim::bindings::Bindings>,
    state: shooter_sim::bindings::BindingState,
    mouse: [f64; 2],
    /// The build and lost parts the actuators and the effective layout are for.
    resolved: Option<(
        shooter_sim::Assembly,
        u32,
        shooter_sim::mechanics::Layout,
        shooter_sim::bindings::Bindings,
    )>,
}

impl Driver {
    /// A new layout from the builder: its toggles and offsets start over.
    fn adopt(&mut self, layout: shooter_sim::bindings::Bindings) {
        self.layout = Some(layout);
        self.state = shooter_sim::bindings::BindingState::default();
        self.resolved = None;
    }

    /// The mouse moved (pointer locked).
    fn mouse(&mut self, dx: f64, dy: f64) {
        self.mouse[0] += dx;
        self.mouse[1] += dy;
    }

    /// The whole counts the mouse moved since the last tick (the rest carries over).
    #[allow(clippy::cast_possible_truncation)]
    fn take_mouse(&mut self) -> [i32; 2] {
        let whole = self.mouse.map(f64::trunc);
        self.mouse = [self.mouse[0] - whole[0], self.mouse[1] - whole[1]];
        whole.map(|counts| counts.clamp(-10_000.0, 10_000.0) as i32)
    }

    /// This tick's commands for the robot `build` with parts `lost`, and the guns it fires,
    /// from what is `pressed`.
    fn actions(
        &mut self,
        build: &shooter_sim::Assembly,
        lost: u32,
        pressed: shooter_sim::bindings::Pressed,
    ) -> shooter_sim::bindings::Actions {
        let stale = self
            .resolved
            .as_ref()
            .is_none_or(|(had, gone, ..)| had != build || *gone != lost);
        if stale {
            let actuators = shooter_sim::mechanics::Layout::connected(build, lost);
            let effective = self.layout.as_ref().map_or_else(
                || shooter_sim::bindings::Bindings::preset(&actuators),
                |layout| layout.pruned(&actuators),
            );
            self.resolved = Some((*build, lost, actuators, effective));
        }
        let Some((_, _, actuators, effective)) = &self.resolved else {
            return shooter_sim::bindings::Actions::default();
        };
        effective.act(actuators, &mut self.state, pressed)
    }
}

/// Where the menu's live view stands the person's robot in the drawn arena (metres): its centre
/// on open floor (on the assembly works the floor west of the bridge, looking in along it as
/// `--example arena_views` does; elsewhere by the spawn point nearest the middle), the flat way
/// from it to the camera, and the arena's half size.
#[derive(Clone, Copy, Debug, Default)]
struct Backdrop {
    robot: Vec3,
    view: Vec3,
    half: f32,
}

impl Backdrop {
    fn of(map: MapId, arena: &shooter_sim::Arena) -> Self {
        #[allow(clippy::cast_precision_loss)]
        let half = arena.half_size as f32 * METRES_PER_UNIT;
        let (feet, view) = if map == MapId::AssemblyWorks {
            (Vec3::new(-9.5, 0.0, 1.0), Vec3::new(-1.0, 0.0, 0.35))
        } else {
            let spawn = arena
                .spawn_points()
                .into_iter()
                .min_by_key(|spawn| i64::from(spawn.feet.x).pow(2) + i64::from(spawn.feet.z).pow(2))
                .unwrap_or(shooter_sim::arena::Spawn {
                    feet: arena.spawn,
                    yaw: arena.spawn_yaw,
                });
            #[allow(clippy::cast_precision_loss)]
            let feet = Vec3::new(
                spawn.feet.x as f32,
                spawn.feet.y as f32,
                spawn.feet.z as f32,
            ) * METRES_PER_UNIT;
            (feet, -Vec3::new(feet.x, 0.0, feet.z))
        };
        Self {
            robot: feet + Vec3::Y * robots::pose::HALF_HEIGHT,
            view: view.try_normalize().unwrap_or(Vec3::Z),
            half,
        }
    }
}

impl App {
    /// The app on `game`, or (none) on the main menu, its matches playing the active build kept
    /// from before ([`saved::read_active`]).
    #[must_use]
    pub fn new(proxy: EventLoopProxy<GpuReady>, game: Option<Game>) -> Self {
        let now = Instant::now();
        let center = game
            .as_ref()
            .and_then(Game::local_center)
            .unwrap_or_default();
        let yaw = game
            .as_ref()
            .and_then(Game::map)
            .map_or(0, |map| map.arena_template().spawn_yaw);
        let prefs = crate::prefs::platform();
        let mut app = Self {
            proxy: Some(proxy),
            scripted: None,
            stage: None,
            window: None,
            gpu: None,
            look: Look::new(radians(yaw)),
            look_input: LookInput::default(),
            game,
            menu: Menu::new(prefs.clone()),
            previews: None,
            pictures: None,
            touch_look: false,
            density: 1.0,
            active: shooter_sim::robot::STARTER,
            active_name: String::new(),
            prefs,
            builds: saved::platform(),
            menu_seconds: 0.0,
            match_label: None,
            match_seconds: 0.0,
            lookup: None,
            public_match: false,
            private_request: None,
            private_match: false,
            hosting: None,
            public_host: None,
            cursor: render_engine::glam::Vec2::ZERO,
            drawn: None,
            stations: Vec::new(),
            backdrop: Backdrop::default(),
            arena: None,
            #[cfg(target_arch = "wasm32")]
            menu_readout: String::new(),
            #[cfg(target_arch = "wasm32")]
            page_menu: false,
            #[cfg(target_arch = "wasm32")]
            page_balance: false,
            #[cfg(target_arch = "wasm32")]
            prime_after_menu: false,
            controls: Controls::new(),
            pads: gilrs::Gilrs::new()
                .inspect_err(|error| crate::log(&format!("gamepads unavailable: {error}")))
                .ok(),
            sounds: Sounds::new(),
            hud: Hud::default(),
            overlay: Overlay::default(),
            combat: Default::default(),
            selection: Selection::default(),
            repair_menu: RepairMenu::default(),
            shown: HudText::default(),
            board: false,
            panel: crate::tuning::Panel::default(),
            balance: crate::balance::Panel::default(),
            effects: None,
            actors: None,
            robots: None,
            kit_status: Some(KIT_LOADING.to_owned()),
            #[cfg(target_arch = "wasm32")]
            kit_inbox: fetch_kit(&robots::kit::Bundle::FIGHTERS),
            arena_art: None,
            #[cfg(target_arch = "wasm32")]
            arena_inbox: fetch_kit(&[robots::kit::Bundle::Arena]),
            tracker: Tracker::default(),
            corrosion: Default::default(),
            pending: Vec::new(),
            glows: vec![0.0; usize::from(u8::MAX)],
            swings: vec![f32::INFINITY; usize::from(u8::MAX)],
            local_swing: f32::INFINITY,
            started: now,
            last_frame: now,
            fps: FrameRate::default(),
            slowdown: Slowdown::default(),
            trace: crate::trace::Trace::requested(),
            accumulator: 0.0,
            previous_center: center,
            center,
            previous_eye: EYE,
            eye: EYE,
            follow: Follow::default(),
            precision: camera::Precision::default(),
            shot_rise: 0.,
            handoff: camera::Handoff::default(),
            sent: Intent::IDLE,
            builder: None,
            #[cfg(target_arch = "wasm32")]
            builder_shown: None,
            #[cfg(target_arch = "wasm32")]
            builder_readout: String::new(),
            #[cfg(target_arch = "wasm32")]
            touch: crate::touch::Touch::default(),
            #[cfg(target_arch = "wasm32")]
            touch_readout: String::new(),
            captured: false,
            #[cfg(target_arch = "wasm32")]
            pointer_requested: false,
            driver: Driver::default(),
            #[cfg(target_arch = "wasm32")]
            profile: None,
        };
        // The rebound controls kept in Settings (shooter#74).
        app.controls.set_keymap(app.menu.prefs.keys.clone());
        app.restore_active();
        app
    }

    /// Play Online asks the public host at `host` (`https://host:port/<prefix>`) instead of the
    /// deployed one (checks: an unreachable one shows the failure and Play Offline).
    #[must_use]
    pub fn with_public_host(mut self, host: String) -> Self {
        self.public_host = Some(host);
        self
    }

    /// Opens the builder before the match on `build` (shooter#57): nothing plays, and online
    /// nothing connects, until Ready.
    #[must_use]
    pub fn with_builder(mut self, build: shooter_sim::Assembly) -> Self {
        self.builder = Some(self.builder_on(build, Stage::Setup));
        self
    }

    /// The main menu's matches play `build` (`--loadout` / `?loadout`) with its preset controls
    /// for this run, until the Workshop or a Ready changes it, the active build kept from before
    /// left as it is; a build the beta catalog refuses falls back to the starter.
    #[must_use]
    pub fn with_active(mut self, build: shooter_sim::Assembly) -> Self {
        self.active = valid_or_starter(build);
        self.active_name.clear();
        self.driver = Driver::default();
        self.show_active();
        self
    }

    /// The active build kept from before (shooter#155), with its control layout: none kept is
    /// the starter build, and one that no longer plays is too, the menu saying why (it stays
    /// kept until the next Done or Ready replaces it).
    fn restore_active(&mut self) {
        match saved::read_active(self.prefs.as_ref()) {
            None => {}
            Some(Ok(active)) => {
                self.active = active.build;
                self.active_name = active.name;
                match active.layout {
                    Some(layout) => self.driver.adopt(layout),
                    None => self.driver = Driver::default(),
                }
            }
            Some(Err(error)) => {
                let notice =
                    format!("Your active robot no longer plays ({error}): the starter build plays");
                crate::log(&notice);
                self.menu.notice = Some(notice);
            }
        }
        self.show_active();
    }

    /// The menu's robot line for the active build.
    fn show_active(&mut self) {
        let name = (!self.active_name.is_empty()).then_some(self.active_name.as_str());
        self.menu
            .set_robot(crate::menu::robot_line(&self.active, name));
    }

    /// The builder on `build` for `stage`, with the person's control layout and saved builds.
    fn builder_on(&self, build: shooter_sim::Assembly, stage: Stage) -> Builder {
        Builder::new(build, stage)
            .with_store(self.builds.clone())
            .with_controls(self.driver.layout.as_ref())
            .with_look(self.pictures.clone(), self.fingers())
    }

    /// Whether this is a touch device: the page measures its notch.
    fn fingers(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        let touching = self.touch.inset().is_some();
        #[cfg(not(target_arch = "wasm32"))]
        let touching = self.touch_look;
        touching
    }

    /// Readies the open builder for this frame: the parts' pictures, decoded the first time a
    /// builder opens, and the window it is drawn in.
    fn dress_builder(&mut self) {
        let (Some(builder), Some(gpu)) = (&mut self.builder, &mut self.gpu) else {
            return;
        };
        if self.pictures.is_none() {
            self.pictures = Pictures::new(&mut gpu.world)
                .inspect_err(|error| crate::log(error))
                .ok()
                .map(Rc::new);
            builder.show_pictures(self.pictures.clone());
        }
        // The pointer arrives in the window's pixels, the frame is the surface's.
        if let Some(window) = &self.window {
            let size = window.inner_size();
            builder.resize(size.width, size.height);
            #[cfg(target_arch = "wasm32")]
            let insets = self.touch.insets();
            #[cfg(not(target_arch = "wasm32"))]
            let insets = [0.0; 2];
            #[allow(clippy::cast_possible_truncation)]
            builder.screen(window.scale_factor() as f32, insets);
        } else if self.touch_look {
            builder.screen(self.density, [0.0; 2]);
        }
    }

    /// Opens the builder between lives on the build the robot comes back as: its respawn waits
    /// until Ready.
    fn edit_robot(&mut self) {
        if self.builder.is_some() {
            return;
        }
        let build = self
            .game
            .as_ref()
            .and_then(Game::configured)
            .unwrap_or(shooter_sim::robot::STARTER);
        self.builder = Some(self.builder_on(build, Stage::BetweenLives));
        self.capture(false);
        self.controls.release_all();
    }

    /// Whether the local robot is dead in the match (its respawn counting down).
    fn local_dead(&self) -> bool {
        let Some(game) = &self.game else {
            return false;
        };
        let Some(slot) = game.local_slot() else {
            return false;
        };
        game.snapshot()
            .and_then(|snapshot| snapshot.slot(slot))
            .is_some_and(|me| !me.alive)
    }

    /// What the builder asked: Ready sends the build and takes the control layout (none: the
    /// build's preset). Before the match the match starts; between lives the builder waits
    /// until the match shows the build configured. In the Workshop, Done keeps the build for the
    /// menu's next match and Back drops the edit; either returns to the menu. Whatever was
    /// readied is the active build from then on, kept across restarts ([`Self::keep_active`]).
    fn builder_action(&mut self, action: Option<Action>) {
        let Some(action) = action else {
            return;
        };
        let workshop = self
            .builder
            .as_ref()
            .is_some_and(|builder| builder.stage == Stage::Workshop);
        let (build, layout) = match action {
            Action::Back => {
                if self.in_field() {
                    self.close_field();
                    return;
                }
                if workshop {
                    self.back_to_menu(None);
                }
                return;
            }
            Action::Ready(build, layout) => (build, layout),
        };
        let unkept = self.keep_active(build, layout);
        if workshop {
            self.back_to_menu(unkept);
            return;
        }
        if let Some(game) = &mut self.game {
            game.configure(build);
        }
        if self
            .builder
            .as_ref()
            .is_some_and(|builder| builder.stage == Stage::Setup)
        {
            self.builder = None;
            self.last_frame = Instant::now();
        }
    }

    /// Makes `build` with `layout` (none: its preset) the active build: the driver takes the
    /// layout and the build is kept across restarts, named after the save holding exactly it
    /// (the builds panel's typed or selected one first), if any. Why it could not be kept, if
    /// it could not: it still plays this run.
    fn keep_active(
        &mut self,
        build: shooter_sim::Assembly,
        layout: Option<shooter_sim::bindings::Bindings>,
    ) -> Option<String> {
        self.active_name = self
            .builder
            .as_ref()
            .and_then(|builder| builder.shelf.saved_as(&build, layout.as_ref()))
            .unwrap_or_default();
        self.active = build;
        let kept = saved::write_active(
            self.prefs.as_ref(),
            &SavedBuild {
                name: self.active_name.clone(),
                build,
                layout: layout.clone(),
            },
        );
        match layout {
            Some(layout) => self.driver.adopt(layout),
            None => self.driver = Driver::default(),
        }
        self.show_active();
        let error = kept.err()?;
        let notice = format!("Your robot plays, but could not be kept for next time: {error}");
        crate::log(&notice);
        Some(notice)
    }

    /// Reassembling does not hold back the self-destruct: its key goes past the bench.
    fn field_destruct(&mut self, code: KeyCode) -> bool {
        let bound = self
            .controls
            .keymap()
            .stroke(crate::controls::SELF_DESTRUCT)
            == Some(crate::controls::Stroke::Key(code));
        if !bound || !self.in_field() {
            return false;
        }
        self.controls.key_down(code, false);
        self.controls.key_up(code);
        true
    }

    fn in_field(&self) -> bool {
        self.builder
            .as_ref()
            .is_some_and(|b| b.stage == Stage::Field)
    }

    // Open synchronously so a number pressed in the same tick reaches the bar,
    // before normal weapon switching sees it.
    fn open_rebuild(&mut self) {
        if self.controls.take_salvages() > 0 && self.scripted.is_none() && self.builder.is_none() {
            self.field_update(true);
        }
    }

    fn field_update(&mut self, opening: bool) {
        let Some(game) = &self.game else { return };
        let Some((me, _)) = game.local_fighter() else {
            // Destroyed. Playing by touch goes on at once; a mouse has to be caught again.
            #[cfg(target_arch = "wasm32")]
            if self.in_field() && self.touch.on() {
                self.close_field();
            }
            if self.in_field() {
                self.builder = None;
            }
            return;
        };
        let (build, damage) = shooter_sim::salvage::connected(&me.build, &me.parts);
        let items = game.nearby_parts();
        let installing = game
            .installing()
            .and_then(|item| item.install)
            .map(|i| i.remaining);
        if opening {
            self.builder = Some(
                Builder::field(build, self.controls.key_label(crate::controls::SALVAGE))
                    .with_blueprint(game.configured())
                    .with_look(self.pictures.clone(), self.fingers()),
            );
            if let Some(builder) = &mut self.builder
                && let Some(frames) = game.local_frames()
            {
                let front = frames.root().x_axis;
                builder.look_from(front.z.atan2(front.x) + 0.55, 0.25);
            }
            self.controls.keep_movement();
            self.driver.mouse = [0.; 2];
            self.capture(false);
        }
        if let Some(builder) = &mut self.builder {
            builder.sync_field(build, damage, items, opening, installing);
        }
    }

    fn close_field(&mut self) {
        self.builder = None;
        self.controls.keep_movement();
        self.capture(true);
    }

    /// Between lives, the builder closes once the host shows the readied build configured (the
    /// next tick lets go of Edit Robot and the robot comes back), or if the robot is alive
    /// again anyway (a new session after a reconnect).
    fn follow_builder(&mut self) {
        let (Some(builder), Some(game)) = (&self.builder, &self.game) else {
            return;
        };
        if builder.stage != Stage::BetweenLives {
            return;
        }
        let accepted = builder.ready.is_some() && builder.ready == game.configured();
        if accepted || game.local_fighter().is_some() {
            self.builder = None;
        }
    }

    /// What the menu asked for: a match against bots, the Workshop or a hosted match.
    fn menu_choice(&mut self, choice: Option<Choice>) {
        if choice
            .as_ref()
            .is_some_and(|choice| !matches!(choice, Choice::PlayOnline { .. }))
        {
            // Something else instead: Play Online stops looking.
            self.lookup = None;
            self.menu.online_settled();
        }
        if choice
            .as_ref()
            .is_some_and(|choice| !matches!(choice, Choice::Private(_)))
        {
            // And Private Match stops asking.
            self.private_request = None;
            self.menu.private_settled();
        }
        match choice {
            None => {}
            Some(Choice::Play {
                map,
                fighters,
                fallback,
                handling,
                mode,
                balance,
            }) => {
                // Named when it is not the default (shooter#223).
                let mut handled = handling
                    .preset()
                    .filter(|preset| *preset != shooter_sim::handling::Preset::Simulation)
                    .map_or_else(String::new, |preset| {
                        format!(" · {} handling", crate::menu::preset_name(preset))
                    });
                match balance.changed().count() {
                    0 => {}
                    1 => handled.push_str(" · 1 balance change"),
                    changes => handled.push_str(&format!(" · {changes} balance changes")),
                }
                let label = if fallback {
                    format!(
                        "Offline bot match, not online · {} · {fighters} fighters{handled}",
                        crate::menu::map_name(map)
                    )
                } else {
                    format!(
                        "Practice · {}{} · {fighters} fighters{handled}",
                        crate::menu::map_name(map),
                        if mode == shooter_sim::Mode::ControlPoint {
                            " · Control Point"
                        } else {
                            ""
                        }
                    )
                };
                let mut game = Game::bot_match(map, fighters, handling, mode);
                game.set_balance(balance);
                self.start_match(game, label);
            }
            Some(Choice::PlayOnline { bots }) => {
                let host = self.public_host.clone().unwrap_or_else(crate::public::host);
                self.lookup = Some(crate::public::Lookup::start(host, bots));
            }
            Some(Choice::Private(ask)) => {
                let host = self.public_host.clone().unwrap_or_else(crate::public::host);
                self.private_request = Some(ask.start(host));
            }
            Some(Choice::Workshop) => {
                self.builder = Some(self.builder_on(self.active, Stage::Workshop));
            }
            Some(Choice::Connect { url, certificate }) => {
                #[cfg(not(target_arch = "wasm32"))]
                let trust =
                    (!certificate.is_empty()).then(|| std::path::PathBuf::from(certificate));
                #[cfg(target_arch = "wasm32")]
                let trust = crate::parse_hash(&certificate);
                let name = self.menu.prefs.name.clone();
                let label = format!("Hosted match at {url}");
                let game = Game::Online(Box::new(crate::game::online::Online::connect(
                    url,
                    trust,
                    name.as_deref(),
                )));
                self.start_match(game, label);
            }
        }
    }

    /// Play Online (shooter#156): joins the match the public host's list led to, or the menu says
    /// why it could not; and a public match whose session ended (or never started) goes back to
    /// the menu, which says why and offers Play Offline. Never an offline match in its place.
    fn follow_online(&mut self) {
        if let Some(outcome) = self.lookup.as_mut().and_then(crate::public::Lookup::poll) {
            self.lookup = None;
            match outcome {
                Ok(found) => {
                    crate::log(&format!("Play Online: joining {}", found.url));
                    let name = self.menu.prefs.name.clone();
                    let game = Game::Online(Box::new(crate::game::online::Online::connect(
                        found.url.clone(),
                        None,
                        name.as_deref(),
                    )));
                    self.start_match(game, found.label());
                    self.menu.online_settled();
                    self.public_match = true;
                }
                Err(reason) => {
                    crate::log(&format!("Play Online: {reason}"));
                    self.menu.online_failed(&reason);
                }
            }
        }
        if !self.public_match {
            return;
        }
        let Some((reason, admitted)) = self.game.as_ref().and_then(Game::ended) else {
            return;
        };
        let reason = if admitted {
            format!("the public match ended ({reason})")
        } else {
            format!("the public match did not admit you ({reason})")
        };
        crate::log(&format!("Play Online: {reason}"));
        self.back_to_menu(None);
        self.menu.online_failed(&reason);
    }

    /// Private Match (shooter#157): joins the room the host made or found, or the page says why it
    /// could not; and a private match whose session ended (or never started) goes back to the
    /// page, which says why. A lost session resumes its slot as any hosted one does.
    fn follow_private(&mut self) {
        if let Some(outcome) = self
            .private_request
            .as_mut()
            .and_then(crate::public::Pending::poll)
        {
            self.private_request = None;
            match outcome {
                Ok(joining) => {
                    crate::log(&format!("Private match: joining {}", joining.url));
                    let name = self.menu.prefs.name.clone();
                    #[cfg(not(target_arch = "wasm32"))]
                    let trust = crate::public::trust();
                    #[cfg(target_arch = "wasm32")]
                    // A development host's certificate by its hash (`?certHash=`, checks with a
                    // local `?publicHost=`); the public host's is publicly trusted.
                    let trust = crate::web::query("certHash")
                        .as_deref()
                        .and_then(crate::parse_hash);
                    let game = Game::Online(Box::new(crate::game::online::Online::connect(
                        joining.url.clone(),
                        trust,
                        name.as_deref(),
                    )));
                    self.start_match(game, joining.label());
                    self.hosting = crate::private::Hosting::of(&joining);
                    self.menu.private_settled();
                    self.private_match = true;
                }
                Err(reason) => {
                    crate::log(&format!("Private match: {reason}"));
                    self.menu.private_failed(&reason);
                }
            }
        }
        if !self.private_match {
            return;
        }
        let Some((reason, admitted)) = self.game.as_ref().and_then(Game::ended) else {
            return;
        };
        let reason = if admitted {
            format!("the match ended ({reason})")
        } else {
            format!("the match did not admit you ({reason})")
        };
        crate::log(&format!("Private match: {reason}"));
        self.back_to_menu(None);
        self.menu.private_failed(&reason);
    }

    /// Joins the private match `code` names (an invitation link's `?room=`, `--room`), from the
    /// Private Match page, which says why if it cannot.
    #[must_use]
    pub fn with_room(mut self, code: &str) -> Self {
        let choice = self.menu.join_room(code);
        self.menu_choice(choice);
        self
    }

    /// Joins the hosted match at `url` as Settings' developer connection does: a direct start
    /// (`--connect`, `?connect=`) without a player name, which the page then asks for.
    #[must_use]
    pub fn with_connection(mut self, url: &str, certificate: &str) -> Self {
        let choice = self.menu.join_url(url, certificate);
        self.menu_choice(choice);
        self
    }

    /// Starts `game` from the menu with the active build and control layout, nothing of the
    /// last match left over; `label` says what it is.
    fn start_match(&mut self, game: Game, label: String) {
        let game = game.with_loadout(self.active);
        // Settings may have rebound controls since (shooter#74).
        self.controls.set_keymap(self.menu.prefs.keys.clone());
        self.reset_match();
        let yaw = game.map().map_or(0, |map| map.arena_template().spawn_yaw);
        self.look = Look::new(radians(yaw));
        self.look_input = LookInput::default();
        let center = game.local_center().unwrap_or_default();
        (self.previous_center, self.center) = (center, center);
        self.game = Some(game);
        self.builder = None;
        #[cfg(target_arch = "wasm32")]
        crate::web::set_mode(&format!("Click to play: {label}"));
        self.fps = FrameRate::default();
        self.match_label = Some(label);
        self.last_frame = Instant::now();
    }

    /// Back to the main menu: the match (and its connection) ends, nothing of it is left drawn,
    /// and the build, control layout, saved builds and preferences stay. `notice` says why, if
    /// it was not the person's choice.
    fn back_to_menu(&mut self, notice: Option<String>) {
        self.game = None;
        self.public_match = false;
        self.lookup = None;
        self.menu.online_settled();
        self.private_match = false;
        self.hosting = None;
        self.private_request = None;
        self.menu.private_settled();
        self.builder = None;
        self.fps = FrameRate::default();
        self.match_label = None;
        self.reset_match();
        self.capture(false);
        self.menu.reopen();
        self.menu.notice = notice;
        self.show_active();
        if let Some(gpu) = &mut self.gpu {
            if let Some(actors) = &mut self.actors {
                actors.update(&mut gpu.world, &[], &[], &[], &[], None);
                if let Some(map) = self.drawn {
                    actors.lay(&mut gpu.world, map, map.arena_template());
                }
            }
            // The arena as authored again, nothing broken, and all of it for the menu's camera.
            if let (Some(Ok(art)), Some(placed)) = (
                &self.arena_art,
                self.arena.as_mut().and_then(|arena| arena.placed.as_mut()),
            ) {
                art.show(&mut gpu.world, placed, &[]);
                placed.follow(&mut gpu.world, None);
            }
        }
        #[cfg(target_arch = "wasm32")]
        crate::hud::show(&HudText::default(), &mut self.shown);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = &self.window {
            window.set_title("shooter");
        }
        self.last_frame = Instant::now();
    }

    /// Forgets everything a match left in the frame's state (the build, layout and drawn arena
    /// stay).
    fn reset_match(&mut self) {
        if let (Some(gpu), Some(effects)) = (&mut self.gpu, &mut self.effects) {
            effects.reset(&mut gpu.world);
        }
        self.hud = Hud::default();
        self.combat = Default::default();
        self.overlay = Overlay::default();
        self.panel = crate::tuning::Panel::default();
        self.balance = crate::balance::Panel::default();
        self.selection = Selection::default();
        self.repair_menu = RepairMenu::default();
        self.shown = HudText::default();
        self.board = false;
        self.tracker = Tracker::default();
        self.corrosion = Default::default();
        self.pending.clear();
        self.glows.fill(0.0);
        self.swings.fill(f32::INFINITY);
        self.local_swing = f32::INFINITY;
        self.accumulator = 0.0;
        self.previous_eye = EYE;
        self.eye = EYE;
        self.follow = Follow::default();
        self.precision = camera::Precision::default();
        self.shot_rise = 0.;
        self.handoff = camera::Handoff::default();
        self.controls.wield_override = None;
        self.controls.release_all();
        self.driver = Driver {
            layout: self.driver.layout.take(),
            ..Driver::default()
        };
        self.match_seconds = 0.0;
    }

    /// Whether the menu shows: no match and no builder.
    fn in_menu(&self) -> bool {
        self.game.is_none() && self.builder.is_none()
    }

    /// The match's Leave button (to the main menu) while the pointer is free, in the frame's
    /// pixels.
    fn leave_button(&self) -> Option<crate::menu::Rect> {
        if self.game.is_none() || self.builder.is_some() || self.captured {
            return None;
        }
        let (width, height) = self.gpu.as_ref()?.size();
        Some(crate::menu::leave_button(width, height))
    }

    /// The pointer in the frame's pixels.
    #[allow(clippy::cast_precision_loss)]
    fn pointer_pixels(&self) -> render_engine::glam::Vec2 {
        let (Some(window), Some(gpu)) = (&self.window, &self.gpu) else {
            return self.cursor;
        };
        let size = window.inner_size();
        let (width, height) = gpu.size();
        self.cursor
            * render_engine::glam::Vec2::new(
                width as f32 / size.width.max(1) as f32,
                height as f32 / size.height.max(1) as f32,
            )
    }

    /// Whether the pointer is on the Leave button.
    fn on_leave(&self) -> bool {
        self.leave_button()
            .is_some_and(|rect| rect.contains_pixels(self.pointer_pixels()))
    }

    /// Opens or closes the handling panel (shooter#223) over a match in this process; opening
    /// it frees the pointer to click it.
    fn toggle_panel(&mut self) {
        if !self.game.as_ref().is_some_and(Game::in_process) || self.builder.is_some() {
            return;
        }
        self.panel.open = !self.panel.open;
        self.panel.notice = None;
        if self.panel.open {
            self.balance.open = false;
            self.free_pointer();
        }
    }

    /// The pointer is the person's, to click a panel over the match.
    fn free_pointer(&mut self) {
        self.controls.release_all();
        self.capture(false);
        self.captured = false;
    }

    /// Opens or closes the balance panel ([`crate::balance`]) over a match; opening it frees the
    /// pointer to click it.
    fn toggle_balance(&mut self) {
        if self.game.is_none() || self.builder.is_some() {
            return;
        }
        self.balance.open = !self.balance.open;
        self.balance.notice = None;
        if self.balance.open {
            self.panel.open = false;
            self.free_pointer();
        }
    }

    /// Whether the person hosts the match playing: one in this process, or a private match they
    /// made. Its balance is theirs to change.
    fn hosts(&self) -> bool {
        self.hosting.is_some() || self.game.as_ref().is_some_and(Game::in_process)
    }

    /// The balance the panel shows: the match's, or what its host has just asked for.
    fn shown_balance(&self) -> Option<shooter_sim::balance::Balance> {
        let wanted = self
            .hosting
            .as_ref()
            .and_then(crate::private::Hosting::wanted);
        wanted.or_else(|| self.game.as_ref().and_then(Game::balance))
    }

    /// The balance panel's item under the pointer, while it is open and the pointer free.
    fn balance_target(&self) -> Option<crate::balance::Target> {
        if !self.balance.open || self.captured || self.builder.is_some() {
            return None;
        }
        let (width, height) = self.gpu.as_ref()?.size();
        self.balance
            .target(width, height, self.pointer_pixels(), self.hosts())
    }

    /// The Balance button beside Leave, for who hosts the match, while the pointer is free.
    fn balance_button(&self) -> Option<crate::menu::Rect> {
        self.leave_button().filter(|_| self.hosts())?;
        let (width, height) = self.gpu.as_ref()?.size();
        Some(crate::balance::open_button(width, height))
    }

    fn on_balance(&self) -> bool {
        self.balance_button()
            .is_some_and(|rect| rect.contains_pixels(self.pointer_pixels()))
    }

    /// Does what a click where the pointer is asks of the balance panel or its button; whether it
    /// was on either. A new balance is played by everyone in the match, and kept for the next
    /// one the person hosts.
    fn balance_click(&mut self) -> bool {
        let Some(target) = self.balance_target() else {
            let opens = self.on_balance();
            if opens {
                self.toggle_balance();
            }
            return opens;
        };
        match target {
            crate::balance::Target::Close => self.balance.open = false,
            crate::balance::Target::Tab(tab) => self.balance.tab = tab,
            _ => {
                let shown = self.shown_balance();
                let Some(next) = shown.and_then(|shown| crate::balance::changed(target, shown))
                else {
                    return true;
                };
                self.balance.notice = None;
                if let Some(hosting) = &mut self.hosting {
                    hosting.set(next);
                } else if let Some(game) = &mut self.game {
                    game.set_balance(next);
                }
                self.menu.set_balance(next);
            }
        }
        true
    }

    /// Sends the host what the person changed of their private match's balance.
    fn follow_hosting(&mut self) {
        let played = self.game.as_ref().and_then(Game::balance);
        if let Some(hosting) = &mut self.hosting
            && let Err(reason) = hosting.follow(played)
        {
            self.balance.notice = Some(format!("Not changed: {reason}"));
        }
    }

    /// The handling panel's item under the pointer, while it is open and the pointer free.
    fn panel_target(&self) -> Option<crate::tuning::Target> {
        if !self.panel.open || self.captured || self.builder.is_some() {
            return None;
        }
        let (width, height) = self.gpu.as_ref()?.size();
        crate::tuning::target(width, height, self.pointer_pixels())
    }

    /// Does what the handling panel's `target` asks: the match plays the new handling at once,
    /// Save keeps it as the Custom handling the menu offers (and chooses it).
    fn panel_click(&mut self, target: crate::tuning::Target) {
        let Some(game) = &mut self.game else {
            return;
        };
        let Some(handling) = game.handling() else {
            return;
        };
        match crate::tuning::act(target, handling) {
            crate::tuning::Action::Play(next) => {
                game.set_handling(next);
                self.panel.notice = None;
            }
            crate::tuning::Action::Save(handling) => {
                self.menu.prefs.custom = Some(handling);
                self.menu.prefs.custom_chosen = true;
                self.panel.notice = Some(match self.menu.prefs.save(self.prefs.as_ref()) {
                    Ok(()) => "Saved as Custom: Practice offers it".to_owned(),
                    Err(error) => format!("could not keep it: {error}"),
                });
            }
            crate::tuning::Action::Close => self.panel.open = false,
        }
    }

    /// The browser profile run ([`crate::web::Profile`]): `frames` animation frames of one
    /// tick each, the local fighter scripted as in the native offscreen run.
    #[cfg(target_arch = "wasm32")]
    #[must_use]
    pub fn profiled(mut self, frames: u32) -> Self {
        self.scripted = Some(0);
        self.profile = Some(crate::web::Profile::new(
            frames,
            self.game
                .as_ref()
                .and_then(Game::map)
                .unwrap_or(MapId::DEFAULT),
        ));
        self
    }

    /// One frame of the browser profile run; false once it is over.
    #[cfg(target_arch = "wasm32")]
    fn profiled_frame(&mut self) -> bool {
        if self.gpu.is_none() {
            // Not drawing yet: the timed frames start once the GPU is up.
            return true;
        }
        let Some(profile) = &mut self.profile else {
            return false;
        };
        if !profile.complete() {
            let started = profile.begin();
            if !self.advance(Instant::now(), 1.0 / f32::from(TICK_HZ)) {
                crate::fail("the scripted match failed");
                return false;
            }
            let Some(profile) = &mut self.profile else {
                return false;
            };
            profile.end(started);
        }
        if let Some(profile) = &self.profile
            && profile.complete()
            && !self.gpu.as_ref().is_some_and(|gpu| gpu.render_busy(true))
        {
            // The cover broken by then (shooter#60), for captures to say what they show.
            let broken: Vec<u16> =
                self.game
                    .as_ref()
                    .and_then(Game::snapshot)
                    .map_or_else(Vec::new, |snapshot| {
                        snapshot
                            .scenery
                            .iter()
                            .filter(|placeable| placeable.health == 0)
                            .map(|placeable| placeable.id)
                            .collect()
                    });
            profile.finish(&broken);
            return false;
        }
        true
    }

    /// The offscreen profile run ([`crate::offscreen`]): `game` drawn on `gpu`, the local
    /// fighter scripted, no window, event loop or gamepads.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn scripted(game: Game, gpu: Gpu) -> Self {
        let mut app = Self::offscreen(Some(game), gpu);
        app.scripted = Some(0);
        app
    }

    /// The app drawing to the offscreen `gpu` with no window, event loop or gamepads: `game`,
    /// or (none) the main menu, which [`Self::offscreen_frame`] and [`Self::click`] drive (the
    /// `menu_views` example's captures).
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn offscreen(game: Option<Game>, gpu: Gpu) -> Self {
        Self::offscreen_with(
            game,
            gpu,
            Rc::new(crate::prefs::MemoryPrefs::default()),
            Rc::new(saved::MemoryBuilds::default()),
        )
    }

    /// [`Self::offscreen`] keeping its preferences and active build in `prefs` and its saved
    /// builds in `builds` (in memory for [`Self::offscreen`]: a capture never touches the
    /// person's): an app made again on the same stores is the client restarted.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn offscreen_with(
        game: Option<Game>,
        gpu: Gpu,
        prefs: Rc<dyn PrefStore>,
        builds: Rc<dyn SavedBuilds>,
    ) -> Self {
        let now = Instant::now();
        let center = game
            .as_ref()
            .and_then(Game::local_center)
            .unwrap_or_default();
        let yaw = game
            .as_ref()
            .and_then(Game::map)
            .map_or(0, |map| map.arena_template().spawn_yaw);
        let mut app = Self {
            proxy: None,
            scripted: None,
            stage: None,
            window: None,
            gpu: None,
            look: Look::new(radians(yaw)),
            look_input: LookInput::default(),
            game,
            menu: Menu::new(prefs.clone()),
            previews: None,
            pictures: None,
            touch_look: false,
            density: 1.0,
            active: shooter_sim::robot::STARTER,
            active_name: String::new(),
            prefs,
            builds,
            menu_seconds: 0.0,
            match_label: None,
            match_seconds: 0.0,
            lookup: None,
            public_match: false,
            private_request: None,
            private_match: false,
            hosting: None,
            public_host: None,
            cursor: render_engine::glam::Vec2::ZERO,
            drawn: None,
            stations: Vec::new(),
            backdrop: Backdrop::default(),
            arena: None,
            controls: Controls::new(),
            pads: None,
            sounds: Sounds::new(),
            hud: Hud::default(),
            overlay: Overlay::default(),
            combat: Default::default(),
            selection: Selection::default(),
            repair_menu: RepairMenu::default(),
            shown: HudText::default(),
            board: false,
            panel: crate::tuning::Panel::default(),
            balance: crate::balance::Panel::default(),
            effects: None,
            actors: None,
            robots: None,
            kit_status: Some(KIT_LOADING.to_owned()),
            arena_art: None,
            tracker: Tracker::default(),
            corrosion: Default::default(),
            pending: Vec::new(),
            glows: vec![0.0; usize::from(u8::MAX)],
            swings: vec![f32::INFINITY; usize::from(u8::MAX)],
            local_swing: f32::INFINITY,
            started: now,
            last_frame: now,
            fps: FrameRate::default(),
            slowdown: Slowdown::default(),
            trace: crate::trace::Trace::requested(),
            accumulator: 0.0,
            previous_center: center,
            center,
            previous_eye: EYE,
            eye: EYE,
            follow: Follow::default(),
            precision: camera::Precision::default(),
            shot_rise: 0.,
            handoff: camera::Handoff::default(),
            sent: Intent::IDLE,
            builder: None,
            #[cfg(target_arch = "wasm32")]
            builder_shown: None,
            #[cfg(target_arch = "wasm32")]
            builder_readout: String::new(),
            captured: false,
            #[cfg(target_arch = "wasm32")]
            pointer_requested: false,
            driver: Driver::default(),
        };
        // The rebound controls kept in Settings (shooter#74).
        app.controls.set_keymap(app.menu.prefs.keys.clone());
        app.restore_active();
        app.attach(gpu);
        app
    }

    /// One frame of the offscreen profile run: exactly one tick, then the drawing.
    ///
    /// # Errors
    ///
    /// If the match fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn scripted_frame(&mut self) -> Result<(), String> {
        let tick = 1.0 / f32::from(TICK_HZ);
        if self.advance(Instant::now(), tick) {
            Ok(())
        } else {
            Err("the scripted match failed".into())
        }
    }

    /// The profile run plays `stage` (a staged scene) instead of the scripted person.
    #[must_use]
    pub const fn staged(mut self, stage: Option<Staged>) -> Self {
        self.stage = stage;
        self
    }

    /// The offscreen run's GPU (`--capture` reads its frames).
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub const fn gpu(&self) -> Option<&Gpu> {
        self.gpu.as_ref()
    }

    /// One frame of `seconds` of an offscreen app ([`Self::offscreen`]).
    ///
    /// # Errors
    ///
    /// If the match fails.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn offscreen_frame(&mut self, seconds: f32) -> Result<(), String> {
        if self.advance(Instant::now(), seconds) {
            Ok(())
        } else {
            Err("the match failed".into())
        }
    }

    /// Move the pointer without clicking in an offscreen builder frame.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn builder_hover(&mut self, x: f32, y: f32) {
        if let Some(builder) = &mut self.builder {
            builder.cursor_moved(x, y);
        }
    }

    /// A click (the primary button down and up) at `x`, `y` in an offscreen app's frame
    /// pixels, as a person's on the menu, the Workshop or a match's Leave button.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn click(&mut self, x: f32, y: f32) {
        self.cursor = render_engine::glam::Vec2::new(x, y);
        self.menu.cursor_moved(x, y);
        if self.in_menu() {
            self.menu.mouse(true);
            let choice = self.menu.mouse(false);
            self.menu_choice(choice);
        } else if let Some(builder) = &mut self.builder {
            builder.cursor_moved(x, y);
            let pressed = builder.mouse(false, true);
            let released = builder.mouse(false, false);
            self.builder_action(pressed.or(released));
        } else if let Some(target) = self.panel_target() {
            self.panel_click(target);
        } else if self.on_leave() {
            self.back_to_menu(None);
        }
    }

    /// Draws an offscreen app's builder as on a phone held sideways whose screen has `density`
    /// pixels to a CSS pixel.
    #[cfg(not(target_arch = "wasm32"))]
    pub const fn as_phone(&mut self, density: f32) {
        self.touch_look = true;
        self.density = density;
    }

    /// A finger's tap in an offscreen app's builder, in frame pixels.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn tap(&mut self, x: f32, y: f32) {
        let action = self.builder.as_mut().and_then(|builder| {
            let down = builder.touch(0, Finger::Down, x, y);
            down.or(builder.touch(0, Finger::Up, x, y))
        });
        self.builder_action(action);
    }

    /// Wheel input for an offscreen rebuild close-up.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn orbit_zoom(&mut self, lines: f32) {
        if let Some(builder) = self.builder.as_mut().filter(|b| b.stage == Stage::Field) {
            builder.wheel(lines);
        }
    }

    /// One right drag in the offscreen rebuild camera, in window pixels.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn orbit_drag(&mut self, from: [f32; 2], to: [f32; 2]) {
        if let Some(builder) = self.builder.as_mut().filter(|b| b.stage == Stage::Field) {
            builder.cursor_moved(from[0], from[1]);
            builder.mouse(true, true);
            builder.cursor_moved(to[0], to[1]);
            builder.mouse(true, false);
        }
    }

    /// A key pressed (and typed) in an offscreen app, as a person's on the menu or the Workshop.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn press(&mut self, code: KeyCode) {
        if self.in_menu() {
            let choice = self.menu.key(code, None);
            self.menu_choice(choice);
        } else if self.controls.keymap().stroke(crate::controls::SALVAGE)
            == Some(crate::controls::Stroke::Key(code))
            && (self.in_field() || self.builder.is_none())
        {
            if self.in_field() {
                self.close_field();
            } else {
                self.controls.key_down(code, false);
                self.controls.key_up(code);
                self.open_rebuild();
            }
        } else if self.field_destruct(code) {
        } else if let Some(builder) = &mut self.builder {
            let action = builder.key(code);
            self.builder_action(action);
        } else if self.controls.keymap().stroke(crate::controls::COLLECT)
            == Some(crate::controls::Stroke::Key(code))
        {
            self.controls.key_down(code, false);
            self.controls.key_up(code);
        } else if code == KeyCode::KeyZ {
            self.sync_wield(true);
        } else if code == KeyCode::F7 {
            self.toggle_panel();
        } else if code == KeyCode::F8 {
            self.toggle_balance();
        }
    }

    /// Clicks the balance panel's `target` in an offscreen app, as a person would; whether it
    /// was there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn click_balance(&mut self, target: crate::balance::Target) -> bool {
        let Some((width, height)) = self.gpu.as_ref().map(|gpu| gpu.size()) else {
            return false;
        };
        let Some(at) = self.balance.at(width, height, target) else {
            return false;
        };
        self.cursor = at;
        self.balance_target() == Some(target) && self.balance_click()
    }

    /// The balance the match playing plays.
    #[must_use]
    pub fn match_balance(&self) -> Option<shooter_sim::balance::Balance> {
        self.game.as_ref().and_then(Game::balance)
    }

    /// Where the handling panel's `target` is while it is open (an offscreen app's frame
    /// pixels): scripted checks click it (shooter#223).
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn panel_at(&self, target: crate::tuning::Target) -> Option<render_engine::glam::Vec2> {
        let (width, height) = self.gpu.as_ref()?.size();
        self.panel
            .open
            .then(|| crate::tuning::at(width, height, target))
            .flatten()
    }

    /// The handling the match playing plays (shooter#223).
    #[must_use]
    pub fn match_handling(&self) -> Option<shooter_sim::handling::Handling> {
        self.game.as_ref().and_then(Game::handling)
    }

    /// `text` typed in an offscreen app's menu (into the field being edited).
    #[cfg(not(target_arch = "wasm32"))]
    pub fn type_text(&mut self, text: &str) {
        for character in text.chars() {
            self.menu.key(KeyCode::KeyA, Some(&character.to_string()));
        }
    }

    /// Turns an offscreen app's camera toward the nearest other living fighter, as a person
    /// looking for a fight would, so a scripted capture shows the match rather than wherever the
    /// spawn faced (shooter#63). Whether there was one to face.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn face_nearest_fighter(&mut self) -> bool {
        let Some(game) = self.game.as_ref() else {
            return false;
        };
        let (Some(me), Some(local), Some(snapshot)) =
            (game.local_center(), game.local_slot(), game.snapshot())
        else {
            return false;
        };
        let nearest = snapshot
            .fighters
            .iter()
            .filter(|fighter| fighter.slot != local && fighter.alive)
            .filter_map(|fighter| game.other_center(fighter.slot, 0.0))
            .map(|at| (at[0] - me[0], at[2] - me[2]))
            .min_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
        let Some((dx, dz)) = nearest else {
            return false;
        };
        self.look.yaw = dx.atan2(dz);
        self.look.pitch = 0.0;
        self.look_input = LookInput::default();
        true
    }

    /// How many people (not bots) a hosted match's latest snapshot holds: whether the other
    /// clients joining the same host are in it too (shooter#63). None outside a hosted match.
    #[must_use]
    pub fn hosted_people(&self) -> Option<usize> {
        match &self.game {
            Some(game @ Game::Online(_)) => game.snapshot().map(|snapshot| {
                snapshot
                    .fighters
                    .iter()
                    .filter(|fighter| {
                        matches!(fighter.controller, shooter_sim::Controller::Human(_))
                    })
                    .count()
            }),
            _ => None,
        }
    }

    /// What the match playing is, as its label says (a private match's names its room code and
    /// invitation link, shooter#157).
    #[must_use]
    pub fn match_label(&self) -> Option<&str> {
        self.match_label.as_deref()
    }

    /// Whether an offscreen app's match is on a host and has been admitted (its snapshots name
    /// the map), and its status line.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn hosted(&self) -> Option<(bool, Option<String>)> {
        match &self.game {
            Some(game @ Game::Online(_)) => Some((
                game.local_slot().is_some(),
                game.status().map(str::to_owned),
            )),
            _ => None,
        }
    }

    /// The menu's readout ([`Menu::readout`]): where its items are, in an offscreen app's frame
    /// pixels; none outside the menu.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn menu_readout(&self) -> Option<String> {
        self.in_menu().then(|| self.menu.readout())
    }

    /// The Leave button of an offscreen app's match while the pointer is free (frame pixels).
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn leave_at(&self) -> Option<render_engine::glam::Vec2> {
        self.leave_button().map(crate::menu::Rect::centre)
    }

    /// The match's map and fighters, while one plays.
    #[must_use]
    pub fn playing(&self) -> Option<(Option<MapId>, Option<usize>)> {
        self.game.as_ref().map(|game| (game.map(), game.slots()))
    }

    /// The build the local robot of the match playing is configured as, and whether the match
    /// runs in this process (no host, nothing connecting).
    #[must_use]
    pub fn played(&self) -> Option<(Option<shooter_sim::Assembly>, bool)> {
        self.game
            .as_ref()
            .map(|game| (game.configured(), game.in_process()))
    }

    /// The active build the menu's matches play and the save it was readied as (empty: none).
    #[must_use]
    pub fn active(&self) -> (shooter_sim::Assembly, &str) {
        (self.active, &self.active_name)
    }

    /// The open builder's readout ([`Builder::readout`]), as the page's `window.shooterBuilder`.
    #[must_use]
    pub fn workbench_readout(&self) -> Option<String> {
        self.builder.as_ref().map(Builder::readout)
    }

    /// The GPU is up: the effects and actors go into its world (and the arena, once known).
    fn attach(&mut self, mut gpu: Gpu) {
        self.effects = Some(Effects::new(&mut gpu.world));
        #[cfg(target_arch = "wasm32")]
        {
            // Start the synchronous atmosphere work early on a saved Potato
            // menu. Direct matches only need it if the player leaves for Settings.
            if self.in_menu() && !self.menu.prefs.graphics.full_resolution() {
                gpu.prime_menu_graphics();
            } else {
                self.prime_after_menu = true;
            }
        }
        #[cfg(not(target_arch = "wasm32"))]
        if self.in_menu() {
            gpu.prime_menu_graphics();
        }
        self.actors = Some(Actors::new(&mut gpu.world));
        // A new world has none of the old one's textures.
        self.pictures = None;
        self.previews = Previews::new(&mut gpu.world)
            .inspect_err(|error| crate::log(error))
            .ok();
        #[cfg(not(target_arch = "wasm32"))]
        self.robots_ready(&mut gpu, robots::load::read());
        #[cfg(not(target_arch = "wasm32"))]
        self.arena_ready(&mut gpu, robots::load::read_arena());
        if let Some(window) = &self.window {
            let size = window.inner_size();
            gpu.resize(size.width, size.height);
            window.request_redraw();
        }
        self.gpu = Some(gpu);
        self.draw_map();
        self.last_frame = Instant::now();
    }

    /// The kit is read (or failed): its robots go into `gpu`'s world, or the HUD says why the
    /// fighters stay boxes.
    fn robots_ready(&mut self, gpu: &mut Gpu, kit: Result<robots::kit::KitData, String>) {
        match kit.and_then(|kit| Robots::new(&mut gpu.world, kit)) {
            Ok(robots) => {
                self.robots = Some(robots);
                self.kit_status = None;
                warm_up(gpu);
            }
            Err(error) => {
                crate::log(&error);
                self.kit_status = Some(format!("{error}: box placeholders stand in"));
            }
        }
    }

    /// In the browser: the kit fetch is done and the GPU is up.
    #[cfg(target_arch = "wasm32")]
    fn poll_kit(&mut self) {
        if self.gpu.is_none() {
            return;
        }
        let Some(fetched) = self.kit_inbox.borrow_mut().take() else {
            return;
        };
        let start = self.trace.as_ref().map(|_| Instant::now());
        let kit = fetched.and_then(robots::load::Prepared::finish);
        if let (Some(trace), Some(start)) = (&mut self.trace, start) {
            trace.frame.decode_ms += start.elapsed().as_secs_f64() * 1000.;
        }
        if let Some(mut gpu) = self.gpu.take() {
            self.robots_ready(&mut gpu, kit);
            self.gpu = Some(gpu);
        }
    }

    /// In the browser: the arena kit fetch is done and the GPU is up.
    #[cfg(target_arch = "wasm32")]
    fn poll_arena(&mut self) {
        if self.gpu.is_none() {
            return;
        }
        let Some(fetched) = self.arena_inbox.borrow_mut().take() else {
            return;
        };
        let start = self.trace.as_ref().map(|_| Instant::now());
        let kit = fetched.and_then(robots::load::Prepared::finish);
        if let (Some(trace), Some(start)) = (&mut self.trace, start) {
            trace.frame.decode_ms += start.elapsed().as_secs_f64() * 1000.;
        }
        if let Some(mut gpu) = self.gpu.take() {
            self.arena_ready(&mut gpu, kit);
            self.gpu = Some(gpu);
        }
    }

    /// The arena kit is read (or failed): its modules go into `gpu`'s world, or a kit-built map
    /// is drawn as boxes and the HUD says why.
    fn arena_ready(&mut self, gpu: &mut Gpu, kit: Result<robots::kit::KitData, String>) {
        let art = kit.and_then(|kit| ArenaArt::new(&mut gpu.world, kit));
        if let Err(error) = &art {
            crate::log(error);
        }
        self.arena_art = Some(art);
    }

    /// Why a kit-built map is drawn as boxes, if it is: for the HUD.
    fn arena_status(&self) -> Option<String> {
        let map = self.drawn?;
        let Some(Err(error)) = &self.arena_art else {
            return None;
        };
        Some(format!("{error}: {map} is drawn as boxes"))
    }

    /// Puts the match's arena into the GPU's world once both are there (a host may play each round
    /// on another map), or in the menu its live view's.
    fn draw_map(&mut self) {
        let map = match &self.game {
            Some(game) => game.map(),
            None => Some(self.menu.backdrop()),
        };
        if let Some(map) = map {
            self.show_arena(map);
        }
    }

    /// Draws `map`'s arena in the GPU's world in place of the one there, once the arena kit is read
    /// or has failed.
    fn show_arena(&mut self, map: MapId) {
        if self.drawn == Some(map) {
            return;
        }
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        let arena = map.arena();
        if self.arena_art.is_none() {
            return;
        }
        if let Some(old) = self.arena.take() {
            old.remove(&mut gpu.world);
        }
        let art = self.arena_art.as_ref().and_then(|art| art.as_ref().ok());
        self.arena = Some(scene::build_map(&mut gpu.world, map, &arena, art));
        if let Some(actors) = &mut self.actors {
            actors.lay(&mut gpu.world, map, &arena);
        }
        warm_up(gpu);
        self.backdrop = Backdrop::of(map, &arena);
        self.drawn = Some(map);
        self.stations.clone_from(&arena.stations);
        if let Some(effects) = &mut self.effects {
            effects.enter(&mut gpu.world, arena);
        }
    }

    /// The drawn arena's placeables as the match's latest snapshot has them (the host's word
    /// online, the in-process match's in practice): the renderer keeps no damage of its own.
    fn show_scenery(&mut self) {
        let (Some(gpu), Some(placed), Some(Ok(art)), Some(snapshot)) = (
            &mut self.gpu,
            self.arena.as_ref().and_then(|arena| arena.placed.as_ref()),
            &self.arena_art,
            self.game.as_ref().and_then(Game::snapshot),
        ) else {
            return;
        };
        art.show(&mut gpu.world, placed, &snapshot.scenery);
    }

    /// The drawn arena's lifts and belts `blend` (0..1) of a tick after the one before the last,
    /// as the local fighter is drawn (predicted online).
    fn show_machinery(&mut self, blend: f32) {
        let (Some(gpu), Some(placed), Some(machinery)) = (
            &mut self.gpu,
            self.arena.as_ref().and_then(|arena| arena.placed.as_ref()),
            self.game.as_ref().and_then(Game::machinery),
        ) else {
            return;
        };
        ArenaArt::run(&mut gpu.world, placed, machinery, blend);
    }

    /// One frame of the main menu: its live view (the arena it shows and the robot the next
    /// match plays, the camera turning slowly round it; in Practice the chosen arena from above)
    /// under the menu's items.
    fn menu_frame(&mut self, seconds: f32) {
        self.menu_seconds += seconds;
        self.draw_map();
        self.pending.clear();
        let Some(gpu) = &mut self.gpu else {
            return;
        };
        // The backdrop's pads, and no control point under the menu (shooter#59).
        if let Some(actors) = &mut self.actors {
            actors.zone(&mut gpu.world, None, Vec3::ZERO);
        }
        if let Some(window) = &self.window {
            let size = window.inner_size();
            self.menu.resize(size.width, size.height);
        }
        let spot = self.backdrop;
        let drawn = self.drawn == Some(self.menu.backdrop());
        let time = self.menu_seconds;
        let (eye, target) = if self.menu.screen == crate::menu::Screen::Practice {
            // Keep the camera inside a roofed arena.
            if let Some(view) = scene::interior_view(self.menu.backdrop(), time) {
                view
            } else {
                let angle = 0.7 + time * 0.05;
                (
                    Vec3::new(angle.cos(), 0.0, angle.sin()) * 0.8 * spot.half
                        + Vec3::Y * 0.75 * spot.half,
                    Vec3::ZERO,
                )
            }
        } else {
            // The robot from in front, the arena behind it, the camera swaying slowly round it;
            // the robot right of the menu's column.
            let sway = 0.35 * (time * 0.12).sin();
            let (sin, cos) = sway.sin_cos();
            let back = Vec3::new(
                spot.view.x * cos - spot.view.z * sin,
                0.0,
                spot.view.x * sin + spot.view.z * cos,
            );
            let eye = spot.robot + back * 4.0 + Vec3::Y * 0.7;
            let right = Vec3::Y.cross(back).normalize_or_zero();
            (eye, spot.robot + Vec3::Y * 0.1 - right * 1.5)
        };
        let robot = drawn.then(|| RobotView {
            slot: crate::builder::view::BENCH_SLOT,
            build: self.active,
            state: RobotState {
                center: spot.robot,
                forward: spot.view,
                velocity: Vec3::ZERO,
                hook: None,
                since_fired: f32::INFINITY,
                fired: shooter_sim::Instance::default(),
                tube: 0,
                recent: robots::pose::Recent::NONE,
                held: shooter_sim::robot::BETA
                    .weapons(&self.active)
                    .next()
                    .unwrap_or_default(),
                energy: 1.0,
                swing: None,
                dead_for: None,
            },
            glow: 0.0,
            parts: robots::PartStates::default(),
            highlight: None,
        });
        if let Some(robots) = &mut self.robots {
            let views: Vec<RobotView> = robot.into_iter().collect();
            if let Err(error) = robots.update(&mut gpu.world, &views, seconds) {
                crate::log(&error);
            }
        }
        let (width, height) = gpu.size();
        let loading = if !drawn {
            Some("Loading the arena")
        } else if self.kit_status.is_some() {
            Some("Loading the robot kit")
        } else {
            None
        };
        let note = if self.menu.screen == crate::menu::Screen::Settings {
            if self.menu.graphics_pending {
                Some("Preparing graphics")
            } else {
                loading.or(self.fps.label.as_deref())
            }
        } else {
            loading
        };
        let ui = self.menu.frame(width, height, self.previews.as_ref(), note);
        let lighting = self
            .drawn
            .map_or(scene::Lighting::GREYBOX, scene::Lighting::of);
        let mut scene = scene::frame(
            eye,
            (target - eye).normalize_or(Vec3::NEG_Z),
            Vec::new(),
            &lighting,
        );
        if !drawn {
            scene.clear_color = Vec3::new(0.05, 0.07, 0.1);
            scene.sky = None;
        }
        gpu.set_lighting(lighting);
        if let Err(error) = gpu.render_traced(&mut scene, &ui, 0, self.trace.as_mut()) {
            crate::log(&error);
        }
        #[cfg(target_arch = "wasm32")]
        {
            if std::mem::take(&mut self.prime_after_menu) {
                gpu.prime_menu_graphics();
            } else {
                self.sounds.prepare_next();
            }
            if self.menu.screen == crate::menu::Screen::Settings {
                gpu.prime_settings();
            }
            self.publish(self.menu.readout());
        }
    }

    /// `window.shooterMenu = <json>`, when it changed: what the menu (or the match, or the
    /// Workshop) shows, for scripted checks of the page.
    #[cfg(target_arch = "wasm32")]
    fn publish(&mut self, readout: String) {
        if readout != self.menu_readout {
            crate::web::publish_menu(&readout);
            self.menu_readout = readout;
        }
    }

    /// What a match shows for scripted checks: its map, fighters, label and the Leave button.
    #[cfg(target_arch = "wasm32")]
    fn match_readout(&self) -> String {
        let game = self.game.as_ref();
        let leave = self.leave_button().map(|rect| {
            let at = rect.centre();
            let (Some(window), Some(gpu)) = (&self.window, &self.gpu) else {
                return serde_json::json!({ "name": "Leave", "at": [at.x, at.y] });
            };
            let size = window.inner_size();
            let (width, height) = gpu.size();
            #[allow(clippy::cast_precision_loss)]
            let scale = (
                size.width as f32 / width.max(1) as f32,
                size.height as f32 / height.max(1) as f32,
            );
            serde_json::json!({
                "name": "Leave",
                "at": [(at.x * scale.0).round(), (at.y * scale.1).round()],
            })
        });
        serde_json::json!({
            "screen": if self.builder.as_ref().is_some_and(|b| b.stage == Stage::Workshop) {
                "Workshop"
            } else {
                "Match"
            },
            "map": game.and_then(Game::map).map(MapId::as_str),
            "fighters": game.and_then(Game::slots),
            "inProcess": game.is_some_and(Game::in_process),
            "people": self.hosted_people(),
            "label": self.match_label,
            "graphics": self.menu.prefs.graphics.name(),
            "graphicsPending": self.menu.graphics_pending,
            "averageFps": self.fps.average,
            "build": shooter_sim::wire::encode_build(&self.active)
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>(),
            "targets": leave.into_iter().collect::<Vec<_>>(),
            // The controls as played (shooter#74's browser checks): the mouse captured (pointer
            // locked, or the touch controls playing), precision aim held and its zoom, the mouse
            // buttons the control layout reads, the drawn size, and what the last input sent.
            "captured": self.captured,
            "aim": self.controls.aim_held(),
            "zoom": self.precision.zoom(),
            "buttons": self.controls.pressed([0, 0]).buttons,
            "size": self.gpu.as_ref().map(|gpu| { let (w, h) = gpu.size(); [w, h] }),
            "sent": {
                "jump": self.sent.jump,
                "fire": self.sent.fire,
                "tracking": self.sent.motors.tracking(),
                "triggers": self.sent.triggers.parts().len(),
            },
        })
        .to_string()
    }

    fn capture(&mut self, captured: bool) {
        let Some(window) = &self.window else {
            return;
        };
        if captured {
            let grabbed = window
                .set_cursor_grab(CursorGrabMode::Locked)
                .or_else(|_| window.set_cursor_grab(CursorGrabMode::Confined));
            if let Err(error) = grabbed {
                crate::log(&format!("pointer lock refused: {error}"));
                return;
            }
            window.set_cursor_visible(false);
            self.sounds.unlock();
        } else {
            let _ = window.set_cursor_grab(CursorGrabMode::None);
            window.set_cursor_visible(true);
        }
        self.captured = captured;
        #[cfg(target_arch = "wasm32")]
        {
            // Browser lock requests complete asynchronously. Releasing a pending
            // request on the next frame can cancel the click that initiated it.
            self.pointer_requested = captured && !self.touch.on() && !crate::web::pointer_locked();
            self.captured = captured && !self.pointer_requested;
        }
        self.look_input = LookInput::default();
    }

    /// What the page's unseen input holds ([`crate::typing`]), into the field typed into. With
    /// none (a match started meanwhile) the keys go back to the game.
    #[cfg(target_arch = "wasm32")]
    fn poll_typing(&mut self) {
        let Some(typed) = crate::web::typed() else {
            return;
        };
        let taken = if self.in_menu() {
            self.menu.typed(typed)
        } else if let Some(builder) = &mut self.builder {
            builder.typed(&typed)
        } else {
            false
        };
        if !taken {
            crate::web::stop_typing();
        }
    }

    /// The page's touch controls ([`crate::touch`]): their stick and buttons pressed and released
    /// as keys and the primary mouse button, their look pad's drag as mouse movement.
    #[cfg(target_arch = "wasm32")]
    fn poll_touch(&mut self) {
        let mut frame = crate::web::touch();
        // The builder has the screen while it is open: the touch controls let go until it closes,
        // except the move stick while a robot is reassembled on its feet.
        let field = self.in_field();
        frame.on &= (self.builder.is_none() || field) && self.game.is_some();
        if field {
            frame.held = 0;
            frame.look = [0.0; 2];
        }
        if frame.on != self.touch.on() {
            // Tapping to play is the touch controls' capture: no pointer to lock.
            self.captured = frame.on;
            if frame.on {
                self.sounds.unlock();
            }
        }
        let changes = self.touch.update(&frame);
        for key in changes.released {
            self.controls.key_up(key);
        }
        for key in changes.pressed {
            self.controls.key_down(key, false);
        }
        for action in changes.actions_released {
            self.controls.press_action(action, false);
        }
        for action in changes.actions_pressed {
            self.controls.press_action(action, true);
        }
        match changes.fire {
            Some(true) => self.controls.mouse_down(PRIMARY_BUTTON),
            Some(false) => self.controls.mouse_up(PRIMARY_BUTTON),
            None => {}
        }
        let all_guns = u16::from(shooter_sim::bindings::ALL_GUNS_BUTTON);
        match changes.all_guns {
            Some(true) => self.controls.mouse_down(all_guns),
            Some(false) => self.controls.mouse_up(all_guns),
            None => {}
        }
        if changes.edit && self.local_dead() {
            self.edit_robot();
        }
        if self.captured && !frame.on {
            let [dx, dy] = frame.look;
            if dx != 0. || dy != 0. {
                self.mouse_motion(dx, dy);
                if let Some(trace) = &mut self.trace {
                    trace.frame.locked_motion = Some(frame.look);
                }
            }
        }
        if frame.on {
            self.board = self.touch.board();
            let [dx, dy] = frame
                .look
                .map(|pixels| pixels * crate::touch::LOOK_COUNTS_PER_PIXEL);
            if dx != 0.0 || dy != 0.0 {
                self.mouse_motion(dx, dy);
            }
        }
    }

    fn mouse_motion(&mut self, dx: f64, dy: f64) {
        self.look_input.mouse_scaled(
            dx,
            dy,
            self.precision.sensitivity() * self.menu.prefs.look_share(),
        );
        self.driver.mouse(dx, dy);
    }

    fn poll_pads(&mut self) -> PadState {
        let mut state = PadState::default();
        let Some(pads) = &mut self.pads else {
            return state;
        };
        while pads.next_event().is_some() {}
        use gilrs::{Axis, Button};
        const BUTTONS: [(Button, usize); 17] = [
            (Button::South, 0),
            (Button::East, 1),
            (Button::West, 2),
            (Button::North, 3),
            (Button::LeftTrigger, 4),
            (Button::RightTrigger, 5),
            (Button::LeftTrigger2, 6),
            (Button::RightTrigger2, 7),
            (Button::Select, 8),
            (Button::Start, 9),
            (Button::LeftThumb, 10),
            (Button::RightThumb, 11),
            (Button::DPadUp, 12),
            (Button::DPadDown, 13),
            (Button::DPadLeft, 14),
            (Button::DPadRight, 15),
            (Button::Mode, 16),
        ];
        // gilrs reports stick Y up positive; the standard layout has it down positive.
        const AXES: [(Axis, usize, f32); 4] = [
            (Axis::LeftStickX, standard::LEFT_X as usize, 1.0),
            (Axis::LeftStickY, standard::LEFT_Y as usize, -1.0),
            (Axis::RightStickX, standard::RIGHT_X, 1.0),
            (Axis::RightStickY, standard::RIGHT_Y, -1.0),
        ];
        for (_, pad) in pads.gamepads() {
            for (button, index) in BUTTONS {
                let value = pad.button_data(button).map_or(0.0, |data| data.value());
                state.buttons[index] = state.buttons[index].max(value);
            }
            for (axis, index, sign) in AXES {
                let value = pad.value(axis) * sign;
                if value.abs() > state.axes[index].abs() {
                    state.axes[index] = value;
                }
            }
        }
        state
    }

    fn sync_wield(&mut self, toggle: bool) {
        let Some((me, _)) = self.game.as_ref().and_then(Game::local_fighter) else {
            return;
        };
        let reserved = self.driver.layout.as_ref().is_some_and(|layout| {
            let z = shooter_sim::bindings::key("KeyZ").map(shooter_sim::bindings::Source::Key);
            layout.bindings.iter().any(|b| Some(b.source) == z)
        });
        let free = !reserved && !self.controls.keymap().uses_z();
        let before = self.controls.keymap().paired();
        let available = self.controls.wield(
            me.parts.instances(&me.build),
            self.menu.prefs.keys.preference(),
            toggle && free,
        );
        self.overlay.can_toggle = available && free;
        if !before && self.controls.keymap().paired() {
            self.precision = camera::Precision::default();
        }
    }

    /// One local tick: the controls become an intent, the match ticks, and its events play.
    fn tick(&mut self, now: Instant) -> bool {
        self.sync_wield(false);
        let (forward, strafe) = self.controls.movement();
        let repairs = self.controls.take_repairs();
        // Presses toggle the self-destruct (shooter#131): two in one tick cancel out.
        let destruct = self.controls.take_destructs() % 2 == 1;
        self.open_rebuild();
        let intent = if let Some(tick) = self.scripted {
            self.scripted = Some(tick + 1);
            let intent = match self.stage {
                // Staged once the local fighter is in the match, then held there.
                Some(stage) => {
                    if tick == 1
                        && let Err(error) = self.game.as_mut().map_or(Ok(()), |game| {
                            game.stage(stage.feet(), stage.yaw(), &stage.salvage(), stage.lame())
                        })
                    {
                        crate::log(&format!("the staged scene: {error}"));
                    }
                    stage.intent(tick)
                }
                None => scripted_intent(0, tick),
            };
            self.look = Look::new(radians(intent.yaw));
            self.look.pitch = f32::from(intent.pitch) / 65_536.0 * std::f32::consts::TAU;
            intent
        } else if self.in_field() {
            self.repair_menu = RepairMenu::default();
            let pressed = shooter_sim::bindings::Pressed::wasd(forward, strafe);
            let motors = self
                .game
                .as_ref()
                .and_then(Game::local_fighter)
                .map(|(me, _)| {
                    self.driver
                        .actions(&me.build, me.parts.lost(), pressed)
                        .motors
                })
                .unwrap_or_default();
            Intent {
                forward,
                strafe,
                motors,
                yaw: self.look.sim_yaw(),
                pitch: self.look.kicked(self.shot_rise).sim_pitch(),
                rebuild: self.builder.as_mut().and_then(Builder::take_rebuild),
                destruct,
                ..Intent::IDLE
            }
        } else if self.builder.is_some() {
            // In the builder: Edit Robot held, the robot dead and waiting (D2.i70.11).
            self.repair_menu = RepairMenu::default();
            Intent {
                yaw: self.look.sim_yaw(),
                pitch: self.look.kicked(self.shot_rise).sim_pitch(),
                edit: true,
                ..Intent::IDLE
            }
        } else {
            // The wheel and Q/E step through the weapons the robot still has, from the one it
            // holds as predicted; the host decides. While the repair menu is open they move
            // through it instead, and R there repairs the part chosen (the host decides too).
            let mut steps = self.controls.take_steps();
            let repair = self.repair_menu.tick(
                self.game
                    .as_ref()
                    .and_then(Game::local_fighter)
                    .map(|(me, _)| me),
                repairs,
                &mut steps,
            );
            let select = match self.game.as_ref().and_then(Game::local_fighter) {
                Some((me, _)) => self.selection.intent(
                    self.controls.selected(),
                    steps,
                    me.arsenal.held,
                    &me.instances(),
                ),
                None => {
                    self.selection = Selection::default();
                    self.controls.selected().map(Select::Weapon)
                }
            };
            // The robot's actuators through the person's control layout (shooter#74): the keys
            // and buttons held and the mouse's movement while the game has it, and the guns its
            // direct weapon buttons and groups fire (shooter#127; only with the mouse captured,
            // like the primary trigger).
            let mouse = self.driver.take_mouse();
            let actions = match self.game.as_ref().and_then(Game::local_fighter) {
                Some((me, _)) => {
                    let pressed = self
                        .controls
                        .pressed(if self.captured { mouse } else { [0, 0] });
                    let pressed = if self.captured {
                        pressed
                    } else {
                        // Without the mouse, its buttons do nothing (the click that captures).
                        shooter_sim::bindings::Pressed {
                            buttons: 0,
                            ..pressed
                        }
                    };
                    let mut actions = self.driver.actions(&me.build, me.parts.lost(), pressed);
                    if self.captured && self.controls.keymap().paired() {
                        self.controls
                            .pair_triggers(&me.instances(), &mut actions.triggers);
                    }
                    shooter_sim::bindings::Actions {
                        triggers: if self.captured {
                            actions.triggers
                        } else {
                            shooter_sim::weapons::Triggers::NONE
                        },
                        ..actions
                    }
                }
                None => shooter_sim::bindings::Actions::default(),
            };
            Intent {
                forward,
                strafe,
                motors: actions.motors,
                triggers: actions.triggers,
                yaw: self.look.sim_yaw(),
                jump: self.controls.jump_held(),
                sprint: self.controls.sprint_held(),
                crouch: self.controls.crouch_held(),
                pitch: self.look.kicked(self.shot_rise).sim_pitch(),
                // Only a captured mouse shoots: the click that captures it does not.
                fire: self.captured && self.controls.fire_held(),
                melee: self.captured && self.controls.melee_held(),
                // The grapple module's own key (shooter#104); the host refuses it without one.
                grapple: self.captured && self.controls.grapple_held(),
                select,
                edit: false,
                repair,
                // Armed or cancelled by its own key; the host decides.
                destruct,
                salvage: false,
                first_person: self.menu.prefs.first_person,
                rebuild: self
                    .controls
                    .take_collect()
                    .then_some(shooter_sim::salvage::Rebuild::Collect),
            }
        };
        let Some(game) = self.game.as_mut() else {
            return true;
        };
        self.sent = intent;
        let tick = match game.tick_traced(intent, self.trace.as_mut()) {
            Ok(tick) => tick,
            Err(error) => {
                crate::log(&format!("the match failed: {error}"));
                return false;
            }
        };
        self.follow_builder();
        if self.in_field() {
            self.field_update(false);
        }
        let local = self.game.as_ref().and_then(Game::local_slot);
        self.previous_eye = self.eye;
        // The eye stays at its height (it dipped into a slide before shooter#133).
        self.eye = EYE;
        self.previous_center = self.center;
        let respawned = tick
            .events
            .iter()
            .any(|event| matches!(event, Event::Spawned { slot, .. } if Some(*slot) == local));
        if let Some(center) = self.game.as_ref().and_then(Game::local_center) {
            if respawned {
                self.previous_center = center;
                self.follow.reset();
            }
            self.center = center;
        }
        let moved = (self.center[0] - self.previous_center[0])
            .hypot(self.center[2] - self.previous_center[2]);
        let elapsed_ms = (now - self.started).as_secs_f64() * 1_000.0;
        self.sounds
            .tick(tick.report, moved, &tick.events, local, elapsed_ms);
        let balance = self
            .game
            .as_ref()
            .and_then(Game::balance)
            .unwrap_or_default();
        if let Some((me, tick)) = self.game.as_ref().and_then(Game::local_fighter) {
            self.sounds.reloads(me, &balance, tick, elapsed_ms);
            if me.resupply.is_some() {
                self.sounds.resupplying(elapsed_ms);
            }
        }
        let seconds = 1.0 / f32::from(TICK_HZ);
        for glow in &mut self.glows {
            *glow = (*glow - 4.0 * seconds).max(0.0);
        }
        for swing in &mut self.swings {
            *swing += seconds;
        }
        self.local_swing += seconds;
        // Only locally confirmed or predicted shots kick the sight. Recovery
        // runs on simulation ticks, independent of render rate.
        self.shot_rise *= 0.84;
        for shot in tick.report.volley.shots() {
            if self.scripted.is_none() {
                let degrees: f32 = match shot.weapon {
                    Weapon::EnergyRifle => 0.68,
                    Weapon::PumpGun => 1.65,
                    Weapon::RailGun => 2.15,
                    Weapon::RocketLauncher => 1.9,
                    Weapon::Shotgun => 2.8,
                    _ => continue,
                };
                self.shot_rise = (self.shot_rise + degrees.to_radians() / self.precision.factor())
                    .min(3.6_f32.to_radians());
            }
        }
        self.tracker
            .tick(&tick.events, local, tick.report.volley.shots(), seconds);
        let world = self.game.as_ref().and_then(Game::world);
        self.corrosion.tick(&tick.events, world, seconds);
        if tick
            .report
            .volley
            .shots()
            .iter()
            .any(|fired| fired.weapon == Weapon::EnergyBlade)
        {
            self.local_swing = 0.0;
        }
        if let Some(trace) = &mut self.trace {
            trace.frame.shots += tick.report.volley.shots().len();
        }
        for event in &tick.events {
            match *event {
                Event::Hit {
                    victim,
                    attacker,
                    damage,
                    ..
                } => {
                    self.glows[usize::from(victim)] = 1.0;
                    if local.is_some() && attacker == local && Some(victim) != local && damage > 0 {
                        self.overlay.confirm_hit();
                    }
                }
                Event::Detached { slot, part, .. } if Some(slot) == local => {
                    if let Some((me, _)) = self.game.as_ref().and_then(Game::local_fighter)
                        && let Some(part) = me.build.part(part)
                        && let Some(kind) = shooter_sim::robot::BETA.part_type(part.kind)
                    {
                        self.overlay.record_loss(kind.label);
                    }
                }
                Event::Fired {
                    slot,
                    weapon: Weapon::EnergyBlade,
                    ..
                } if Some(slot) != local => self.swings[usize::from(slot)] = 0.0,
                Event::Spawned { slot, yaw } if Some(slot) == local => {
                    self.overlay.loss = None;
                    self.shot_rise = 0.;
                    self.look = Look::new(radians(yaw));
                    self.look_input = LookInput::default();
                }
                _ => {}
            }
        }
        if let Some(snapshot) = self.game.as_ref().and_then(Game::snapshot) {
            if let Some(me) = local.and_then(|id| snapshot.slot(id)).filter(|me| me.alive) {
                if self.combat.tick(me, snapshot, &tick.events, &self.stations) {
                    self.sounds.stored(elapsed_ms);
                }
            } else {
                self.combat = Default::default();
            }
            self.hud.events(snapshot, &tick.events, local);
            if self.gpu.is_some() && self.effects.is_some() {
                self.pending.push(Pending {
                    events: tick.events.clone(),
                    rockets: snapshot.rockets.clone(),
                    pellets: snapshot.pellets.clone(),
                });
            }
        }
        true
    }

    fn frame(&mut self) {
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        let window = self.fps.record(elapsed.as_secs_f64());
        let seconds = elapsed.as_secs_f32().min(0.25);
        self.lower_slow_graphics(window, seconds);
        self.last_frame = now;
        self.advance(now, seconds);
    }

    /// Steps the graphics down while a WebGL match stays slow, for people who have not picked a
    /// preset. For this session only: nothing is saved, and Settings overrides it for good.
    fn lower_slow_graphics(&mut self, window: Option<f64>, seconds: f32) {
        self.slowdown.shown = (self.slowdown.shown - seconds).max(0.0);
        let playing = self.game.is_some() && self.builder.is_none();
        if !playing
            || self.menu.prefs.graphics_chosen
            || !self.gpu.as_ref().is_some_and(Gpu::is_webgl)
        {
            self.slowdown.windows = 0;
            return;
        }
        let Some(rate) = window else { return };
        if self.slowdown.stays_slow(rate)
            && let Some(lower) = self.menu.prefs.graphics.lower()
        {
            crate::log(&format!(
                "{rate:.0} FPS: graphics lowered to {}",
                lower.name()
            ));
            self.menu.prefs.graphics = lower;
            self.slowdown.shown = Slowdown::NOTICE_SECONDS;
        }
    }

    /// `seconds` of play: the ticks they hold, then the drawing. False once the match fails.
    fn advance(&mut self, now: Instant, seconds: f32) -> bool {
        if self.gpu.is_none() {
            return self.advance_frame(now, seconds);
        }
        if let Some(trace) = &mut self.trace {
            trace.begin();
        }
        let ok = self.advance_frame(now, seconds);
        if let Some(trace) = &self.trace {
            trace.finish(
                self.game.as_ref().and_then(Game::snapshot).map(|s| s.tick),
                self.robots.is_some() && self.arena_art.as_ref().is_some_and(Result::is_ok),
                ok,
            );
        }
        ok
    }

    fn advance_frame(&mut self, now: Instant, seconds: f32) -> bool {
        if let Some(gpu) = &mut self.gpu {
            self.menu.graphics_pending = gpu.set_graphics(self.menu.prefs.graphics);
        }
        #[cfg(target_arch = "wasm32")]
        self.poll_kit();
        #[cfg(target_arch = "wasm32")]
        self.poll_arena();
        #[cfg(target_arch = "wasm32")]
        if self.pointer_requested && crate::web::pointer_locked() {
            self.pointer_requested = false;
            self.captured = true;
        } else if self.captured && !self.touch.on() && !crate::web::pointer_locked() {
            // The browser let go of the pointer (Escape): stop playing until the next click.
            self.capture(false);
        }
        #[cfg(target_arch = "wasm32")]
        self.poll_touch();
        #[cfg(target_arch = "wasm32")]
        self.poll_typing();

        self.follow_online();
        self.follow_private();
        self.follow_hosting();
        let pads = self.poll_pads();
        self.controls.poll_pads(&pads);
        let arm = self
            .game
            .as_ref()
            .and_then(Game::local_fighter)
            .and_then(|(fighter, _)| fighter.aim_arm())
            .map(|arm| arm.size());
        let rate = Look::rate(arm);
        self.look
            .advance(&mut self.look_input, &pads, rate, seconds);

        #[cfg(target_arch = "wasm32")]
        if self.page_menu != (self.game.is_none()) {
            self.page_menu = self.game.is_none();
            crate::web::show_menu(self.page_menu);
        }
        #[cfg(target_arch = "wasm32")]
        if self.page_balance != self.balance.open {
            self.page_balance = self.balance.open;
            crate::web::show_balance(self.page_balance);
        }
        if self.in_menu() {
            self.menu_frame(seconds);
            return true;
        }
        let tick = 1.0 / f32::from(TICK_HZ);
        // Before the match nothing plays: the match starts at Ready (and there is none in the
        // Workshop).
        let setup = self.game.is_none()
            || self
                .builder
                .as_ref()
                .is_some_and(|builder| builder.stage == Stage::Setup);
        self.accumulator = if setup {
            0.0
        } else {
            self.accumulator + seconds
        };
        #[cfg(target_arch = "wasm32")]
        let tick_start = self.profile.as_ref().map(|_| crate::web::now());
        let tick_clock = self.trace.as_ref().map(|_| Instant::now());
        let mut ticks = 0;
        while self.accumulator >= tick {
            self.accumulator -= tick;
            ticks += 1;
            if ticks > MAX_TICKS_PER_FRAME {
                self.accumulator = 0.0;
                break;
            }
            if !self.tick(now) {
                return false;
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let (Some(profile), Some(start)) = (&mut self.profile, tick_start) {
            profile.tick_ms.push(crate::web::now() - start);
        }
        if let (Some(trace), Some(clock)) = (&mut self.trace, tick_clock) {
            trace.frame.tick_ms = clock.elapsed().as_secs_f64() * 1000.;
            trace.frame.capped = ticks > MAX_TICKS_PER_FRAME;
            trace.frame.ticks = ticks.min(MAX_TICKS_PER_FRAME);
        }
        let ticks = ticks.min(MAX_TICKS_PER_FRAME);
        self.draw_map();
        self.show_scenery();
        #[cfg(target_arch = "wasm32")]
        {
            let shown = self.builder.is_some().then(|| self.in_field());
            if self.builder_shown != shown {
                self.builder_shown = shown;
                crate::web::show_builder(shown);
            }
        }
        self.dress_builder();
        let in_field = self.in_field();
        if let Some(builder) = &mut self.builder
            && !in_field
        {
            // The bench instead of the match: its effects are not shown.
            self.pending.clear();
            let Some(gpu) = &mut self.gpu else {
                return true;
            };
            if let Some(effects) = &mut self.effects {
                effects.reset(&mut gpu.world);
            }
            let (width, height) = gpu.size();
            let robots = self.robots.as_mut().map(|robots| (&mut gpu.world, robots));
            let (mut scene, ui) = builder.frame(robots, width, height, seconds);
            if let Err(error) = gpu.render_traced(&mut scene, &ui, ticks, self.trace.as_mut()) {
                crate::log(&error);
            }
            #[cfg(target_arch = "wasm32")]
            {
                let readout = builder.readout();
                if readout != self.builder_readout {
                    crate::web::publish_builder(&readout);
                    self.builder_readout = readout;
                }
                let readout = self.match_readout();
                self.publish(readout);
            }
            return true;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let readout = self.match_readout();
            self.publish(readout);
        }
        let blend = self.accumulator / tick;
        self.show_machinery(blend);
        let Some(game) = &self.game else {
            return true;
        };
        self.match_seconds += seconds;

        let center = Vec3::from(self.previous_center).lerp(Vec3::from(self.center), blend);
        #[allow(clippy::cast_precision_loss)]
        let eye_above_center = self.previous_eye + (self.eye - self.previous_eye) * blend
            - PLAYER_HALF_EXTENTS.y as f32;
        let eye = (center + Vec3::Y * eye_above_center) * METRES_PER_UNIT;
        let forward = Vec3::from(self.look.kicked(self.shot_rise).forward());
        let (_, right, _) = camera::basis(forward);
        self.sounds.listen(eye.to_array(), right.to_array());
        self.sounds.pump();
        // First person: from the eye, where the simulation then aims from too. Reassembling and dead
        // the person sees the robot.
        let first_person = self.menu.prefs.first_person
            && !in_field
            && game
                .local_fighter()
                .is_some_and(|(fighter, _)| fighter.alive());
        let camera = if first_person {
            self.follow.reset();
            eye
        } else {
            self.follow.shoulder(game.world(), eye, forward, seconds)
        };
        // Precision aim (shooter#132): only with the pointer captured, like every other action.
        let optic = game
            .local_fighter()
            .and_then(|(me, _)| shooter_sim::robot::BETA.mod_at(&me.build, me.arsenal.held.part));
        self.precision.equip(optic);
        self.precision
            .update(self.captured && self.controls.aim_held(), seconds);

        let local = game.local_slot();
        let snapshot = game.snapshot();
        // The physical debris where the host has it (shooter#75): its parts are drawn there, not
        // falling on their own.
        if let Some(snapshot) = snapshot {
            self.tracker.debris(&snapshot.debris);
        }
        // The modules lying on their pads (ready to take), and where dead carriers dropped them.
        #[allow(clippy::cast_precision_loss)]
        let ground = |center: Vec3i| {
            Vec3::from([center.x, center.y, center.z].map(|axis| axis as f32)) * METRES_PER_UNIT
        };
        let modules: Vec<(Vec3, ArenaModule)> = snapshot
            .iter()
            .flat_map(|snapshot| {
                let pads = snapshot
                    .pickups
                    .iter()
                    .filter(|pickup| pickup.ready_in == 0)
                    .filter_map(|pickup| match pickup.item {
                        Item::Module(module) => Some((ground(pickup.center), module)),
                        _ => None,
                    });
                let drops = snapshot
                    .drops
                    .iter()
                    .map(|drop| (ground(drop.center), drop.carried.module));
                pads.chain(drops)
            })
            .collect();
        // The ammunition dead robots dropped (shooter#185) and the pads' boxes.
        let packs: Vec<_> = snapshot
            .iter()
            .flat_map(|snapshot| {
                let pads = snapshot
                    .pickups
                    .iter()
                    .filter_map(|pickup| match pickup.item {
                        Item::Ammo(rounds) if pickup.ready_in == 0 => {
                            Some((ground(pickup.center) + Vec3::Y * DECK, rounds))
                        }
                        _ => None,
                    });
                let drops = snapshot.ammo_drops.iter();
                drops.map(|drop| (ground(drop.at), drop.rounds)).chain(pads)
            })
            .collect();
        let me = local.and_then(|slot| snapshot.and_then(|snapshot| snapshot.slot(slot)));
        // Dead: the countdown, and Edit Robot (B) to suspend it.
        let respawn_in = me.filter(|me| !me.alive).map(|me| me.respawn_in);
        // Its self-destruct counting down (shooter#131): the ticks left and the blast it would
        // set off now.
        let destruct = me.filter(|me| me.alive).and_then(|me| {
            let charge =
                shooter_sim::destruct::Charge::of(&me.build, &me.parts, me.energy, me.fuel);
            Some((me.destruct_in?, snapshot?.balance.destruct(charge)))
        });
        // Alive, not counting down and stranded: the hint that names the self-destruct (#182).
        let stranded = me.is_some_and(|me| {
            me.alive
                && me.destruct_in.is_none()
                && shooter_sim::destruct::stranded(&me.build, &me.parts, me.energy, me.fuel)
        });
        // Dropped ammunition in reach that the local robot has no room for (shooter#185).
        #[allow(clippy::cast_possible_truncation)]
        let ammo_here = me.filter(|me| me.alive).and_then(|me| {
            let feet = shooter_sim::physics::Vec3i::new(
                me.position[0].round() as i32,
                (me.position[1] - shooter_sim::session::HALF[1]).round() as i32,
                me.position[2].round() as i32,
            );
            snapshot?
                .ammo_drops
                .iter()
                .find(|drop| drop.reach(feet).is_some())
                .map(|drop| drop.rounds)
        });
        // The salvage lying about (shooter#184): each item where the host has it, and the one
        // the local robot would claim now (the nearest in reach of its feet), lit and named.
        let salvage_items: Vec<shooter_sim::salvage::Salvage> = snapshot
            .map(|snapshot| snapshot.salvage.clone())
            .unwrap_or_default();
        #[allow(clippy::cast_possible_truncation)]
        let claimable = me.filter(|me| me.alive).and_then(|me| {
            let feet = shooter_sim::physics::Vec3i::new(
                me.position[0].round() as i32,
                (me.position[1] - shooter_sim::session::HALF[1]).round() as i32,
                me.position[2].round() as i32,
            );
            shooter_sim::salvage::nearest_available(&salvage_items, feet, |id| {
                snapshot.is_none_or(|snap| snap.retrieving(id).is_none())
            })
            .map(|index| salvage_items[index])
        });
        // The resupply station in the local robot's reach (shooter#129) and what it does there:
        // the host's word on whether the station serves it, and its connected storage's room.
        #[allow(clippy::cast_possible_truncation)]
        let resupply_here = me.filter(|me| me.alive).and_then(|me| {
            let feet = shooter_sim::physics::Vec3i::new(
                me.position[0].round() as i32,
                (me.position[1] - shooter_sim::session::HALF[1]).round() as i32,
                me.position[2].round() as i32,
            );
            let (index, _) = shooter_sim::resupply::nearest(&self.stations, feet)?;
            let station = self.stations[index];
            let stores = shooter_sim::resupply::Stores {
                energy: me.energy,
                fuel: me.fuel,
                ammo: me.ammo,
                pool: shooter_sim::energy::Pool::attached(&me.build, &me.parts),
                magazines: shooter_sim::ammo::capacity(&me.build, &me.parts),
            };
            let state = if me
                .resupply
                .is_some_and(|serving| usize::from(serving.station) == index)
            {
                crate::overlay::Resupply::Refilling
            } else if shooter_sim::resupply::room(&stores, station.resource) {
                crate::overlay::Resupply::Ready
            } else {
                crate::overlay::Resupply::Full
            };
            Some((station.resource, state))
        });
        // The stations serving a robot now, lit for everyone.
        let serving: Vec<usize> = snapshot
            .map(|snapshot| {
                snapshot
                    .fighters
                    .iter()
                    .filter_map(|fighter| fighter.resupply)
                    .map(|serving| usize::from(serving.station))
                    .collect()
            })
            .unwrap_or_default();
        // Every robot whose self-destruct counts down, and the ticks left: a warning light
        // pulses on it for everyone.
        let mut warnings: Vec<(Vec3, u32)> = Vec::new();
        let alive = me.filter(|me| me.alive && game.local_center().is_some());
        // The robots' poses: each fighter shown alive, and the dead where they fell.
        let mut robot_views: Vec<RobotView> = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        let mut fighters: Vec<FighterView> = alive
            .map(|me| FighterView {
                // Not drawn while the camera is pulled into it.
                center: (in_field
                    || (first_person && self.robots.is_some())
                    || (!first_person && self.follow.reach() >= camera::HIDE_WITHIN))
                    .then(|| center * METRES_PER_UNIT),
                eye_above_center: eye_above_center * METRES_PER_UNIT,
                forward,
                health: crate::hud::chassis_share(me),
                glow: self.glows[usize::from(me.slot)],
                held: me.held.weapon,
                hook: game
                    .local_hook()
                    .map(|hook| Vec3::from(hook) * METRES_PER_UNIT),
                swing: swing_progress(self.local_swing),
                slot: me.slot,
                robot: false,
                rope: None,
                blade: None,
            })
            .into_iter()
            .collect();
        if let (Some(me), Some(view)) = (alive, fighters.first()) {
            let at = center * METRES_PER_UNIT;
            if let Some(ticks) = me.destruct_in {
                warnings.push((at, ticks));
            }
            self.tracker.seen(me.slot, at, forward, me.build, me.held);
            let frame = robots::track::rest_frame(&me.build, at, forward);
            self.tracker
                .parts(me.slot, &me.build, &me.parts, frame, game.world());
            self.corrosion.parts(me.slot, &me.build, &me.parts);
            if view.center.is_some() {
                let moved = Vec3::from(self.center) - Vec3::from(self.previous_center);
                let (fired, tube) = self.tracker.fired(me.slot);
                robot_views.push(RobotView {
                    slot: me.slot,
                    build: me.build,
                    state: RobotState {
                        center: at,
                        forward,
                        velocity: moved * f32::from(TICK_HZ) * METRES_PER_UNIT,
                        hook: view.hook,
                        since_fired: self.tracker.since_fired(me.slot),
                        fired,
                        tube,
                        recent: self.tracker.recent(me.slot),
                        held: me.held,
                        energy: energy_share(me),
                        swing: view.swing,
                        dead_for: None,
                    },
                    glow: view.glow,
                    parts: robots::PartStates::default(),
                    // The part the repair menu points at, or the one under repair.
                    highlight: game
                        .local_fighter()
                        .and_then(|(fighter, _)| self.repair_menu.highlight(fighter)),
                });
            }
        }
        // Where the others' parts are drawn (units), which is where the host checks a hitscan shot.
        let mut seen = Vec::new();
        #[allow(clippy::cast_precision_loss)]
        for fighter in snapshot.iter().flat_map(|snapshot| &snapshot.fighters) {
            if Some(fighter.slot) == local {
                continue;
            }
            let slot = usize::from(fighter.slot);
            let drawn = game.other_center(fighter.slot, blend);
            let view = FighterView {
                center: drawn.map(|center| Vec3::from(center) * METRES_PER_UNIT),
                eye_above_center: EYE_ABOVE_CENTER,
                forward: looking(fighter.yaw, fighter.pitch),
                health: crate::hud::chassis_share(fighter),
                glow: self.glows[slot],
                held: fighter.held.weapon,
                hook: fighter
                    .hook
                    .map(|hook| Vec3::from(hook.anchor_units()) * METRES_PER_UNIT),
                swing: swing_progress(self.swings[slot]),
                slot: fighter.slot,
                robot: false,
                rope: None,
                blade: None,
            };
            if let Some(center) = drawn.filter(|_| fighter.alive) {
                if let Some(ticks) = fighter.destruct_in {
                    warnings.push((Vec3::from(center) * METRES_PER_UNIT, ticks));
                }
                seen.push((
                    slot,
                    Hitboxes::place(&fighter.build, &fighter.parts, center, fighter.yaw),
                ));
                let at = Vec3::from(center) * METRES_PER_UNIT;
                self.tracker
                    .seen(fighter.slot, at, view.forward, fighter.build, fighter.held);
                let frame = robots::track::rest_frame(&fighter.build, at, view.forward);
                self.tracker.parts(
                    fighter.slot,
                    &fighter.build,
                    &fighter.parts,
                    frame,
                    game.world(),
                );
                (self.corrosion).parts(fighter.slot, &fighter.build, &fighter.parts);
                let (fired, tube) = self.tracker.fired(fighter.slot);
                robot_views.push(RobotView {
                    slot: fighter.slot,
                    build: fighter.build,
                    state: RobotState {
                        center: at,
                        forward: view.forward,
                        velocity: Vec3::from(fighter.velocity)
                            * f32::from(TICK_HZ)
                            * METRES_PER_UNIT,
                        hook: view.hook,
                        since_fired: self.tracker.since_fired(fighter.slot),
                        fired,
                        tube,
                        recent: self.tracker.recent(fighter.slot),
                        held: fighter.held,
                        energy: energy_share(fighter),
                        swing: view.swing,
                        dead_for: None,
                    },
                    glow: view.glow,
                    parts: robots::PartStates::default(),
                    highlight: None,
                });
            }
            fighters.push(view);
        }
        for (slot, remains) in self.tracker.dead() {
            // One destroyed in the air falls to the ground below it.
            let fallen = game
                .world()
                .and_then(|world| robots::track::above_ground(world, remains.center))
                .map_or(0.0, |below| {
                    robots::track::fallen(remains.dead_for, below - robots::pose::HALF_HEIGHT)
                });
            robot_views.push(RobotView {
                slot,
                build: remains.build,
                state: RobotState {
                    center: remains.center - Vec3::Y * fallen,
                    forward: remains.forward,
                    velocity: Vec3::ZERO,
                    hook: None,
                    since_fired: f32::INFINITY,
                    fired: remains.held,
                    tube: 0,
                    recent: robots::pose::Recent::NONE,
                    held: remains.held,
                    energy: 0.0,
                    swing: None,
                    dead_for: Some(remains.dead_for),
                },
                glow: 0.0,
                parts: robots::PartStates::default(),
                highlight: None,
            });
        }
        // The reticle covers what the camera targets, a blocked marker where a shot fired now
        // from the held weapon's muzzle would stop short of it, and every gun's mark where its
        // own shot would land ([`camera::Reticle::aimed`]).
        let sweep = self.handoff.begin_frame(in_field, seconds);
        let reticle = match (alive, game.world()) {
            (Some(me), Some(world)) if !in_field && sweep.is_none() => {
                Some(camera::Reticle::aimed(&camera::Aiming {
                    world,
                    fighter: game.local_fighter().map(|(fighter, _)| fighter),
                    eye: (eye / METRES_PER_UNIT).to_array(),
                    held: me.held,
                    yaw: self.look.sim_yaw(),
                    pitch: self.look.kicked(self.shot_rise).sim_pitch(),
                    others: &seen,
                    camera,
                    forward,
                    first_person,
                }))
            }
            _ => None,
        };

        // Each robot's lost parts (falling or fallen where they came off) and its damaged ones,
        // from the host's part state.
        let part_states: Vec<(Detached, Vec<PartId>)> = robot_views
            .iter()
            .map(|view| {
                let damaged = snapshot
                    .and_then(|snapshot| snapshot.slot(view.slot))
                    .filter(|fighter| fighter.alive && view.state.dead_for.is_none())
                    .map(|fighter| damaged_parts(&fighter.build, &fighter.parts))
                    .unwrap_or_default();
                (self.tracker.detached(view.slot), damaged)
            })
            .collect();
        // Each living robot's bodies where the simulation has them (the local one predicted, the
        // others between their snapshots), drawn around its fighter's drawn centre.
        let mut frames: Vec<Option<robots::Frames>> = robot_views
            .iter()
            .map(|view| {
                if view.state.dead_for.is_some() {
                    return None;
                }
                let exact = if Some(view.slot) == local {
                    game.local_frames()
                } else {
                    game.other_frames(view.slot, blend)
                };
                exact.map(|frames| frames.at(view.state.center))
            })
            .collect();
        let orbit: Option<crate::builder::view::FieldView> = if in_field
            && let Some(builder) = &mut self.builder
            && let Some(gpu) = &self.gpu
            && let Some(index) = robot_views.iter().position(|v| Some(v.slot) == local)
            && let Some(live) = frames[index].as_mut()
        {
            builder.sweep(sweep);
            let view = builder.orbit(live, game.world(), gpu.size(), seconds);
            robot_views[index].build = view.build;
            robot_views[index].highlight = view.highlight;
            Some(view)
        } else {
            None
        };
        for (view, live) in robot_views.iter_mut().zip(&mut frames) {
            let item = if Some(view.slot) == local {
                game.installing()
            } else {
                salvage_items
                    .iter()
                    .copied()
                    .find(|s| s.install.is_some_and(|i| i.slot == view.slot))
            };
            if let (Some(item), Some(live)) = (item, live) {
                live.animate_install(&mut view.build, &item);
            }
        }
        let ammo = |slot, kind: shooter_sim::robot::Ammo| {
            if Some(slot) == local {
                game.local_fighter().map(|(f, _)| f.ammo[kind.index()])
            } else {
                snapshot
                    .and_then(|s| s.slot(slot))
                    .map(|f| f.ammo[kind.index()])
            }
        };
        let robot_views: Vec<RobotView> = robot_views
            .iter()
            .zip(&part_states)
            .zip(&frames)
            .map(|((view, (detached, damaged)), frames)| RobotView {
                parts: robots::PartStates {
                    shells: ammo(view.slot, shooter_sim::robot::Ammo::Shells),
                    bullets: ammo(view.slot, shooter_sim::robot::Ammo::Bullets),
                    loads: if Some(view.slot) == local {
                        game.local_fighter().map(|(f, t)| f.arsenal.loads_at(t))
                    } else {
                        snapshot
                            .and_then(|s| s.slot(view.slot))
                            .map(|f| f.cooldowns.loads)
                    }
                    .unwrap_or_default(),
                    terrain: game
                        .world()
                        .filter(|_| !in_field && view.state.dead_for.is_none()),
                    frames: frames.as_ref(),
                    detached,
                    damaged,
                    corroded: self.corrosion.slot(view.slot),
                },
                ..*view
            })
            .collect();
        let pivot = center * METRES_PER_UNIT;
        let view = if let Some(orbit) = &orbit {
            camera::View {
                offset: orbit.eye - pivot,
                forward: orbit.forward,
                fov: orbit.fov,
            }
        } else if first_person {
            let end = camera::View {
                offset: camera - pivot,
                forward,
                fov: self.precision.fov_y(),
            };
            sweep.map_or(end, |s| s.toward(end, pivot, game.world()))
        } else {
            let aim = reticle
                .as_ref()
                .map_or(forward, |mark| (mark.at - camera).normalize_or(forward));
            let aim = self.follow.gaze(forward, aim, seconds);
            let end = self.follow.combat_view(camera - pivot, aim, self.precision);
            sweep.map_or(end, |s| s.toward(end, pivot, game.world()))
        };
        self.handoff.record(view);
        #[allow(clippy::cast_precision_loss)]
        let detail = self.gpu.as_ref().map(|gpu| {
            let (width, height) = gpu.size();
            let detail = robots::detail::View::new(
                pivot,
                view,
                height as f32 * gpu.graphics().render_scale(),
                local,
            );
            if gpu.world.world.is_mirrored() && gpu.graphics() == crate::prefs::Graphics::Potato {
                detail.with_culling(width as f32 / height as f32)
            } else {
                detail
            }
        });
        if let (Some(gpu), Some(arena), Some(view)) = (&mut self.gpu, &mut self.arena, detail) {
            arena.follow(&mut gpu.world, view);
        }
        let balance = game.balance().unwrap_or_default();
        let vitals = game
            .local_fighter()
            .map(|(me, tick)| Vitals::balanced(me, tick, &balance));
        if let Some(robots) = &mut self.robots {
            robots.unseen = local.filter(|_| first_person && sweep.is_none());
        }
        let drawn = match (&mut self.gpu, &mut self.robots) {
            (Some(gpu), Some(robots)) => robots.update_with_ghost(
                &mut gpu.world,
                &robot_views,
                seconds,
                local.zip(orbit.as_ref().and_then(|view| view.ghost)),
                local
                    .zip(vitals.as_ref())
                    .map(|(slot, v)| (slot, v, self.controls.keymap().paired())),
                detail,
            ),
            _ => Ok(Vec::new()),
        };
        if let (Some(gpu), Some(robots)) = (&mut self.gpu, &mut self.robots) {
            #[allow(clippy::cast_precision_loss)]
            let items: Vec<(u16, &str, Vec3, bool)> = salvage_items
                .iter()
                .filter(|item| item.loose() && !game.installing().is_some_and(|i| i.id == item.id))
                .filter_map(|item| {
                    let at = snapshot
                        .and_then(|snap| snap.retrieving(item.id))
                        .map_or_else(
                            || Vec3::new(item.at.x as f32, item.at.y as f32, item.at.z as f32),
                            |(slot, hook)| {
                                fighters
                                    .iter()
                                    .find(|f| f.slot == slot)
                                    .and_then(|f| f.hook)
                                    .map_or_else(
                                        || Vec3::from(hook.anchor_units()),
                                        |anchor| anchor / METRES_PER_UNIT,
                                    )
                            },
                        );
                    Some((
                        item.id,
                        shooter_sim::robot::BETA.part_type(item.kind)?.key,
                        at / 100.0,
                        claimable.is_some_and(|claim| claim.id == item.id),
                    ))
                })
                .collect();
            robots.salvage_in_view(&mut gpu.world, &items, detail);
        }
        let drawn = drawn.unwrap_or_else(|error| {
            // A build the kit cannot draw: every fighter falls back to its box, and says why.
            crate::log(&error);
            self.robots = None;
            self.kit_status = Some(format!("{error}: box placeholders stand in"));
            Vec::new()
        });
        if let (Some(gpu), Some(effects)) = (&mut self.gpu, &mut self.effects) {
            let muzzle = |slot: u8, weapon: Weapon| {
                drawn
                    .iter()
                    .find(|robot| robot.slot == slot)?
                    .muzzles
                    .iter()
                    .find(|muzzle| muzzle.weapon == weapon)
                    .copied()
            };
            effects.mark(
                &mut gpu.world,
                seconds,
                snapshot.map_or(&[], |s| s.scenery.as_slice()),
                self.pending.iter().flat_map(|tick| &tick.events),
            );
            let fizz = drawn.iter().flat_map(|robot| &robot.clinging.fizz);
            effects.fizz(&mut gpu.world, fizz);
            let ticks = self.pending.len();
            // The robots as the newest snapshot has them: what acid meets.
            let robots: Vec<_> = snapshot
                .filter(|_| ticks > 0)
                .into_iter()
                .flat_map(|snapshot| &snapshot.fighters)
                .map(|fighter| {
                    fighter.alive.then(|| {
                        shooter_sim::damage::Hitboxes::place(
                            &fighter.build,
                            &fighter.parts,
                            fighter.position,
                            fighter.yaw,
                        )
                    })
                })
                .collect();
            self.corrosion.drawn();
            for tick in self.pending.drain(..) {
                effects.play(&mut gpu.world, &tick.events, muzzle);
                if let Some(arena) = game.world() {
                    effects.flow(arena, game.map(), &robots);
                }
                effects.rockets(&mut gpu.world, &tick.rockets);
                effects.pellets(&mut gpu.world, &tick.pellets);
            }
            if ticks > 0
                && let Some(arena) = game.world()
            {
                let pools = snapshot.map_or(&[][..], |s| s.pools.as_slice());
                effects.draw_liquids(&mut gpu.world, arena, pools, &drawn);
            }
        }
        for robot in &drawn {
            if let Some(view) = fighters.iter_mut().find(|view| view.slot == robot.slot) {
                view.robot = true;
                view.rope = robot.grapple.zip(robot.magnet).map(|(from, (to, reach))| {
                    let hook = if Some(robot.slot) == local {
                        game.local_fighter().and_then(|(me, _)| me.hook)
                    } else {
                        (snapshot.and_then(|s| s.slot(robot.slot))).and_then(|f| f.hook)
                    };
                    let bite = if reach >= 1.0 { 1.0 } else { 0.0 };
                    // The simulation's rope is only as long as it was drawn in to.
                    #[allow(clippy::cast_precision_loss)]
                    let length = hook.map(|hook| {
                        hook.length as f32 / shooter_sim::fixed::SUBUNITS_PER_UNIT as f32
                            * METRES_PER_UNIT
                    });
                    let span = from.distance(to).max(0.1);
                    let slack = match length.filter(|_| bite > 0.0) {
                        Some(length) => (length / span - 1.0).clamp(0.0, 0.12),
                        None => 0.02,
                    };
                    Rope {
                        from,
                        to,
                        toward: to - from,
                        slack,
                        bite,
                    }
                });
                // The swing leaves the blade the simulation swings, where it is mounted.
                view.blade = snapshot
                    .and_then(|snapshot| snapshot.slot(robot.slot))
                    .and_then(|fighter| {
                        let blade = shooter_sim::melee::blade(&fighter.build, &fighter.parts)?;
                        let edge = shooter_sim::melee::edge(&fighter.build, blade.part);
                        let (_, hilt) = robot.blades.iter().find(|(id, _)| *id == blade.part)?;
                        Some((*hilt, scene::blade_length(edge)))
                    });
            }
        }
        let mut text = self
            .hud
            .text(snapshot, local, game.status(), self.board, seconds);
        text.robot = self
            .kit_status
            .clone()
            .or_else(|| self.arena_status())
            .unwrap_or_else(|| {
                drawn
                    .iter()
                    .find(|robot| Some(robot.slot) == local)
                    .map(robot_line)
                    .unwrap_or_default()
            });
        #[cfg(target_arch = "wasm32")]
        crate::hud::show(&text, &mut self.shown);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(window) = &self.window {
            crate::hud::show(&text, &mut self.shown, window);
        }

        let rockets = self
            .effects
            .as_ref()
            .map(|effects| effects.flying(blend))
            .unwrap_or_default();
        let mut point_lights = self
            .effects
            .as_mut()
            .map(|effects| effects.lights(seconds, &rockets, &warnings))
            .unwrap_or_default();
        // A station serving a robot lights up in its colour (shooter#129).
        #[allow(clippy::cast_precision_loss)]
        point_lights.extend(
            self.stations
                .iter()
                .enumerate()
                .filter(|(index, _)| serving.contains(index))
                .map(|(_, station)| render_engine::scene::PointLight {
                    position: Vec3::new(
                        station.center.x as f32,
                        station.center.y as f32,
                        station.center.z as f32,
                    ) / 100.0
                        + Vec3::Y * 1.6,
                    color: scene::station_tint(station.resource),
                    intensity: 600_000.0,
                    range: 6.0,
                    radius: 0.05,
                    shadows: None,
                }),
        );
        let lighting = self
            .drawn
            .map_or(scene::Lighting::GREYBOX, scene::Lighting::of);
        let mut scene = scene::frame(pivot + view.offset, view.forward, point_lights, &lighting);
        scene.camera.fov_y = view.fov;
        let view_offset = view.offset;
        // The drawn HUD: the held weapon (as predicted), the carried ones, chassis and energy.
        // And field repair: the quick menu, the repair under way or what there is to repair.
        let repair = game
            .local_fighter()
            .map(|(me, _)| self.repair_menu.view(me));
        // While the pointer is free the way back to the menu, and for a while after the start
        // (and while the pointer is free) what the match is.
        let leave = self.leave_button().map(|rect| (rect, self.on_leave()));
        let label = self
            .match_label
            .as_deref()
            .filter(|_| leave.is_some() || self.match_seconds < MATCH_LABEL_SECONDS)
            // Alone in a hosted match without bots.
            .or_else(|| {
                (!game.in_process() && game.slots() == Some(1))
                    .then_some("Waiting for other players")
            });
        // The balance panel, and the button that opens it for who hosts the match.
        let balance_button = self.balance_button().map(|rect| (rect, self.on_balance()));
        let balance_shown = self.shown_balance().filter(|_| self.balance.open);
        let balance_mine = self.hosts();
        // The handling panel over a match in this process (shooter#223).
        let tuning = game
            .handling()
            .filter(|_| self.panel.open && game.in_process());
        // The control point's scores and zone (shooter#59), from the shared snapshot.
        let control = game.snapshot().and_then(|snapshot| snapshot.control);
        let mine = game
            .local_slot()
            .filter(|_| control.is_some())
            .map(shooter_sim::control::team_of);
        let pointer = self.pointer_pixels();
        let Some(gpu) = &mut self.gpu else {
            return true;
        };
        let (width, height) = gpu.size();
        let mut ui = crate::overlay::sight(width, height, self.precision.zoom(), optic);
        self.overlay.aim = reticle
            .as_ref()
            .and_then(|mark| view.project(pivot, mark.at, width, height));
        self.overlay.paired = self.controls.keymap().paired();
        #[cfg(target_arch = "wasm32")]
        let inset = self.touch.inset();
        #[cfg(not(target_arch = "wasm32"))]
        let inset: Option<f32> = None;
        #[allow(clippy::cast_precision_loss)]
        let inset = inset.map(|share| share * width as f32 * 720.0 / height.max(1) as f32);
        self.overlay.touch = inset;
        ui.extend(self.overlay.draw(vitals.as_ref(), width, height, seconds));
        if let Some(control) = &control {
            ui.extend(crate::overlay::control_point(control, mine, width, height));
        }
        #[cfg(target_arch = "wasm32")]
        if inset.is_some() {
            use crate::touch::bit;
            let carries = |weapon| {
                vitals.as_ref().is_some_and(|v: &crate::overlay::Vitals| {
                    v.carried
                        .iter()
                        .any(|m| m.armed && m.instance.weapon == weapon)
                })
            };
            let carried =
                local.is_some_and(|slot| shooter_sim::salvage::carried(&salvage_items, slot) > 0);
            let guns = vitals.as_ref().map_or(0, |v| v.cards().len());
            let offers = [
                (bit::MELEE, carries(Weapon::EnergyBlade)),
                (bit::GRAPPLE, carries(Weapon::Grapple)),
                (bit::ALL_GUNS, guns > 1),
                (bit::COLLECT, claimable.is_some()),
                (bit::SALVAGE, carried),
                (
                    bit::REPAIR,
                    repair.as_ref().is_some_and(|r| r.repairable > 0),
                ),
                (bit::DESTRUCT, stranded || destruct.is_some()),
                (bit::EDIT, respawn_in.is_some()),
            ]
            .into_iter()
            .filter_map(|(bit, now)| now.then_some(bit))
            .sum();
            let readout = crate::touch::readout(vitals.as_ref(), offers);
            if readout != self.touch_readout {
                crate::web::publish_touch(&readout);
                self.touch_readout = readout;
            }
        }
        if let Some(repair) = &repair {
            ui.extend(repair_panel(repair, height));
        }
        // On a touch device the page has the time and the button.
        if let Some(ticks) = respawn_in.filter(|_| inset.is_none()) {
            ui.extend(death_prompt(
                f32::from(u16::try_from(ticks).unwrap_or(u16::MAX)) / f32::from(TICK_HZ),
                width,
                height,
            ));
        }
        // The page's touch button when the touch controls play, else the bound key.
        #[cfg(target_arch = "wasm32")]
        let touching = inset.is_some();
        #[cfg(not(target_arch = "wasm32"))]
        let touching = false;
        let destruct_label = self.controls.key_label(crate::controls::SELF_DESTRUCT);
        let salvage_label = self.controls.key_label(crate::controls::SALVAGE);
        let destruct_key = if touching {
            "Destruct"
        } else {
            &destruct_label
        };
        if let Some((ticks, damage)) = destruct {
            ui.extend(crate::overlay::destruct_warning(
                ticks,
                damage,
                destruct_key,
                width,
                height,
            ));
        } else if stranded {
            ui.extend(crate::overlay::stranded_hint(destruct_key, width, height));
        } else if !touching && me.is_some_and(|me| me.alive) {
            ui.extend(crate::overlay::destruct_hint(destruct_key, height));
        }
        if let Some(rounds) = ammo_here {
            ui.extend(crate::overlay::ammo_hint(rounds, width, height));
        }
        let count = local.map_or(0, |slot| {
            shooter_sim::salvage::carried(&salvage_items, slot)
        });
        if let Some(item) = claimable {
            let pickup = self.controls.key_label(crate::controls::COLLECT);
            let prompt = crate::overlay::pickup_action(
                count,
                (!touching).then_some((&pickup, &salvage_label)),
            );
            #[allow(clippy::cast_precision_loss)]
            let at =
                Vec3::new(item.at.x as f32, item.at.y as f32, item.at.z as f32) * METRES_PER_UNIT;
            ui.extend(crate::overlay::salvage_prompt(
                &item,
                &prompt,
                view.project(pivot, at, width, height),
                width,
                height,
            ));
        }
        if let (Some(me), Some(snapshot), Some(vitals)) =
            (me.filter(|me| me.alive), snapshot, vitals.as_ref())
        {
            ui.extend(self.combat.draw(
                crate::overlay::combat::Frame {
                    me,
                    snapshot,
                    vitals,
                    view,
                    pivot,
                    world: game.world(),
                    aim: self.overlay.aim,
                    intent: self.sent,
                    rebuild: (!touching).then_some(&salvage_label),
                    diagram: inset.map_or([0.; 2], |inset| [inset + 259., -471.]).into(),
                    size: (width, height),
                },
                seconds,
            ));
        }
        if let Some((resource, state)) = resupply_here {
            ui.extend(crate::overlay::resupply_prompt(
                resource,
                state,
                scene::station_tint(resource),
                width,
                height,
            ));
        }
        let lowered = (self.slowdown.shown > 0.0).then(|| {
            let name = self.menu.prefs.graphics.name();
            format!("Slow frame rate: graphics now {name}")
        });
        ui.extend(crate::menu::match_items(
            width,
            height,
            leave,
            // The page's score line has its place while a touch device plays.
            label.filter(|_| inset.is_none() || leave.is_some()),
            lowered.as_deref().or(self.fps.label.as_deref()),
        ));
        if let Some(handling) = tuning {
            ui.extend(self.panel.items(width, height, handling, pointer));
        }
        if let Some((rect, lit)) = balance_button {
            ui.extend(crate::balance::open_button_items(rect, height, lit));
        }
        if let Some(balance) = &balance_shown {
            ui.extend(
                self.balance
                    .items(width, height, balance, balance_mine, pointer),
            );
        }
        if let Some(view) = orbit {
            ui = view.overlay;
            if let Some((ticks, damage)) = destruct {
                ui.extend(crate::overlay::destruct_warning(
                    ticks,
                    damage,
                    destruct_key,
                    width,
                    height,
                ));
            }
        }
        if let Some(actors) = &mut self.actors {
            actors.tick(seconds);
            actors.update(
                &mut gpu.world,
                &fighters,
                &rockets,
                &modules,
                &packs,
                reticle,
            );
            if let (Some(snapshot), Some(map)) = (game.snapshot(), self.drawn) {
                actors.pads(&mut gpu.world, map.arena_template(), &snapshot.pickups);
            }
            actors.zone(&mut gpu.world, control.as_ref(), pivot + view_offset);
        }
        if let Some(effects) = &mut self.effects {
            effects.run(&mut gpu.world, seconds);
        }
        gpu.set_lighting(lighting);
        #[cfg(target_arch = "wasm32")]
        let render_start = self.profile.as_ref().map(|_| crate::web::now());
        if let Err(error) = gpu.render_traced(&mut scene, &ui, ticks, self.trace.as_mut()) {
            crate::log(&error);
            #[cfg(target_arch = "wasm32")]
            if self.profile.is_some() {
                crate::fail(&error);
                return false;
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let (Some(profile), Some(start)) = (&mut self.profile, render_start) {
            profile.render_ms.push(crate::web::now() - start);
        }
        true
    }
}

/// Live frame cadence, independent of the fixed simulation step and its catch-up cap.
/// Scripted captures use their own clock and keep timing text out of the picture.
#[derive(Default)]
struct FrameRate {
    seconds: f64,
    intervals: u32,
    average: Option<f64>,
    label: Option<String>,
}

impl FrameRate {
    /// Counts a frame, and gives the average of a window it completes.
    fn record(&mut self, elapsed: f64) -> Option<f64> {
        self.seconds += elapsed;
        self.intervals += 1;
        if self.seconds >= 1.0 {
            let rate = f64::from(self.intervals) / self.seconds;
            self.average = Some(rate);
            self.label = Some(format!("Avg FPS {rate:.0}"));
            self.seconds = 0.0;
            self.intervals = 0;
            return Some(rate);
        }
        None
    }
}

/// How long a match has been slow ([`App::lower_slow_graphics`]).
#[derive(Default)]
struct Slowdown {
    /// Slow windows in a row.
    windows: u8,
    /// Seconds the notice stays up.
    shown: f32,
}

impl Slowdown {
    /// Slower than this is slow. Below 30, where battery savers cap a browser that keeps up.
    const FPS: f64 = 27.0;
    /// Enough windows of a second to outlast a match's first frames or a switch of preset.
    const WINDOWS: u8 = 4;
    const NOTICE_SECONDS: f32 = 6.0;

    /// Whether a window at `rate` makes it slow for long enough, which starts the count again.
    fn stays_slow(&mut self, rate: f64) -> bool {
        self.windows = if rate < Self::FPS {
            self.windows + 1
        } else {
            0
        };
        let slow = self.windows >= Self::WINDOWS;
        if slow {
            self.windows = 0;
        }
        slow
    }
}

/// One tick's effects, started after the frame's robots are posed.
struct Pending {
    events: Vec<Event>,
    rockets: Vec<shooter_sim::wire::RocketState>,
    pellets: Vec<shooter_sim::wire::PelletState>,
}

/// A robot's lost parts and where each one's robot frame is ([`robots::PartStates::detached`]).
type Detached = Vec<(PartId, Mat4)>;

/// `fighter`'s energy as a share of its pool's capacity (its weapons' charge glow).
fn energy_share(fighter: &FighterState) -> f32 {
    let pool = shooter_sim::energy::Pool::attached(&fighter.build, &fighter.parts);
    #[allow(clippy::cast_precision_loss)]
    let share = fighter.energy as f32 / pool.capacity.max(1) as f32;
    share.clamp(0.0, 1.0)
}

/// Chassis covers come off at half health. Other parts show their damaged
/// appearance from the first hit. Repair reverses both changes.
fn damaged_parts(build: &shooter_sim::Assembly, parts: &PartDamage) -> Vec<PartId> {
    use shooter_sim::robot::{BETA, Kind};
    build
        .parts()
        .iter()
        .enumerate()
        .filter_map(|(index, part)| {
            let spec = BETA.part_type(part.kind)?;
            let health = parts.health()[index];
            let damaged = match spec.kind {
                Kind::Chassis(_) => health <= spec.health / 2,
                _ => health < spec.health,
            };
            (parts.attached(index) && damaged).then_some(part.id)
        })
        .collect()
}

fn mouse_index(button: MouseButton) -> u16 {
    match button {
        MouseButton::Left => PRIMARY_BUTTON,
        MouseButton::Middle => 1,
        MouseButton::Right => 2,
        MouseButton::Back => 3,
        MouseButton::Forward => 4,
        MouseButton::Other(other) => other,
    }
}

/// The HUD's robot line for the local fighter: its animation state, "robot: run (walk-biped) +
/// fire".
fn robot_line(robot: &robots::Drawn) -> String {
    format!("robot: {}", robot.label)
}

impl ApplicationHandler<GpuReady> for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let title = if self.game.is_some() {
            "shooter — click to play"
        } else {
            "shooter"
        };
        #[allow(unused_mut)]
        let mut attributes = Window::default_attributes().with_title(title);
        #[cfg(target_arch = "wasm32")]
        {
            use winit::platform::web::WindowAttributesExtWebSys;
            attributes = attributes.with_append(true);
        }
        let window = match event_loop.create_window(attributes) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                crate::log(&format!("no window: {error}"));
                event_loop.exit();
                return;
            }
        };
        self.window = Some(window.clone());
        let Some(proxy) = self.proxy.clone() else {
            return;
        };
        let graphics = self.menu.prefs.graphics;
        let create = async move {
            let gpu = Gpu::new(window, graphics).await;
            #[cfg(target_arch = "wasm32")]
            if gpu.is_ok() {
                robots::transcode::before_first_upload().await;
            }
            let _ = proxy.send_event(gpu);
        };
        #[cfg(not(target_arch = "wasm32"))]
        pollster::block_on(create);
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(create);
    }

    fn user_event(&mut self, event_loop: &ActiveEventLoop, gpu: GpuReady) {
        match gpu {
            Ok(gpu) => self.attach(gpu),
            Err(error) => {
                crate::fail(&error);
                event_loop.exit();
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        // What was typed since the last frame counts before the click or key that follows it.
        #[cfg(target_arch = "wasm32")]
        if matches!(
            event,
            WindowEvent::MouseInput { .. }
                | WindowEvent::Touch(_)
                | WindowEvent::KeyboardInput { .. }
        ) {
            self.poll_typing();
        }
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu {
                    gpu.resize(size.width, size.height);
                }
                if let Some(builder) = &mut self.builder {
                    builder.resize(size.width, size.height);
                }
            }
            WindowEvent::Focused(false) => {
                self.capture(false);
                self.controls.release_all();
                self.board = false;
            }
            // The builder has the pointer and the keys while it is open, the menu while it is.
            WindowEvent::CursorMoved { position, .. } => {
                #[allow(clippy::cast_possible_truncation)]
                let (x, y) = (position.x as f32, position.y as f32);
                self.cursor = render_engine::glam::Vec2::new(x, y);
                self.menu.cursor_moved(x, y);
                if let Some(builder) = &mut self.builder {
                    builder.cursor_moved(x, y);
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.in_menu() => {
                if button == MouseButton::Left {
                    let choice = self.menu.mouse(state == ElementState::Pressed);
                    self.menu_choice(choice);
                } else if state == ElementState::Pressed {
                    // Another button: the key the Controls page may wait for (shooter#74).
                    self.menu.mouse_button(match button {
                        MouseButton::Middle => 1,
                        MouseButton::Right => 2,
                        MouseButton::Back => 3,
                        MouseButton::Forward => 4,
                        MouseButton::Left | MouseButton::Other(_) => u16::MAX,
                    });
                }
            }
            // A finger is the left button: a tap acts.
            WindowEvent::Touch(touch) if self.in_menu() => {
                #[allow(clippy::cast_possible_truncation)]
                self.menu
                    .cursor_moved(touch.location.x as f32, touch.location.y as f32);
                let choice = match touch.phase {
                    TouchPhase::Started => self.menu.mouse(true),
                    TouchPhase::Ended => self.menu.mouse(false),
                    TouchPhase::Moved | TouchPhase::Cancelled => None,
                };
                self.menu_choice(choice);
            }
            WindowEvent::KeyboardInput { event, .. } if self.in_menu() => {
                if let (PhysicalKey::Code(code), ElementState::Pressed) =
                    (event.physical_key, event.state)
                {
                    let choice = self.menu.key(code, event.text.as_deref());
                    self.menu_choice(choice);
                }
            }
            // In a match with the pointer free: the Leave button goes back to the menu.
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.on_leave() => self.back_to_menu(None),
            WindowEvent::Touch(touch)
                if touch.phase == TouchPhase::Started && self.leave_button().is_some() =>
            {
                #[allow(clippy::cast_possible_truncation)]
                {
                    self.cursor = render_engine::glam::Vec2::new(
                        touch.location.x as f32,
                        touch.location.y as f32,
                    );
                }
                if self.on_leave() {
                    self.back_to_menu(None);
                } else {
                    self.balance_click();
                }
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                if let Some(builder) = &mut self.builder {
                    let state = modifiers.state();
                    builder.modifiers(state.shift_key(), state.control_key());
                }
            }
            WindowEvent::MouseInput { state, button, .. } if self.builder.is_some() => {
                let pressed = state == ElementState::Pressed;
                if pressed
                    && self.in_field()
                    && self.controls.keymap().stroke(crate::controls::SALVAGE)
                        == Some(crate::controls::Stroke::Mouse(mouse_index(button)))
                {
                    self.close_field();
                    return;
                }
                let action = match (button, &mut self.builder) {
                    (MouseButton::Left | MouseButton::Right, Some(builder)) => {
                        builder.mouse(button == MouseButton::Right, pressed)
                    }
                    _ => None,
                };
                self.builder_action(action);
            }
            WindowEvent::Touch(touch) if self.builder.is_some() => {
                let phase = match touch.phase {
                    TouchPhase::Started => Finger::Down,
                    TouchPhase::Moved => Finger::Moved,
                    TouchPhase::Ended => Finger::Up,
                    TouchPhase::Cancelled => Finger::Cancelled,
                };
                #[allow(clippy::cast_possible_truncation)]
                let (x, y) = (touch.location.x as f32, touch.location.y as f32);
                let action = self
                    .builder
                    .as_mut()
                    .and_then(|builder| builder.touch(touch.id, phase, x, y));
                self.builder_action(action);
            }
            WindowEvent::MouseWheel { delta, .. } if self.builder.is_some() => {
                let lines = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => lines,
                    #[allow(clippy::cast_possible_truncation)]
                    MouseScrollDelta::PixelDelta(pixels) => pixels.y as f32 / 100.0,
                };
                if let Some(builder) = &mut self.builder {
                    builder.wheel(lines);
                }
            }
            WindowEvent::KeyboardInput { event, .. } if self.builder.is_some() => {
                if self.in_field()
                    && let PhysicalKey::Code(
                        code @ (KeyCode::KeyW | KeyCode::KeyA | KeyCode::KeyS | KeyCode::KeyD),
                    ) = event.physical_key
                {
                    if event.state == ElementState::Pressed {
                        self.controls.key_down(code, event.repeat);
                    } else {
                        self.controls.key_up(code);
                    }
                    return;
                }
                if let (PhysicalKey::Code(code), ElementState::Pressed, false) =
                    (event.physical_key, event.state, event.repeat)
                    && self.field_destruct(code)
                {
                    return;
                }
                if let (PhysicalKey::Code(code), ElementState::Pressed, Some(builder)) =
                    (event.physical_key, event.state, &mut self.builder)
                {
                    if builder.stage == Stage::Field {
                        if event.repeat {
                            return;
                        }
                        if self.controls.keymap().stroke(crate::controls::SALVAGE)
                            == Some(crate::controls::Stroke::Key(code))
                        {
                            self.close_field();
                            return;
                        }
                    }
                    let action = builder.key(code);
                    self.builder_action(action);
                }
            }
            // The balance panel's buttons while it is open, and the one that opens it.
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.balance_target().is_some() || self.on_balance() => {
                self.balance_click();
            }
            // The handling panel's buttons while it is open (shooter#223).
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if self.panel_target().is_some() => {
                if let Some(target) = self.panel_target() {
                    self.panel_click(target);
                }
            }
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } if !self.captured => self.capture(true),
            WindowEvent::MouseInput { state, button, .. } => {
                let button = mouse_index(button);
                if state == ElementState::Pressed {
                    self.controls.mouse_down(button);
                    self.open_rebuild();
                } else {
                    self.controls.mouse_up(button);
                }
            }
            // The wheel cycles weapons while the game has the mouse (winit reports the browser's
            // wheel events here too, in lines or pixels as the page got them).
            WindowEvent::MouseWheel { delta, .. } if self.captured => {
                let delta = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => WheelDelta::Lines(lines),
                    MouseScrollDelta::PixelDelta(pixels) => WheelDelta::Pixels(pixels.y),
                };
                let now_ms = (Instant::now() - self.started).as_secs_f64() * 1_000.0;
                self.controls.wheel(delta, now_ms);
            }
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else {
                    return;
                };
                // Escape frees the mouse; keys keep moving the player while the window has focus.
                if code == KeyCode::Escape {
                    self.capture(false);
                    return;
                }
                if code == KeyCode::Tab {
                    self.board = event.state == ElementState::Pressed;
                    return;
                }
                // F7: the handling panel of a match in this process (shooter#223); it frees the
                // pointer to click it.
                if code == KeyCode::F7 {
                    if event.state == ElementState::Pressed && !event.repeat {
                        self.toggle_panel();
                    }
                    return;
                }
                // F8: the balance panel, for whoever hosts the match to change its numbers.
                if code == KeyCode::F8 {
                    if event.state == ElementState::Pressed && !event.repeat {
                        self.toggle_balance();
                    }
                    return;
                }
                if code == KeyCode::KeyZ && event.state == ElementState::Pressed && !event.repeat {
                    self.sync_wield(true);
                }
                // Dead: Edit Robot instead of the automatic respawn.
                if code == KeyCode::KeyB
                    && event.state == ElementState::Pressed
                    && self.local_dead()
                {
                    self.edit_robot();
                    return;
                }
                if event.state == ElementState::Pressed {
                    self.controls.key_down(code, event.repeat);
                    self.open_rebuild();
                } else {
                    self.controls.key_up(code);
                }
            }
            // Wait before taking any inputs or draining mirror deltas. The next
            // live frame includes the elapsed time in ordinary fixed-step catch-up.
            #[cfg(target_arch = "wasm32")]
            WindowEvent::RedrawRequested
                if self.gpu.as_ref().is_some_and(|gpu| gpu.render_busy(false)) =>
            {
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            #[cfg(target_arch = "wasm32")]
            WindowEvent::RedrawRequested if self.profile.is_some() => {
                if self.profiled_frame()
                    && let Some(window) = &self.window
                {
                    window.request_redraw();
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if let Some(window) = &self.window {
                    window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if let DeviceEvent::MouseMotion { delta: (dx, dy) } = event
            && self.captured
        {
            self.mouse_motion(dx, dy);
        }
    }
}

/// Report time spent issuing warm-up requests. WebGPU can finish them later.
fn warm_up(gpu: &mut Gpu) {
    let started = web_time::Instant::now();
    let requested = gpu.warm_up();
    if requested > 0 {
        crate::log(&format!(
            "render-engine warm-up: {requested} pipelines requested in {:.0} ms",
            started.elapsed().as_secs_f64() * 1_000.0
        ));
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn live_fps_uses_whole_unclamped_windows() {
        let mut rate = super::FrameRate::default();
        rate.record(0.25);
        assert_eq!(rate.average, None);
        rate.record(0.75);
        assert_eq!(rate.average, Some(2.0));
        rate.record(1.25);
        assert_eq!(rate.average, Some(0.8));
    }

    #[test]
    fn only_a_lasting_slowdown_lowers_the_graphics_one_step_at_a_time() {
        use crate::prefs::Graphics;
        let mut slowdown = super::Slowdown::default();
        let mut play = |rates: &[f64]| {
            rates
                .iter()
                .filter(|&&rate| slowdown.stays_slow(rate))
                .count()
        };
        assert_eq!(play(&[14.0, 14.0, 14.0, 60.0]), 0, "a hitch passes");
        assert_eq!(play(&[29.4; 20]), 0, "a 30 FPS cap is not slow");
        assert_eq!(play(&[0.2, 60.0, 60.0]), 0, "a tab in the background");
        assert_eq!(play(&[14.0; 4]), 1);
        assert_eq!(play(&[20.0; 3]), 0, "the lower preset gets its own time");
        assert_eq!(play(&[20.0]), 1);
        assert_eq!(Graphics::Standard.lower(), Some(Graphics::Balanced));
        assert_eq!(Graphics::Balanced.lower(), Some(Graphics::Potato));
        assert_eq!(Graphics::Potato.lower(), None);
    }

    use shooter_sim::robot::{ARMORY, HEAVY, STANDARD};

    #[test]
    fn chassis_cover_returns_after_repair_above_half_health() {
        let mut parts = super::PartDamage::fresh(&STANDARD);
        let chassis = STANDARD.parts()[0].id;
        let half = parts.health()[0] / 2;
        parts.hurt(&STANDARD, 0, i32::from(half) - 1);
        assert!(super::damaged_parts(&STANDARD, &parts).is_empty());
        parts.hurt(&STANDARD, 0, 1);
        assert_eq!(super::damaged_parts(&STANDARD, &parts), [chassis]);
        parts.heal(&STANDARD, 0, 1);
        assert!(super::damaged_parts(&STANDARD, &parts).is_empty());
        parts.hurt(&STANDARD, 1, 1);
        assert_eq!(
            super::damaged_parts(&STANDARD, &parts),
            [STANDARD.parts()[1].id]
        );
    }

    #[test]
    fn the_menu_plays_a_valid_build_or_the_starter() {
        assert_eq!(super::valid_or_starter(HEAVY), HEAVY);
        // Over the beta's budget: refused, the starter build plays.
        assert!(
            shooter_sim::robot::BETA
                .validate(&ARMORY.candidate())
                .is_err()
        );
        assert_eq!(super::valid_or_starter(ARMORY), shooter_sim::robot::STARTER);
    }
}
