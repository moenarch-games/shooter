//! The proving cell (`proving-cell`, shooter#53, polished in shooter#151): the beta's small
//! close-quarters arena, a purpose-built combat test facility (owner decisions on shooter#53),
//! built from asset-tooling's arena kit ([`crate::arena_kit`]) like the assembly works.
//!
//! A 64 m square cell inside 10 m walls, point-symmetric (every placement in the north half has a
//! twin turned half a turn round the centre in the south), on three levels:
//!
//! - **Ground:** the test floor round the stage, with a 2 m barrier, an assembly line (a 2 m
//!   cradle meeting the stage's corner, an assembly arm and a conveyor; shooter#151) and crates;
//!   a control booth in the north-east (and the south-west) corner, a 7 m room with a doorway on
//!   each inner side, a blast screen across each doorway's line into the back corner and the
//!   test rig's generator (its console) there; a test bay, a 2 m wide and 4 m deep alcove, in the
//!   east (and the west) wall behind a blast screen of its own, open north and south along it;
//!   and under each gallery a 2.6 m high passage from behind the gallery's ramp to the booth's
//!   west doorway.
//! - **2 m:** the test stage in the middle, a 6 m dais with the rail capacitor at its centre and
//!   staggered low cover on it, under the test rig: a 4 m pillar at each corner carrying a lit
//!   canopy at 6 m, the cell's landmark. An 8 m ramp climbs the stage from the north and from the
//!   south, and a double jump reaches it (or the cradle) from the floor. A gantry crane head on
//!   the canopy over the north-east (and the south-west) pillar is the rig's hoist.
//! - **3 m:** an observation gallery along the north (and the south) wall, 4 m deep, with low
//!   cover and a railing at its edge, instrument pipes on the wall behind it and thrusters on it:
//!   a 12 m ramp climbs it along the side wall, a jump pad in front of it throws a fighter onto
//!   it, and the grapple reaches it by the span between the workshop roofs.
//!
//! The stage, the assembly lines, the booths and the ramps cut sightlines over the central floor.
//! The booths have two doorways, the passages under the galleries open along their whole length
//! and the stage has two ramps, so no fight is forced down a one-way corridor; the high ground is
//! reached by a ramp, a jump pad and the grapple each, and tracks climb both ramps. The booths',
//! the test bays' and the passages' ways out are at least 2.4 m wide, so a wheeled or tracked
//! robot spawned there drives out (shooter#151).
//!
//! Twelve spawn points (one per default slot), none in sight of another: in the booths behind
//! their screens, at the passages' screened ends, in the test bays, under the galleries, between
//! a gallery and a booth and in the assembly line's lee. Bot waypoints at the ramps, the stage,
//! the galleries, the passages, the bays and the booths. Repair anchors (shooter#61) lie in the
//! booths' open corners between their doorways; the floor, stage and gallery low cover, the
//! open-floor barrier and the crates are destruction candidates (shooter#60). The blast screens
//! stay intact: the spawn points behind them rely on them.

use crate::arena::{Arena, JumpPad, Spawn};
use crate::arena_kit::{self, Module, Placement, Turn};
use crate::physics::Vec3i;
use crate::pickups::{ArenaModule, ModulePad};
use crate::resupply::{self, Resource, Station};

/// The service circuit and the rooms beyond it.
const CIRCUIT: i32 = 2_200;
pub const HALF_SIZE: i32 = CIRCUIT + crate::rooms::DEPTH;
/// The perimeter's 60 cm walls stand just outside the floor.
const WALL_LINE: i32 = HALF_SIZE + 30;
/// The stage's top (2 m).
pub const STAGE_TOP: i32 = 200;
/// The galleries' top (3 m): a walkway section sits on its supports at 2.6 m.
pub const DECK_TOP: i32 = 300;
const DECK_BASE: i32 = 260;
/// The perimeter walls' height (10 m).
pub const PERIMETER_HEIGHT: i32 = 1_000;
/// The booth's corner post (its walls' inner line), on both axes.
const BOOTH: i32 = 870;

const fn place(module: Module, x: i32, y: i32, z: i32, turn: Turn) -> Placement {
    Placement::new(module, [x, y, z], turn)
}

const fn spawn_at(feet: [i32; 3], yaw: u16) -> Spawn {
    Spawn {
        feet: Vec3i::new(feet[0], feet[1], feet[2]),
        yaw,
    }
}

/// The point turned half a turn round the centre.
const fn turned(point: Vec3i) -> Vec3i {
    Vec3i::new(-point.x, point.y, -point.z)
}

