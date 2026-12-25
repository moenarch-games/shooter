//! Scripted fast moves, each in a small arena of its own (or a greybox map): a sprint with crouch
//! held (no slide since shooter#133), a jump with a second press in the air short of a ledge (no
//! air jump), a thruster-module jump onto a higher one, a jump pad onto the platform, sprints up
//! and down a ramp, a sprint into a thin wall, a sprint up a step, a rocket jump, a grapple onto a ledge, a shooting range
//! and a close range for the shotgun, laser and flamethrower, and the greybox yard's walkway
//! (up its ramp, along and off it) and its jump pad onto it, and the assembly works' routes (its
//! ramp, mezzanine and bridge, its cover, and its pad, work platforms and crane mast onto the
//! crane tower), and the proving cell's (its ramp and gallery, its stage, its pad and a grapple
//! from the stage onto the gallery), and the drydock's (its gantry ramp and a gangway onto a
//! foredeck, the stern ramp, the outer lane's pad and a grapple on the bow mast). The movement
//! and weapon tests check each route.

use crate::arena::{Arena, Piece, Post};
use crate::bindings::Motors;
use crate::drydock::{FOREDECK_TOP, GANTRY_X, SHIP_X};
use crate::physics::RampRise;
use crate::physics::Vec3i;
use crate::pickups::{ArenaModule, ModulePad};
use crate::player::Intent;
use crate::proving_cell::STAGE_TOP;
use crate::robot::{Assembly, HEAVY, PartId, RAIL_RACK, ROCKET_POD, SKIRMISHER, TWIN_RAIL};
use crate::tour::{EAST, Leg, NORTH, SOUTH, WEST, hold, stand, walk};
use crate::weapons::{MAX_PITCH, Select, Weapon};

/// One scripted scenario.
#[derive(Clone, Copy, Debug)]
pub struct Scenario {
    pub name: &'static str,
    pub arena: fn() -> Arena,
    pub legs: &'static [Leg],
}

const fn sprint(name: &'static str, yaw: u16, ticks: u32) -> Leg {
    hold(
        name,
        Intent {
            forward: 1,
            yaw,
            sprint: true,
            ..Intent::IDLE
        },
        ticks,
    )
}

/// Sprinting forward with crouch held: before shooter#133 a slide once fast enough, now a sprint.
const fn crouched(name: &'static str, yaw: u16, ticks: u32) -> Leg {
    hold(
        name,
        Intent {
            forward: 1,
            yaw,
            sprint: true,
            crouch: true,
            ..Intent::IDLE
        },
        ticks,
    )
}

/// Walking forward with jump held: a jump on each landing.
const fn hop(name: &'static str, yaw: u16, ticks: u32) -> Leg {
    hold(
        name,
        Intent {
            forward: 1,
            yaw,
            jump: true,
            ..Intent::IDLE
        },
        ticks,
    )
}

const fn jump_toward(name: &'static str, yaw: u16) -> Leg {
    hold(
        name,
        Intent {
            forward: 1,
            yaw,
            jump: true,
            ..Intent::IDLE
        },
        1,
    )
}

/// An open floor with `pieces` and a spawn at `spawn`, facing south (+Z).
fn open(spawn: [i32; 3], pieces: Vec<Piece>) -> Arena {
    Arena {
        half_size: 2_000,
        pieces,
        pads: Vec::new(),
        posts: Vec::new(),
        spawn: Vec3i::new(spawn[0], spawn[1], spawn[2]),
        spawn_yaw: SOUTH,
        spawns: Vec::new(),
        module_pads: Vec::new(),
        waypoints: Vec::new(),
        placements: Vec::new(),
        repair_anchors: Vec::new(),
        machinery: crate::machinery::Machinery::default(),
        stations: Vec::new(),
    }
}

fn block(center: [i32; 3], half: [i32; 3]) -> Piece {
    Piece::Block {
        center: Vec3i::new(center[0], center[1], center[2]),
        half: Vec3i::new(half[0], half[1], half[2]),
    }
}

/// Sprint south, then hold crouch as well: it sprints on (no slide since shooter#133).
pub const SPRINT_AND_CROUCH: Scenario = Scenario {
    name: "sprint, then crouch",
    arena: || open([0, 0, -1_500], Vec::new()),
    legs: &[
        stand("settle", 10),
        sprint("sprint", SOUTH, 70),
        crouched("crouch", SOUTH, 116),
        stand("stop", 10),
    ],
};

/// A 1.6 m ledge 3.7 m south and 8 m deep: one jump (1 m) cannot reach its top, and a second
/// press in the air does nothing (no air jump since shooter#133; before it a double jump climbed
/// it): the robot ends at its foot.
pub const NO_AIR_JUMP: Scenario = Scenario {
    name: "no air jump onto a ledge",
    arena: || open([0, 0, -600], vec![block([0, 80, 200], [200, 80, 400])]),
    legs: &[
        stand("settle", 10),
        walk("run up", SOUTH, 10),
        jump_toward("jump", SOUTH),
        walk("rise", SOUTH, 18),
        jump_toward("air jump", SOUTH),
        walk("climb", SOUTH, 40),
        stand("at its foot", 30),
    ],
};

/// The [`NO_AIR_JUMP`] run at a 2 m ledge, with thrusters ([`crate::pickups`]) lying where the
/// player spawns: it takes them, and one thruster jump (2.25 m) climbs the ledge that a plain
/// jump could not.
pub const THRUSTER_JUMP: Scenario = Scenario {
    name: "thruster jump onto a ledge",
    arena: || Arena {
        module_pads: vec![ModulePad {
            center: Vec3i::new(0, 0, -600),
            module: ArenaModule::Thrusters,
        }],
        ..open([0, 0, -600], vec![block([0, 100, 0], [200, 100, 200])])
    },
    legs: &[
        stand("take the thrusters", 10),
        walk("run up", SOUTH, 8),
        jump_toward("jump", SOUTH),
        walk("climb", SOUTH, 42),
        stand("on the ledge", 60),
    ],
};

/// The greybox from beside its east pad: onto the pad, thrown west onto the platform.
pub const JUMP_PAD: Scenario = Scenario {
    name: "jump pad onto the platform",
    arena: || Arena {
        spawn: Vec3i::new(1_000, 0, 400),
        spawn_yaw: NORTH,
        ..Arena::greybox()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", NORTH, 48),
        stand("thrown", 90),
        stand("on the platform", 40),
    ],
};

/// A 14° ramp rising north to a 2 m deck: sprint up it, turn and sprint back down.
pub const RAMP_SPRINT: Scenario = Scenario {
    name: "sprint up and down a ramp",
    arena: || {
        let mut arena = open(
            [0, 0, 1_000],
            vec![
                Piece::Ramp {
                    center: Vec3i::new(0, 100, 0),
                    half: Vec3i::new(200, 100, 400),
                    rises: RampRise::NegZ,
                },
                block([0, 100, -1_000], [200, 100, 600]),
            ],
        );
        arena.spawn_yaw = NORTH;
        arena
    },
    legs: &[
        stand("settle", 10),
        sprint("sprint at the ramp", NORTH, 35),
        sprint("sprint up", NORTH, 115),
        stand("on the deck", 50),
        sprint("sprint back", SOUTH, 35),
        sprint("sprint down", SOUTH, 100),
        stand("at the foot", 40),
    ],
};

/// A 4 cm wall: a sprint (the fastest move on foot since shooter#133 dropped the slide) must
/// not pass through it.
pub const THIN_WALL: Scenario = Scenario {
    name: "sprint into a thin wall",
    arena: || open([0, 0, -800], vec![block([0, 100, 0], [200, 100, 2])]),
    legs: &[
        stand("settle", 10),
        sprint("sprint", SOUTH, 35),
        sprint("sprint into the wall", SOUTH, 84),
        stand("against the wall", 10),
    ],
};

/// A 20 cm step 3.7 m south, 4 m deep: a sprint climbs it without a jump
/// ([`crate::player::STEP_UP`]) and runs on across its top.
pub const STEP: Scenario = Scenario {
    name: "sprint up a step",
    arena: || open([0, 0, -600], vec![block([0, 10, 0], [200, 10, 200])]),
    legs: &[
        stand("settle", 10),
        sprint("sprint up the step", SOUTH, 53),
        stand("on the step", 20),
    ],
};

/// Straight down.
const DOWN: i16 = -MAX_PITCH;

/// The rocket jump's launcher hinge ([`crate::robot::ROCKET_JUMPER`]) tracking the aim: its
/// tracking binding held (shooter#132).
const TRACK_LAUNCHER: Motors = Motors::track(PartId(7));

/// A 2.5 m ledge 3.3 m south, 12 m wide: out of reach of a double jump (about 2 m), in reach of
/// a rocket jump. A fixed launcher keeps its mount's direction (shooter#132), so the scenario is
/// the [`crate::robot::ROCKET_JUMPER`]'s: look down with its hinge tracking the aim until the
/// launcher points at the floor, jump and fire (past the hinge's quarter turn the rocket flies
/// along the launcher, straight down beside the feet), then steer onto the ledge.
pub const ROCKET_JUMP: Scenario = Scenario {
    name: "rocket jump onto a ledge",
    arena: || open([0, 0, -330], vec![block([0, 125, 600], [600, 125, 600])]),
    legs: &[
        hold(
            "take the launcher",
            Intent {
                yaw: SOUTH,
                pitch: DOWN,
                select: Some(Select::Weapon(Weapon::RocketLauncher)),
                motors: TRACK_LAUNCHER,
                ..Intent::IDLE
            },
            40,
        ),
        hold(
            "jump and fire down",
            Intent {
                yaw: SOUTH,
                pitch: DOWN,
                jump: true,
                fire: true,
                motors: TRACK_LAUNCHER,
                ..Intent::IDLE
            },
            1,
        ),
        hold(
            "blast",
            Intent {
                yaw: SOUTH,
                pitch: DOWN,
                motors: TRACK_LAUNCHER,
                ..Intent::IDLE
            },
            8,
        ),
        // The hinge tracks a level aim again, so the 80 cm bazooka (shooter#243) swings up and
        // does not prop the robot on the ledge.
        hold(
            "steer onto the ledge",
            Intent {
                forward: 1,
                yaw: SOUTH,
                motors: TRACK_LAUNCHER,
                ..Intent::IDLE
            },
            50,
        ),
        hold(
            "on the ledge",
            Intent {
                yaw: SOUTH,
                motors: TRACK_LAUNCHER,
                ..Intent::IDLE
            },
            120,
        ),
    ],
};

/// Pitch steps from the grapple scenario's eye (0, 165, -600) that put the camera's target, and
/// so the line from the grapple module's muzzle (a hand left of, below and ahead of the eye),
/// on the pillar's face at (0, 500, 650): about 16.1°.
const PILLAR_PITCH: i16 = 2_931;

/// A 3 m ledge 9 m south (beyond a double jump and a rocket jump) with an 8 m pillar on it.
/// Aim the grapple module (its own key; the standard build mounts it), hook the pillar's face
/// 5 m up over the ledge's edge, get reeled up and over the edge, let go and step onto the ledge.
pub const GRAPPLE: Scenario = Scenario {
    name: "grapple onto a ledge",
    arena: || {
        open(
            [0, 0, -600],
            vec![
                block([0, 150, 600], [300, 150, 300]),
                block([0, 400, 700], [50, 400, 50]),
            ],
        )
    },
    legs: &[
        hold(
            "aim the grapple",
            Intent {
                yaw: SOUTH,
                pitch: PILLAR_PITCH,
                ..Intent::IDLE
            },
            15,
        ),
        hold(
            "hook and reel in",
            Intent {
                yaw: SOUTH,
                pitch: PILLAR_PITCH,
                grapple: true,
                ..Intent::IDLE
            },
            125,
        ),
        walk("let go onto the ledge", SOUTH, 40),
        stand("on the ledge", 40),
    ],
};

/// The yaw from the shooting range's spawn (0, 0, -600) toward a point on the floor.
const fn yaw_to(x: i32, z: i32) -> u16 {
    match crate::trig::yaw_from_vector(x, z + 600) {
        Some(yaw) => yaw,
        None => 0,
    }
}

const fn shoot(name: &'static str, yaw: u16, weapon: Weapon, ticks: u32) -> Leg {
    hold(
        name,
        Intent {
            yaw,
            fire: true,
            select: Some(Select::Weapon(weapon)),
            ..Intent::IDLE
        },
        ticks,
    )
}

const fn aim_with(name: &'static str, yaw: u16, weapon: Weapon, ticks: u32) -> Leg {
    hold(
        name,
        Intent {
            yaw,
            select: Some(Select::Weapon(weapon)),
            ..Intent::IDLE
        },
        ticks,
    )
}

/// A shooting range: three dummies 6 m south, the west one behind a wall. The rifle and the rail
/// gun take down the middle one, a rocket hits the east one, rifle bolts at the west one stop at
/// the wall.
pub const SHOOTING_RANGE: Scenario = Scenario {
    name: "shooting range",
    arena: || {
        let mut arena = open([0, 0, -600], vec![block([-200, 150, -300], [50, 150, 50])]);
        arena.posts = vec![
            Post {
                feet: Vec3i::new(0, 0, 0),
                patrol_units: 0,
            },
            Post {
                feet: Vec3i::new(400, 0, 0),
                patrol_units: 0,
            },
            Post {
                feet: Vec3i::new(-400, 0, 0),
                patrol_units: 0,
            },
        ];
        arena
    },
    legs: &[
        hold(
            "settle",
            Intent {
                yaw: SOUTH,
                ..Intent::IDLE
            },
            30,
        ),
        shoot("rifle the middle", SOUTH, Weapon::EnergyRifle, 60),
        aim_with("take the rail gun", SOUTH, Weapon::RailGun, 12),
        shoot("rail the middle", SOUTH, Weapon::RailGun, 1),
        aim_with(
            "take the launcher",
            yaw_to(400, 0),
            Weapon::RocketLauncher,
            72,
        ),
        shoot("rocket the east", yaw_to(400, 0), Weapon::RocketLauncher, 1),
        aim_with("rocket flies", yaw_to(400, 0), Weapon::RocketLauncher, 40),
        aim_with("take the rifle", yaw_to(-400, 0), Weapon::EnergyRifle, 12),
        shoot("rifle the wall", yaw_to(-400, 0), Weapon::EnergyRifle, 30),
    ],
};