/// The perimeter: two courses of tall wall modules (10 m) on every side and a post at each
/// corner, the upper course in the kit's upper-course modules (no plinth or teal band; the same
/// collision).
fn perimeter() -> Vec<Placement> {
    let mut out = Vec::new();
    for (y, wall, corner) in [
        (0, Module::WallTall, Module::WallCornerTall),
        (
            PERIMETER_HEIGHT / 2,
            Module::WallTallUpper,
            Module::WallCornerTallUpper,
        ),
    ] {
        for i in 0..(HALF_SIZE / 100) {
            let along = -HALF_SIZE + 100 + 200 * i;
            out.push(place(wall, along, y, -WALL_LINE, Turn::None));
            out.push(place(wall, along, y, WALL_LINE, Turn::None));
            out.push(place(wall, -WALL_LINE, y, along, Turn::Quarter));
            out.push(place(wall, WALL_LINE, y, along, Turn::Quarter));
        }
        for (x, z) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            out.push(place(corner, x * WALL_LINE, y, z * WALL_LINE, Turn::None));
        }
    }
    out
}

/// The test rig's canopy over the stage: its underside (6 m).
pub const CANOPY: i32 = STAGE_TOP + 400;

/// The test stage: a 6 m square of 2 m platform blocks round the centre, and the test rig over
/// it (shooter#151), a 4 m pillar at each corner carrying a lit canopy of ceiling panels at 6 m,
/// the cell's landmark (its own twin).
fn stage() -> Vec<Placement> {
    let mut out = Vec::new();
    for x in [-200, 0, 200] {
        for z in [-200, 0, 200] {
            out.push(place(Module::Platform, x, 0, z, Turn::None));
            out.push(place(Module::Ceiling, x, CANOPY, z, Turn::None));
        }
    }
    for x in [-260, 260] {
        for z in [-260, 260] {
            out.push(place(Module::Pillar, x, STAGE_TOP, z, Turn::None));
        }
    }
    out
}