/// A close range: a dummy 4 m south, one off to the east and one to the west behind a pillar.
/// The flamethrower ignites, then burns the south one and stops at the pillar; let go and
/// pressed again, it ignites anew. A shotgun blast (its pellets reach the south one within their
/// first tick, at full damage) and the laser hit the south and east ones.
pub const CLOSE_RANGE: Scenario = Scenario {
    name: "close range",
    arena: || {
        let mut arena = open([0, 0, -600], vec![block([-150, 150, -400], [40, 150, 40])]);
        arena.posts = [[0, 0, -200], [300, 0, -200], [-300, 0, -200]]
            .map(|[x, y, z]| Post {
                feet: Vec3i::new(x, y, z),
                patrol_units: 0,
            })
            .to_vec();
        arena
    },
    legs: &[
        hold(
            "settle",
            Intent {
                yaw: SOUTH,
                ..Intent::IDLE
            },
            30,
        ),
        aim_with("take the flamethrower", SOUTH, Weapon::Flamethrower, 12),
        shoot("flame the south", SOUTH, Weapon::Flamethrower, 45),
        // Its flamethrower is fixed on its front: the robot turns to the pillar before it
        // burns there (shooter#132).
        aim_with(
            "turn to the pillar",
            yaw_to(-300, -200),
            Weapon::Flamethrower,
            15,
        ),
        shoot(
            "flame the pillar",
            yaw_to(-300, -200),
            Weapon::Flamethrower,
            30,
        ),
        aim_with("let go", SOUTH, Weapon::Flamethrower, 1),
        shoot("ignite again", SOUTH, Weapon::Flamethrower, 15),
        aim_with("take the shotgun", SOUTH, Weapon::Shotgun, 12),
        shoot("blast the south", SOUTH, Weapon::Shotgun, 1),
        aim_with("take the laser", yaw_to(300, -200), Weapon::Laser, 54),
        shoot("laser the east", yaw_to(300, -200), Weapon::Laser, 30),
    ],
};

/// The greybox yard's walkway from its west wing: up the west ramp, east along the deck past the
/// rail capacitor, then south off its edge to the ground 3 m below.
pub const YARD_WALKWAY: Scenario = Scenario {
    name: "the yard's walkway",
    arena: || Arena {
        spawn: Vec3i::new(-3_200, 0, 0),
        spawn_yaw: EAST,
        ..Arena::greybox_yard()
    },
    legs: &[
        stand("settle", 10),
        walk("up the west ramp", EAST, 224),
        walk("along the walkway", EAST, 256),
        stand("on the walkway", 10),
        walk("off the edge", SOUTH, 64),
        stand("below", 60),
    ],
};

/// The greybox yard from south of its south-east pad: onto the pad, thrown north onto the
/// walkway.
pub const YARD_JUMP_PAD: Scenario = Scenario {
    name: "the yard's pad onto the walkway",
    arena: || Arena {
        spawn: Vec3i::new(1_200, 0, 900),
        spawn_yaw: NORTH,
        ..Arena::greybox_yard()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", NORTH, 54),
        stand("thrown", 90),
        stand("on the walkway", 20),
    ],
};

/// The assembly works from the foot of its west mezzanine ramp: north up the 12 m ramp onto the
/// mezzanine, east along its deck to the gantry bridge, south along the bridge past its low
/// cover to the rail capacitor in the middle, then east off the bridge's edge to the floor 3 m
/// below.
pub const WORKS_RAMP_AND_BRIDGE: Scenario = Scenario {
    name: "the works' ramp, mezzanine and bridge",
    arena: || Arena {
        spawn: Vec3i::new(-1_700, 0, 100),
        spawn_yaw: NORTH,
        ..Arena::assembly_works()
    },
    legs: &[
        stand("settle", 10),
        walk("up the ramp", NORTH, 193),
        walk("along the mezzanine", EAST, 200),
        walk("along the bridge", SOUTH, 176),
        stand("on the bridge", 10),
        walk("off the edge", EAST, 64),
        stand("below", 60),
    ],
};

/// The assembly works' floor north-west of the bridge: south into a 1.2 m low cover module, a
/// thruster jump over it, and east into the 2 m barrier.
pub const WORKS_COVER: Scenario = Scenario {
    name: "the works' cover",
    arena: || Arena {
        spawn: Vec3i::new(-1_100, 0, -1_500),
        module_pads: vec![ModulePad {
            center: Vec3i::new(-1_100, 0, -1_500),
            module: ArenaModule::Thrusters,
        }],
        spawn_yaw: SOUTH,
        ..Arena::assembly_works()
    },
    legs: &[
        stand("settle", 10),
        walk("into the cover", SOUTH, 64),
        jump_toward("jump", SOUTH),
        walk("rise", SOUTH, 16),
        walk("over", SOUTH, 40),
        stand("land", 45),
        walk("into the barrier", EAST, 48),
        stand("against the barrier", 10),
    ],
};

/// The assembly works' crane tower from the south: onto the jump pad at its foot, thrown up onto
/// its 5 m top.
pub const WORKS_TOWER_PAD: Scenario = Scenario {
    name: "the works' pad onto the crane tower",
    arena: || Arena {
        spawn: Vec3i::new(2_200, 0, -1_250),
        spawn_yaw: NORTH,
        ..Arena::assembly_works()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", NORTH, 38),
        stand("thrown", 90),
        stand("on the tower", 30),
    ],
};

/// The assembly works' work platforms: east from the bay floor with jump held, a jump onto each
/// 1 m step in turn (no air jump since shooter#133) and onto the crane tower's 5 m top.
pub const WORKS_STEPS: Scenario = Scenario {
    name: "the works' steps to the crane tower",
    arena: || Arena {
        spawn: Vec3i::new(1_000, 0, -2_200),
        spawn_yaw: EAST,
        ..Arena::assembly_works()
    },
    legs: &[
        stand("settle", 10),
        hop("hop up the steps", EAST, 140),
        // Pulling back in the air (air control) so the last jump lands on the tower's 4 m top.
        walk("brake", WEST, 15),
        stand("on the tower", 60),
    ],
};

/// Pitch steps from the tower grapple's eye (2330, 165, -1450) that put the line from the grapple
/// module's muzzle on the crane mast's ring, over the tower's lip.
const MAST_PITCH: i16 = 6_400;

/// The assembly works' crane mast from the floor south of the tower: hook its ring, reel up the
/// tower's face and over its edge, and let go onto the top.
pub const WORKS_GRAPPLE: Scenario = Scenario {
    name: "the works' grapple onto the crane tower",
    arena: || Arena {
        spawn: Vec3i::new(2_330, 0, -1_450),
        spawn_yaw: NORTH,
        ..Arena::assembly_works()
    },
    legs: &[
        hold(
            "aim the grapple",
            Intent {
                yaw: NORTH,
                pitch: MAST_PITCH,
                ..Intent::IDLE
            },
            15,
        ),
        hold(
            "hook and reel in",
            Intent {
                yaw: NORTH,
                pitch: MAST_PITCH,
                grapple: true,
                ..Intent::IDLE
            },
            120,
        ),
        walk("let go onto the tower", NORTH, 30),
        stand("on the tower", 50),
    ],
};

/// The proving cell from the foot of its north gallery's ramp: north up the 12 m ramp onto the
/// gallery, east along its deck past the thrusters, then south off its edge between its low
/// covers to the floor 3 m below.
pub const CELL_GALLERY: Scenario = Scenario {
    name: "the cell's ramp and gallery",
    arena: || Arena {
        spawn: Vec3i::new(-1_400, 0, 150),
        spawn_yaw: NORTH,
        ..Arena::proving_cell()
    },
    legs: &[
        stand("settle", 10),
        walk("up the ramp", NORTH, 174),
        walk("along the gallery", EAST, 123),
        stand("on the gallery", 10),
        walk("off the edge", SOUTH, 44),
        stand("below", 75),
    ],
};

/// The proving cell's stage: south up its north ramp onto the 2 m stage, across it past the rail
/// capacitor and down its south ramp.
pub const CELL_STAGE: Scenario = Scenario {
    name: "the cell's stage",
    arena: || Arena {
        spawn: Vec3i::new(0, 0, -1_250),
        spawn_yaw: SOUTH,
        ..Arena::proving_cell()
    },
    legs: &[
        stand("settle", 10),
        walk("up the ramp", SOUTH, 152),
        stand("on the stage", 25),
        walk("down the south ramp", SOUTH, 200),
        stand("at its foot", 10),
    ],
};

/// The proving cell's jump pad in front of the north gallery: onto it, thrown north onto the
/// gallery's deck.
pub const CELL_PAD: Scenario = Scenario {
    name: "the cell's pad onto the gallery",
    arena: || Arena {
        spawn: Vec3i::new(-700, 0, -650),
        spawn_yaw: NORTH,
        ..Arena::proving_cell()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", NORTH, 32),
        stand("thrown", 90),
        stand("on the gallery", 20),
    ],
};

/// Aim about 16 degrees above horizontal from the stage at the north wall
/// beyond the service lane. The rope pulls from the mounted grapple.
const GALLERY_PITCH: i16 = 2_937;

/// The proving cell from its stage's north edge: hook the north wall over the gallery, get reeled
/// up and over the gallery's edge, let go and steer east along it (off the swing's drift toward the
/// pipes) down onto its deck.
pub const CELL_GRAPPLE: Scenario = Scenario {
    name: "the cell's grapple onto the gallery",
    arena: || Arena {
        spawn: Vec3i::new(-100, STAGE_TOP, -250),
        spawn_yaw: NORTH,
        ..Arena::proving_cell()
    },
    legs: &[
        hold(
            "aim the grapple",
            Intent {
                yaw: NORTH,
                pitch: GALLERY_PITCH,
                ..Intent::IDLE
            },
            15,
        ),
        hold(
            "hook and reel in",
            Intent {
                yaw: NORTH,
                pitch: GALLERY_PITCH,
                grapple: true,
                ..Intent::IDLE
            },
            // Release as the robot clears the lip. The wall is now six
            // metres beyond the deck, so momentum carries it the rest of the way.
            110,
        ),
        walk("let go onto the gallery", EAST, 25),
        stand("on the gallery", 60),
    ],
};

/// The drydock from the foot of its west gantry's north ramp: south up the 16 m ramp onto the
/// 4 m gantry, along it to the north gangway, then west over the gangway and the hull's
/// shoulder onto the foredeck.
pub const DOCK_GANTRY: Scenario = Scenario {
    name: "the dock's gantry and gangway",
    arena: || Arena {
        spawn: Vec3i::new(GANTRY_X, 0, -3_200),
        spawn_yaw: SOUTH,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("up the ramp", SOUTH, 213),
        walk("along the gantry", SOUTH, 40),
        stand("on the gantry", 10),
        walk("over the gangway", WEST, 94),
        stand("on the foredeck", 20),
    ],
};

/// The drydock's west foredeck: south up the 8 m ramp onto the 6 m stern deck, and along it.
pub const DOCK_STERN: Scenario = Scenario {
    name: "the dock's stern ramp",
    arena: || Arena {
        spawn: Vec3i::new(SHIP_X, FOREDECK_TOP, 0),
        spawn_yaw: SOUTH,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("up the ramp", SOUTH, 200),
        stand("on the stern deck", 40),
    ],
};

/// The drydock's west outer lane: onto its jump pad, thrown east over the hull's shoulder onto
/// the foredeck.
pub const DOCK_PAD: Scenario = Scenario {
    name: "the dock's pad onto the foredeck",
    arena: || Arena {
        spawn: Vec3i::new(-3_650, 0, -600),
        spawn_yaw: EAST,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", EAST, 40),
        stand("thrown", 120),
        stand("on the foredeck", 20),
    ],
};

/// Pitch steps from the outer lane's eye (-3300, 165, -2200) up to the bow mast's top on the
/// foredeck, (-2200, 670, -2200): atan(505 / 1100) ≈ 24.7°, raised about 1.6° so the line from
/// the grapple module's muzzle (below the eye) still meets the mast's top, and about 0.5° more
/// since the rope is tied at the module (shooter#104), so the robot's swing toward the mast
/// leaves it over the foredeck when it lets go.
const BOW_MAST_PITCH: i16 = 4_880;

/// The drydock's west outer lane: hook the bow mast over the hull, get reeled up over the
/// shoulder and flung toward the mast, let go and step back to land on the foredeck short of
/// the mast's foot.
pub const DOCK_GRAPPLE: Scenario = Scenario {
    name: "the dock's grapple onto the foredeck",
    arena: || Arena {
        spawn: Vec3i::new(-3_300, 0, -2_200),
        spawn_yaw: EAST,
        ..Arena::drydock()
    },
    legs: &[
        hold(
            "aim the grapple",
            Intent {
                yaw: EAST,
                pitch: BOW_MAST_PITCH,
                ..Intent::IDLE
            },
            15,
        ),
        hold(
            "hook and reel in",
            Intent {
                yaw: EAST,
                pitch: BOW_MAST_PITCH,
                grapple: true,
                ..Intent::IDLE
            },
            138,
        ),
        walk("let go onto the foredeck", WEST, 10),
        stand("on the foredeck", 90),
    ],
};