/// The north half's placements (the south half is the same turned half a turn).
fn north() -> Vec<Placement> {
    let mut out = Vec::new();
    // Bridge the workshop roofs at the service lane. The original grapple
    // from the stage needs a high face here, within reach above the gallery.
    for x in [-200, 200] {
        out.push(place(Module::HullRib, x, 420, -CIRCUIT - 30, Turn::None));
    }
    for x in [-300, -100, 100, 300] {
        out.push(place(
            Module::WallTallUpper,
            x,
            500,
            -CIRCUIT - 30,
            Turn::None,
        ));
    }
    // The north gallery: a 20 m deck, 4 m deep, along the north wall from the west wall to x 4 m.
    for i in 0..10 {
        out.push(place(
            Module::Walkway,
            -1_500 + 200 * i,
            DECK_BASE,
            -1_400,
            Turn::None,
        ));
    }
    for x in [-900, 100] {
        out.push(place(Module::Support, x, 0, -1_400, Turn::None));
    }
    // Its 12 m ramp from the floor, 4 m wide, along the west wall, rising north onto the deck.
    for x in [-1_500, -1_300] {
        out.push(place(Module::RampTall, x, 0, -600, Turn::None));
    }
    // Low cover at the gallery's edge (its observation windows), and the cell's instrument pipes
    // on the north wall at the back of the deck.
    out.push(place(Module::CoverLow, -500, DECK_TOP, -1_230, Turn::None).destructible());
    out.push(place(Module::CoverLow, 200, DECK_TOP, -1_230, Turn::None).destructible());
    out.push(place(Module::Pipes, -300, DECK_TOP, -1_575, Turn::None));
    // A railing on the deck's edge at the head of its ramp, over the passage's way in
    // (asset-tooling#838).
    out.push(place(Module::Railing, -1_100, DECK_TOP, -1_205, Turn::None));
    // The test rig's hoist: a gantry crane head on the canopy over the rig's north-east pillar,
    // its jib reaching north over the stage's ramp, 7 m up (asset-tooling#838).
    out.push(place(
        Module::CraneHead,
        260,
        CANOPY + 20,
        -260,
        Turn::Quarter,
    ));

    // The stage's north ramp, 4 m wide, rising south onto the stage from under the gallery's
    // edge, and low cover on the stage's east edge between the rig's pillars.
    for x in [-100, 100] {
        out.push(place(Module::Ramp, x, 0, -700, Turn::Half));
    }
    out.push(place(Module::CoverLow, 250, STAGE_TOP, -50, Turn::Quarter).destructible());

    // The north-east control booth: 4 m walls from a corner post, a doorway south onto the floor
    // and one west into the passage under the gallery.
    out.push(place(Module::WallCorner, BOOTH, 0, -BOOTH, Turn::None));
    out.push(place(Module::Wall, 1_000, 0, -BOOTH, Turn::None));
    out.push(place(Module::Doorway, 1_300, 0, -BOOTH, Turn::None));
    out.push(place(Module::WallHalf, 1_550, 0, -BOOTH, Turn::None));
    out.push(place(Module::WallHalf, BOOTH, 0, -950, Turn::Quarter));
    out.push(place(Module::Wall, BOOTH, 0, -1_100, Turn::Quarter));
    out.push(place(Module::Doorway, BOOTH, 0, -1_400, Turn::Quarter));
    // Inside (shooter#151): a blast screen across the line from each doorway into the booth's
    // back corner (no robot sees over it), each leaving a lane at least 2.4 m wide to both
    // doorways for a wheeled or tracked robot, and the test rig's generator, its control
    // console, in the back corner.
    out.push(place(Module::Barrier, 1_400, 0, -1_150, Turn::None));
    out.push(place(Module::Barrier, 1_150, 0, -1_500, Turn::Quarter));
    out.push(place(Module::Generator, 1_500, 0, -1_540, Turn::None));

    // The test floor's north half: a barrier east of the stage, a test bay in the east wall (a
    // 2 m wide, 4 m deep alcove) behind a blast screen of its own (shooter#151: the open floor
    // no longer looks into it; it opens north and south along the screen), the assembly line
    // west of the stage and crates by the stage's ramp.
    out.push(place(Module::Barrier, 600, 0, -500, Turn::Quarter).destructible());
    for z in [-270, -530] {
        for x in [1_300, 1_500] {
            out.push(place(Module::Wall, x, 0, z, Turn::None));
        }
    }
    out.push(place(Module::Barrier, 950, 0, -400, Turn::Quarter));
    // The assembly line west of the stage (shooter#151, asset-tooling#838), where the container
    // stood: the 2 m assembly cradle meeting the stage's corner (as the container's top did; a
    // double jump still reaches it), an assembly arm west of it reaching east over it, and a
    // 1 m conveyor feeding the arm from the west. The conveyor is no step onto the cradle: the
    // arm stands between them. The three stand face to face, no slot between them for a track
    // or a wheel to catch in (a tracked robot stranded at the lee's spawn point with 40 cm
    // slots).
    out.push(place(Module::AssemblyCradle, -400, 0, -400, Turn::None));
    out.push(place(Module::AssemblyArm, -560, 0, -400, Turn::Quarter));
    out.push(place(Module::Conveyor, -720, 0, -400, Turn::None));
    // A second conveyor in the 1 m slot between the cradle and the stage's ramp, feeding the
    // cradle from the ramp's side: a bot wandered into the slot and stood there 6 s.
    out.push(place(Module::Conveyor, -250, 0, -400, Turn::Quarter));
    out.push(place(Module::Crate, -450, 0, -1_000, Turn::None).destructible());
    out.push(place(Module::Crate, -450, 80, -1_000, Turn::None).destructible());
    // The passage's west end, under the gallery behind its ramp: a barrier screens it, leaving a
    // 2.5 m way in along the north wall (shooter#151: wide enough for tracks and wheels).
    out.push(place(Module::Barrier, -1_150, 0, -1_250, Turn::Quarter));
    out
}