/// The drydock's west outer lane (shooter#153): along the wall onto the pad north of its south
/// container, thrown east and south over the hull's shoulder onto the freighter's 6 m stern deck.
pub const DOCK_STERN_PAD: Scenario = Scenario {
    name: "the dock's pad onto the stern deck",
    arena: || Arena {
        spawn: Vec3i::new(-3_750, 0, 1_300),
        spawn_yaw: NORTH,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", NORTH, 36),
        stand("thrown", 120),
        stand("on the stern deck", 20),
    ],
};

/// The cutter in the drydock's east berth (shooter#153): north up its gantry's bow ramp to 2 m,
/// east off it onto the prow step before the prow's ramp, and north up that onto the foredeck.
pub const DOCK_PROW: Scenario = Scenario {
    name: "the dock's prow onto the cutter",
    arena: || Arena {
        spawn: Vec3i::new(-GANTRY_X, 0, 3_200),
        spawn_yaw: NORTH,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("up the gantry's ramp", NORTH, 107),
        walk("onto the prow", EAST, 87),
        stand("on the prow", 10),
        walk("up the prow's ramp", NORTH, 160),
        stand("on the foredeck", 20),
    ],
};

/// The cutter's foredeck behind its prow: north up the fore ramp onto the 6 m bridge, along it
/// and down its after ramp onto the after deck.
pub const DOCK_BRIDGE: Scenario = Scenario {
    name: "the dock's bridge on the cutter",
    arena: || Arena {
        spawn: Vec3i::new(-SHIP_X, FOREDECK_TOP, 1_000),
        spawn_yaw: NORTH,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("up the fore ramp", NORTH, 187),
        stand("on the bridge", 20),
        walk("down the after ramp", NORTH, 167),
        stand("on the after deck", 20),
    ],
};

/// The drydock's east outer lane: onto the cutter's pad, thrown west over the hull's shoulder
/// onto its foredeck before the bridge.
pub const DOCK_CUTTER_PAD: Scenario = Scenario {
    name: "the dock's pad onto the cutter",
    arena: || Arena {
        spawn: Vec3i::new(3_750, 0, 800),
        spawn_yaw: WEST,
        ..Arena::drydock()
    },
    legs: &[
        stand("settle", 10),
        walk("onto the pad", WEST, 40),
        stand("thrown", 120),
        stand("on the foredeck", 20),
    ],
};

pub const ALL: &[Scenario] = &[
    SPRINT_AND_CROUCH,
    NO_AIR_JUMP,
    THRUSTER_JUMP,
    JUMP_PAD,
    RAMP_SPRINT,
    THIN_WALL,
    STEP,
    ROCKET_JUMP,
    SHOOTING_RANGE,
    GRAPPLE,
    CLOSE_RANGE,
    YARD_WALKWAY,
    YARD_JUMP_PAD,
    WORKS_RAMP_AND_BRIDGE,
    WORKS_COVER,
    WORKS_TOWER_PAD,
    WORKS_STEPS,
    WORKS_GRAPPLE,
    CELL_GALLERY,
    CELL_STAGE,
    CELL_PAD,
    CELL_GRAPPLE,
    DOCK_GANTRY,
    DOCK_STERN,
    DOCK_PAD,
    DOCK_GRAPPLE,
    DOCK_STERN_PAD,
    DOCK_PROW,
    DOCK_BRIDGE,
    DOCK_CUTTER_PAD,
];

/// This tick's controls for scripted person `index`: run and strafe in turns, sweep the view
/// round, hop, crouch, hold the trigger two thirds of the time, swap weapons every 5 s and swing
/// the blade now and then, its legs on the named loadouts' preset layout
/// ([`crate::bindings::Bindings::preset`]; every named loadout has the same legs). A pure
/// function of the tick, so a replay needs nothing else. The match replays (`shooter-replay`)
/// and the native client's offscreen profile run play it.
#[must_use]
pub fn scripted_intent(index: u8, tick: u32) -> Intent {
    let person = u32::from(index);
    let segment = (tick + 45 * person) / 90;
    let weapons = Weapon::ROTATION;
    let forward = if segment % 4 == 3 { -1 } else { 1 };
    let strafe = if segment.is_multiple_of(2) { 1 } else { -1 };
    #[allow(clippy::cast_possible_truncation)]
    Intent {
        forward,
        strafe,
        yaw: (tick.wrapping_mul(40 + 13 * person) + person * 16_384) as u16,
        jump: (tick + 30 * person) % 120 < 2,
        sprint: segment.is_multiple_of(3),
        crouch: segment % 5 == 4 && tick % 90 < 20,
        pitch: 0,
        fire: (tick + 20 * person) % 60 < 40,
        melee: (tick + 50 * person).is_multiple_of(200),
        // The grapple module's own key, a second held every four (shooter#104).
        grapple: (tick + 70 * person) % 240 < 60,
        // A weapon every 5 s and, halfway between, the copy on part 9 (the twin rail's second
        // rail gun, the rocket pod's third launcher; refused where it is no gun, shooter#125).
        select: if tick.is_multiple_of(300) {
            Some(Select::Weapon(
                weapons[(tick / 300 + person) as usize % weapons.len()],
            ))
        } else if tick % 300 == 150 {
            Some(Select::Part(crate::robot::PartId(9)))
        } else {
            None
        },
        edit: false,
        repair: None,
        // The self-destruct (shooter#131): armed and cancelled half a second later, then armed
        // again 4.5 s after that to go off 3 s on, once a minute (person 0 from 20 s into the
        // match, each further person 10 s earlier; a press while dead is refused).
        destruct: matches!((tick + 600 * person) % 3600, 1200 | 1230 | 1500),
        // No salvage claims: the scripted match keeps its replays (shooter#184 tests claim).
        salvage: false,
        rebuild: None,
        // No resupply: the scripted match keeps its replays (shooter#129 tests resupply).
        resupply: false,
        // A weapon group: the parts 7 to 12 asked to fire together for 0.75 s every 4 s
        // (shooter#127; the twin rail's two rail guns at once, the rocket pod staggered by its
        // salvo limit, refused where a part is no gun).
        triggers: if (tick + 35 * person) % 240 < 45 {
            (7..=12).map(crate::robot::PartId).collect()
        } else {
            crate::weapons::Triggers::NONE
        },
        motors: {
            let layout = crate::mechanics::Layout::of(&crate::robot::STANDARD);
            crate::bindings::Bindings::preset(&layout).resolve(
                &layout,
                &mut crate::bindings::BindingState::default(),
                crate::bindings::Pressed::wasd(forward, strafe),
            )
        },
    }
}

/// The robot build scripted person `index` asks for when it joins: the first person comes back
/// as the [`HEAVY`] build after its first death, the second as the modded [`SKIRMISHER`]
/// (rapid-cycler rifle, efficiency-coiled shotgun), the third as the [`TWIN_RAIL`] and the fourth
/// as the [`ROCKET_POD`] (one weapon mounted several times, shooter#125) and the fifth as the
/// [`RAIL_RACK`] (six weapons on two mount rails, shooter#126); the others keep the
/// standard build.
#[must_use]
pub const fn scripted_build(index: u8) -> Option<Assembly> {
    match index {
        0 => Some(HEAVY),
        1 => Some(SKIRMISHER),
        2 => Some(TWIN_RAIL),
        3 => Some(ROCKET_POD),
        4 => Some(RAIL_RACK),
        _ => None,
    }
}

/// A staged shot at a map's arena cover (shooter#102's visual captures, the profile run's
/// `cover` scene): the standard build standing at `feet` (units) behind a piece of the arena's
/// static cover, aiming at `yaw` and `pitch` past it, so the camera over its right shoulder
/// sees a target beyond while its rifle's muzzle, low on its left, is behind the cover: the
/// rifle's shots stop on the cover, short of the reticle ([`crate::aim::Lands::Blocked`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoverShot {
    pub map: crate::maps::MapId,
    pub feet: [f32; 3],
    pub yaw: u16,
    pub pitch: i16,
}

/// The staged cover shots, one per map that has one: the assembly works' and the proving
/// cell's (found by searching each map's floor for a spot where the rifle's shot is blocked
/// about 3 m ahead by the arena's static cover, where the camera sees it, while the camera's
/// target lies 17 m or more beyond).
pub const COVER_SHOTS: [CoverShot; 2] = [
    CoverShot {
        map: crate::maps::MapId::AssemblyWorks,
        feet: [-1_900.0, 1.0, -1_500.0],
        yaw: 18_432,
        pitch: 0,
    },
    CoverShot {
        map: crate::maps::MapId::ProvingCell,
        feet: [-300.0, 1.0, -1_300.0],
        yaw: 18_432,
        pitch: 0,
    },
];

/// When the staged fighter starts firing (ticks): the captures at 60 and 90 ticks show beams.
pub const COVER_FIRE_TICK: u32 = 45;

impl CoverShot {
    /// The staged shot on `map`, if it has one.
    #[must_use]
    pub fn of(map: crate::maps::MapId) -> Option<Self> {
        COVER_SHOTS.into_iter().find(|shot| shot.map == map)
    }

    /// Its intent at `tick`: holding the rifle, aimed past the cover, standing still, firing
    /// from [`COVER_FIRE_TICK`] on.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        Intent {
            yaw: self.yaw,
            pitch: self.pitch,
            select: Some(Select::Weapon(Weapon::EnergyRifle)),
            fire: tick >= COVER_FIRE_TICK,
            ..Intent::IDLE
        }
    }
}

/// A staged hooked swing on a kit-built map (shooter#104's captures, the profile run's `swing`
/// scene): the standard build standing at `feet` (units) below high arena geometry, aimed at
/// `yaw` and `pitch` at it; from [`SWING_HOOK_TICK`] it holds the grapple module's key, so the
/// hook leaves the module's muzzle, sets on the arena and the rope, tied at the module, reels
/// the robot up off the floor and swings it toward the anchor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HookedSwing {
    pub map: crate::maps::MapId,
    pub feet: [f32; 3],
    pub yaw: u16,
    pub pitch: i16,
}

/// The staged hooked swings, one per map that has one: the assembly works' crane mast from the
/// floor south of its tower ([`WORKS_GRAPPLE`]'s hook, held on).
pub const HOOKED_SWINGS: [HookedSwing; 1] = [HookedSwing {
    map: crate::maps::MapId::AssemblyWorks,
    feet: [2_330.0, 1.0, -1_450.0],
    yaw: NORTH,
    pitch: MAST_PITCH,
}];

/// When the staged fighter hooks (ticks): settled on the floor first.
pub const SWING_HOOK_TICK: u32 = 50;

impl HookedSwing {
    /// The staged swing on `map`, if it has one.
    #[must_use]
    pub fn of(map: crate::maps::MapId) -> Option<Self> {
        HOOKED_SWINGS.into_iter().find(|swing| swing.map == map)
    }

    /// Its intent at `tick`: aimed at the anchor, standing still, holding the grapple module's
    /// key from [`SWING_HOOK_TICK`] on.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        Intent {
            yaw: self.yaw,
            pitch: self.pitch,
            grapple: tick >= SWING_HOOK_TICK,
            ..Intent::IDLE
        }
    }
}

/// The profile run's staged salvage (shooter#184, the `salvage` scene, any map): the standard
/// build standing at the map's spawn facing `yaw`, an intact laser lying 1 m ahead and 1 m to one
/// side and a rail gun 2.5 m ahead and 1.2 m to the other ([`SalvageScene::items`]); it presses salvage at [`SALVAGE_PRESS_TICK`],
/// mounting the laser (the nearer) on a free socket of its front. The captures before show the
/// laser lit and the prompt, after it the laser on the robot.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SalvageScene {
    pub feet: [f32; 3],
    pub yaw: u16,
}

/// When the staged fighter presses salvage (ticks).
pub const SALVAGE_PRESS_TICK: u32 = 150;

impl SalvageScene {
    /// The staged salvage on `map`: at its spawn.
    #[must_use]
    pub fn of(map: crate::maps::MapId) -> Self {
        let arena = map.arena();
        #[allow(clippy::cast_precision_loss)]
        let feet = [
            arena.spawn.x as f32,
            arena.spawn.y as f32 + 1.0,
            arena.spawn.z as f32,
        ];
        Self {
            feet,
            yaw: arena.spawn_yaw,
        }
    }

    /// The items laid before it, beside its line of sight (the camera behind it sees them): a laser
    /// 1 m ahead and 1 m to one side (in reach), a rail gun 2.5 m ahead and 1.2 m to the other.
    #[must_use]
    pub fn items(self) -> Vec<crate::salvage::Salvage> {
        let (x, z) = crate::trig::direction(self.yaw);
        #[allow(clippy::cast_possible_truncation)]
        let at = |ahead: i32, aside: i32| {
            let scale =
                |length: i32, unit: i32| crate::trig::checked_scale(length, unit).unwrap_or(0);
            crate::physics::Vec3i::new(
                self.feet[0] as i32 + scale(ahead, x) + scale(aside, z),
                self.feet[1] as i32,
                self.feet[2] as i32 + scale(ahead, z) - scale(aside, x),
            )
        };
        [
            (0, crate::robot::parts::LASER, (100, 100)),
            (1, crate::robot::parts::RAIL_GUN, (250, -120)),
        ]
        .into_iter()
        .map(|(id, kind, (ahead, aside))| crate::salvage::Salvage {
            carrier: None,
            bag_slot: 0,
            install: None,
            id,
            kind: kind.id,
            health: kind.health,
            modification: None,
            at: at(ahead, aside),
            from: 0,
            expires_in: crate::salvage::LIFETIME_TICKS,
        })
        .collect()
    }