impl Arena {
    /// The proving cell ([`crate::proving_cell`]): the small arena, built from the arena kit.
    #[must_use]
    pub fn proving_cell() -> Self {
        let north = north();
        let rooms = crate::rooms::Workshops::square(HALF_SIZE, &[-1_000, 1_000]).screens(&[
            // Cover the turn out of each gallery and the lane past the test bay.
            (640, -1_770, Turn::None),
            (1_820, 670, Turn::Quarter),
        ]);
        let placements: Vec<Placement> = perimeter()
            .into_iter()
            .chain(stage())
            .chain(north.iter().copied())
            .chain(north.iter().map(|placement| placement.turned_half()))
            .chain(resupply::screens(CIRCUIT))
            .chain(rooms.parts)
            .collect();
        let pieces = arena_kit::pieces(&placements);
        // In front of the gallery, 8.85 m/s up and 4.5 m/s north: over its edge onto its deck.
        let north_pads = [JumpPad {
            center: Vec3i::new(-700, 0, -850),
            half: [80, 80],
            launch: Vec3i::new(0, 885, -450),
        }];
        let pads = north_pads
            .iter()
            .copied()
            .chain(north_pads.iter().map(|pad| JumpPad {
                center: turned(pad.center),
                launch: Vec3i::new(-pad.launch.x, pad.launch.y, -pad.launch.z),
                ..*pad
            }))
            .collect::<Vec<_>>();
        let placements = placements
            .into_iter()
            .chain(pads.iter().map(|pad| {
                place(
                    Module::JumpPad,
                    pad.center.x,
                    pad.center.y,
                    pad.center.z,
                    Turn::None,
                )
            }))
            .collect();
        let north_spawns = [
            // In the booth, behind both blast screens, facing the way out between them.
            spawn_at([1_350, 0, -1_350], 57_344),
            // At the passage's closed west end, behind the gallery's ramp.
            spawn_at([-1_450, 0, -1_450], 16_384),
            // In the test bay.
            spawn_at([1_450, 0, -400], 49_152),
            // Under the gallery, west of the stage's ramp.
            spawn_at([-150, 0, -1_450], 0),
            // Between the gallery's end and the booth.
            spawn_at([750, 0, -1_250], 0),
            // In the lee of the assembly line, by the stage.
            spawn_at([-450, 0, -150], 49_152),
        ];
        let spawns = north_spawns[1..]
            .iter()
            .copied()
            .chain(north_spawns.iter().map(|spawn| Spawn {
                feet: turned(spawn.feet),
                yaw: spawn.yaw.wrapping_add(32_768),
            }))
            .collect();
        let north_waypoints = [
            // The gallery ramp's foot and top, and the deck.
            Vec3i::new(-1_400, 0, 60),
            Vec3i::new(-1_400, DECK_TOP, -1_400),
            Vec3i::new(-600, DECK_TOP, -1_400),
            Vec3i::new(200, DECK_TOP, -1_400),
            // The stage's north ramp foot and the stage, inside the rig's pillars.
            Vec3i::new(0, 0, -1_200),
            Vec3i::new(0, STAGE_TOP, -150),
            Vec3i::new(-150, STAGE_TOP, -150),
            // The passage under the gallery, along the middle of its lane behind the support.
            Vec3i::new(-1_050, 0, -1_525),
            Vec3i::new(-750, 0, -1_525),
            Vec3i::new(-450, 0, -1_550),
            Vec3i::new(500, 0, -1_400),
            // The booth: inside its west doorway, its inner corner, between its screens,
            // inside and outside its south doorway.
            Vec3i::new(1_000, 0, -1_400),
            Vec3i::new(1_050, 0, -1_050),
            Vec3i::new(1_250, 0, -1_300),
            Vec3i::new(1_300, 0, -1_000),
            Vec3i::new(1_300, 0, -650),
            // The floor.
            Vec3i::new(-1_000, 0, -1_000),
            Vec3i::new(-300, 0, -800),
            Vec3i::new(300, 0, -700),
            Vec3i::new(800, 0, -150),
            // West of the assembly line, where the container stood.
            Vec3i::new(-1_000, 0, -450),
            // Out of the test bay: its mouth toward either way out, and on north and south
            // along its screen.
            Vec3i::new(1_100, 0, -440),
            Vec3i::new(1_100, 0, -360),
            Vec3i::new(1_100, 0, -650),
            Vec3i::new(1_100, 0, -150),
            Vec3i::new(600, 0, -300),
        ];
        let waypoints = north_waypoints
            .iter()
            .copied()
            .chain(north_waypoints.iter().copied().map(turned))
            .collect();
        let module_pads = vec![
            ModulePad {
                center: Vec3i::new(0, STAGE_TOP, 0),
                module: ArenaModule::RailCapacitor,
            },
            ModulePad {
                center: Vec3i::new(-1_000, DECK_TOP, -1_400),
                module: ArenaModule::Thrusters,
            },
            ModulePad {
                center: Vec3i::new(1_000, DECK_TOP, 1_400),
                module: ArenaModule::Thrusters,
            },
        ];
        // In the booth's open corner, between its two doorways.
        let north_repairs = [Vec3i::new(1_100, 0, -1_100)];
        let repair_anchors = north_repairs
            .iter()
            .copied()
            .chain(north_repairs.iter().copied().map(turned))
            .chain(rooms.anchors)
            .collect();
        resupply::housed(Self {
            half_size: HALF_SIZE,
            pieces,
            pads,
            posts: Vec::new(),
            spawn: north_spawns[0].feet,
            spawn_yaw: north_spawns[0].yaw,
            spawns,
            module_pads,
            waypoints,
            placements,
            repair_anchors,
            machinery: crate::machinery::Machinery::default(),
            // Resupply stations (shooter#129), each with its twin in the south: energy at the
            // north gallery's far (east) end behind its low cover, the high ground's; fuel on
            // the floor west of the stage's north ramp by the crates; ammunition east of it by
            // the open floor's barrier. None within 5 m of a spawn point.
            stations: resupply::circuit(
                CIRCUIT,
                &[
                    Station {
                        center: Vec3i::new(300, DECK_TOP, -1_400),
                        resource: Resource::Energy,
                    },
                    Station {
                        center: Vec3i::new(-800, 0, -900),
                        resource: Resource::Fuel,
                    },
                    Station {
                        center: Vec3i::new(350, 0, -750),
                        resource: Resource::Ammo,
                    },
                ],
            ),
        })
    }
}