    /// Its intent at `tick`: standing still facing its yaw, pressing salvage once.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        Intent {
            yaw: self.yaw,
            salvage: tick == SALVAGE_PRESS_TICK,
            ..Intent::IDLE
        }
    }
}
/// The profile run's staged resupply (shooter#129, the `resupply` scene, any kit-built map): the
/// standard build on the map's first ammunition station, a metre off its centre facing its
/// beacon; it fires its shotgun at the floor ahead to spend shells (its own generator keeps its
/// electricity full, so an energy station would have nothing to give), then holds resupply from
/// [`RESUPPLY_HOLD_TICK`]. The capture just after shows the station lit and the HUD refilling,
/// a later one the magazine full again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResupplyScene {
    pub feet: [f32; 3],
    pub yaw: u16,
}

/// When the staged fighter stops firing and holds resupply (ticks).
pub const RESUPPLY_HOLD_TICK: u32 = 140;

impl ResupplyScene {
    /// The staged resupply on `map`, if it has an ammunition station.
    #[must_use]
    pub fn of(map: crate::maps::MapId) -> Option<Self> {
        let station = map
            .arena()
            .stations
            .into_iter()
            .find(|station| station.resource == crate::resupply::Resource::Ammo)?;
        #[allow(clippy::cast_precision_loss)]
        let feet = [
            station.center.x as f32 - 100.0,
            station.center.y as f32 + 1.0,
            station.center.z as f32 - 100.0,
        ];
        // Toward the beacon at the plate's +X, +Z corner: half a quarter turn from +Z.
        Some(Self { feet, yaw: 8_192 })
    }

    /// Its intent at `tick`: the shotgun firing at the floor, then holding resupply.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        Intent {
            yaw: self.yaw,
            pitch: -1_200,
            select: Some(crate::weapons::Select::Weapon(
                crate::weapons::Weapon::Shotgun,
            )),
            fire: tick < RESUPPLY_HOLD_TICK,
            resupply: tick >= RESUPPLY_HOLD_TICK,
            ..Intent::IDLE
        }
    }
}

/// A staged pour of the liquids (`--scene liquids`, [`crate::liquids`]): from the map's first
/// spawn point the local fighter, the standard build with a fuel gun, a flamethrower and an acid
/// sprayer on its front, sweeps a fuel stream over the floor ahead of it (until
/// [`LIQUID_LIGHT_TICK`]), lights the slick with the flamethrower, then sprays acid off to its
/// right (from [`LIQUID_ACID_TICK`]) and watches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiquidScene {
    pub feet: [f32; 3],
    pub yaw: u16,
}

/// When the staged pour stops pouring fuel and lights it (ticks).
pub const LIQUID_LIGHT_TICK: u32 = 200;
/// When it starts spraying acid, and stops (ticks).
pub const LIQUID_ACID_TICK: u32 = 330;
pub const LIQUID_ACID_END_TICK: u32 = 450;

impl LiquidScene {
    /// The fuel gun, the flamethrower and the acid sprayer, by part (the standard build's
    /// shotgun, SMG and blade).
    pub const FUEL_GUN: PartId = PartId(10);
    pub const FLAMETHROWER: PartId = PartId(7);
    pub const ACID_SPRAYER: PartId = PartId(8);

    /// The staged pour on `map`: at its first spawn point, facing as it does.
    #[must_use]
    pub fn of(map: crate::maps::MapId) -> Self {
        let arena = map.arena();
        #[allow(clippy::cast_precision_loss)]
        let feet = [
            arena.spawn.x as f32,
            arena.spawn.y as f32 + 1.0,
            arena.spawn.z as f32,
        ];
        // Turned off the yard's west wall, onto the open floor.
        Self {
            feet,
            yaw: arena.spawn_yaw.wrapping_add(5_000),
        }
    }

    /// The build it plays: the standard build with its three liquid and fire weapons. Staged as
    /// a script would place it: the acid sprayer is a special weapon no person's build carries.
    #[must_use]
    pub fn build(self) -> Assembly {
        use crate::robot::parts::{ACID_SPRAYER, FLAMETHROWER, FUEL_GUN};
        let mut candidate = crate::robot::STANDARD.candidate();
        for part in &mut candidate.parts {
            match PartId(part.id) {
                Self::FUEL_GUN => part.kind = FUEL_GUN.id.0,
                Self::FLAMETHROWER => part.kind = FLAMETHROWER.id.0,
                Self::ACID_SPRAYER => part.kind = ACID_SPRAYER.id.0,
                _ => {}
            }
        }
        crate::robot::BETA
            .validate(&candidate)
            .expect("the staged pour's build")
    }

    /// Its intent at `tick`: the fuel stream swept 20° either way over the floor about 5 m
    /// ahead, a pause, the flame on the slick's near edge, a pause, then acid to the right.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        let sweep = |period: u32, span: i32| {
            let phase = i32::try_from(tick % period).unwrap_or(0);
            let half = i32::try_from(period / 2).unwrap_or(1);
            let tri = if phase < half {
                phase
            } else {
                2 * half - phase
            };
            let offset = span * (2 * tri - half) / half;
            self.yaw
                .wrapping_add_signed(i16::try_from(offset).unwrap_or(0))
        };
        let (part, yaw, pitch, fire) = match tick {
            0..LIQUID_LIGHT_TICK => (Self::FUEL_GUN, sweep(100, 3_640), -4_000, tick > 10),
            LIQUID_LIGHT_TICK..LIQUID_ACID_TICK => (
                Self::FLAMETHROWER,
                self.yaw,
                -3_800,
                (LIQUID_LIGHT_TICK + 10..LIQUID_LIGHT_TICK + 70).contains(&tick),
            ),
            _ => (
                Self::ACID_SPRAYER,
                self.yaw.wrapping_add(9_000),
                -2_400,
                tick < LIQUID_ACID_END_TICK,
            ),
        };
        Intent {
            yaw,
            pitch,
            select: Some(Select::Part(part)),
            fire,
            ..Intent::IDLE
        }
    }
}

/// A staged walk (shooter#58's captures): from the map's first spawn point the local fighter
/// walks a circle about 13 m across, turning 48° a second, on its legs as they are or, `lame`,
/// with its first leg shot off, so a biped hops (Atlas D2.i58.2). Played with `--loadout` it
/// shows a build's walk: the loaded warden's or brawler's (`player::LEG_CAPACITY_KG`) or the
/// robo-dog's four-legged gait.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WalkScene {
    pub feet: [f32; 3],
    pub yaw: u16,
    /// Its first leg is shot off when it is staged.
    pub lame: bool,
}

/// How far (binary yaw) the staged walk turns each tick: 48° a second.
pub const WALK_TURN_PER_TICK: u16 = 146;

impl WalkScene {
    /// The staged walk on `map`, `lame` or not.
    #[must_use]
    pub fn of(map: crate::maps::MapId, lame: bool) -> Self {
        let arena = map.arena();
        let spawn = arena
            .spawns
            .first()
            .copied()
            .unwrap_or(crate::arena::Spawn {
                feet: arena.spawn,
                yaw: arena.spawn_yaw,
            });
        #[allow(clippy::cast_precision_loss)]
        let feet = [
            spawn.feet.x as f32,
            spawn.feet.y as f32 + 1.0,
            spawn.feet.z as f32,
        ];
        Self {
            feet,
            yaw: spawn.yaw,
            lame,
        }
    }

    /// Its intent at `tick`: ahead, turning steadily.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        #[allow(clippy::cast_possible_truncation)]
        let turn = tick.wrapping_mul(u32::from(WALK_TURN_PER_TICK)) as u16;
        Intent {
            forward: 1,
            yaw: self.yaw.wrapping_add(turn),
            ..Intent::IDLE
        }
    }
}

/// A staged camera turn (shooter#180's renderer measurements): the standard build stands at the
/// map's first spawn while the camera, `turning`, flicks round at 360° a second, the other way
/// each second; otherwise (`stand`) it stands looking ahead, the run to compare against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TurnScene {
    pub feet: [f32; 3],
    pub yaw: u16,
    pub turning: bool,
}

/// How far (binary yaw) the staged turn flicks each tick: 360° a second.
pub const FLICK_PER_TICK: u16 = 1_092;

impl TurnScene {
    /// The staged turn on `map`, `turning` or standing still.
    #[must_use]
    pub fn of(map: crate::maps::MapId, turning: bool) -> Self {
        let arena = map.arena();
        let spawn = arena
            .spawns
            .first()
            .copied()
            .unwrap_or(crate::arena::Spawn {
                feet: arena.spawn,
                yaw: arena.spawn_yaw,
            });
        #[allow(clippy::cast_precision_loss)]
        let feet = [
            spawn.feet.x as f32,
            spawn.feet.y as f32 + 1.0,
            spawn.feet.z as f32,
        ];
        Self {
            feet,
            yaw: spawn.yaw,
            turning,
        }
    }

    /// Its intent at `tick`: the camera a second round one way, a second back.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        let second = u32::from(crate::TICK_HZ);
        let into = tick % (2 * second);
        let swept = if into < second {
            into
        } else {
            2 * second - into
        };
        #[allow(clippy::cast_possible_truncation)]
        let turn = if self.turning {
            swept.wrapping_mul(u32::from(FLICK_PER_TICK)) as u16
        } else {
            0
        };
        Intent {
            yaw: self.yaw.wrapping_add(turn),
            ..Intent::IDLE
        }
    }
}

/// A staged scene of the profile run (`--scene <name>`, `?scene=<name>`), played by the local
/// fighter instead of the scripted person: `cover` ([`CoverShot`]), `swing` ([`HookedSwing`]),
/// `salvage` ([`SalvageScene`]), `resupply` ([`ResupplyScene`]), `walk` and `hop`
/// ([`WalkScene`]), `turn` and `stand` ([`TurnScene`]), or `liquids` ([`LiquidScene`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Staged {
    Cover(CoverShot),
    Swing(HookedSwing),
    Salvage(SalvageScene),
    Resupply(ResupplyScene),
    Walk(WalkScene),
    Turn(TurnScene),
    Liquids(LiquidScene),
}

impl Staged {
    /// The scene `name` on `map`.
    ///
    /// # Errors
    ///
    /// If `name` is no staged scene, or `map` has none of it.
    pub fn named(name: &str, map: crate::maps::MapId) -> Result<Self, String> {
        match name {
            "cover" => CoverShot::of(map)
                .map(Self::Cover)
                .ok_or_else(|| format!("no staged cover shot on {map}")),
            "swing" => HookedSwing::of(map)
                .map(Self::Swing)
                .ok_or_else(|| format!("no staged hooked swing on {map}")),
            "salvage" => Ok(Self::Salvage(SalvageScene::of(map))),
            "resupply" => ResupplyScene::of(map)
                .map(Self::Resupply)
                .ok_or_else(|| format!("no resupply station on {map}")),
            "walk" => Ok(Self::Walk(WalkScene::of(map, false))),
            "hop" => Ok(Self::Walk(WalkScene::of(map, true))),
            "turn" => Ok(Self::Turn(TurnScene::of(map, true))),
            "stand" => Ok(Self::Turn(TurnScene::of(map, false))),
            "liquids" => Ok(Self::Liquids(LiquidScene::of(map))),
            other => Err(format!("unknown scene {other}")),
        }
    }

    /// Where the local fighter stands (units).
    #[must_use]
    pub const fn feet(self) -> [f32; 3] {
        match self {
            Self::Cover(shot) => shot.feet,
            Self::Swing(swing) => swing.feet,
            Self::Salvage(scene) => scene.feet,
            Self::Resupply(scene) => scene.feet,
            Self::Walk(scene) => scene.feet,
            Self::Turn(scene) => scene.feet,
            Self::Liquids(scene) => scene.feet,
        }
    }

    /// The way it faces (binary yaw).
    #[must_use]
    pub const fn yaw(self) -> u16 {
        match self {
            Self::Cover(shot) => shot.yaw,
            Self::Swing(swing) => swing.yaw,
            Self::Salvage(scene) => scene.yaw,
            Self::Resupply(scene) => scene.yaw,
            Self::Walk(scene) => scene.yaw,
            Self::Turn(scene) => scene.yaw,
            Self::Liquids(scene) => scene.yaw,
        }
    }

    /// The build the local fighter is staged as, when the scene names one (the `liquids` pour).
    #[must_use]
    pub fn build(self) -> Option<Assembly> {
        match self {
            Self::Liquids(scene) => Some(scene.build()),
            _ => None,
        }
    }

    /// Whether its first leg is shot off when it is staged (the `hop` walk).
    #[must_use]
    pub const fn lame(self) -> bool {
        matches!(self, Self::Walk(WalkScene { lame: true, .. }))
    }

    /// The salvage items it lays in the match when it is staged.
    #[must_use]
    pub fn salvage(self) -> Vec<crate::salvage::Salvage> {
        match self {
            Self::Salvage(scene) => scene.items(),
            Self::Cover(_)
            | Self::Swing(_)
            | Self::Resupply(_)
            | Self::Walk(_)
            | Self::Turn(_)
            | Self::Liquids(_) => Vec::new(),
        }
    }

    /// Its intent at `tick`.
    #[must_use]
    pub fn intent(self, tick: u32) -> Intent {
        match self {
            Self::Cover(shot) => shot.intent(tick),
            Self::Swing(swing) => swing.intent(tick),
            Self::Salvage(scene) => scene.intent(tick),
            Self::Resupply(scene) => scene.intent(tick),
            Self::Walk(scene) => scene.intent(tick),
            Self::Turn(scene) => scene.intent(tick),
            Self::Liquids(scene) => scene.intent(tick),
        }
    }
}
