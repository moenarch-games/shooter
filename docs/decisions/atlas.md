# Decision Atlas

The canonical map of product intent for the shooter. Leaf entries are Decisions (approved by the
owner) and Questions (open). Answered entries are never rewritten; a later Decision links to and
supersedes them. New entries take an issue-derived ID (parent ID + `i` + issue number, e.g.
`3.i12`) so parallel PRs never collide; several entries from one issue add a running number
(`D2.i46.1`, `D2.i46.2`, …).

Decisions state product intent, not shipped behaviour. What works today is described in the
[README](../../README.md). Track the robot beta (D1.i46.1) in shooter#45 and its acceptance in
shooter#63.

## 1. Purpose

- **D1.1** (owner, 2026-11-11): The shooter exists both as a game and as an additional, demanding
  consumer of the owner's foundation crates, so they gather more real-world data. It must never
  block other projects: it gets worker time only when another lane is idle.
- **D1.i46.1** (owner, 2026-11-13; shooter#45, shooter#46): Move the playable proof of concept to a
  beta-quality third-person modular robot arena shooter, on the existing `shooter-sim`, server,
  client and foundations (D4); their capabilities are extended, not reimplemented. The beta is
  done when real native and browser matches run with real assets, the beta player loop and
  deterministic replay and physics tests. D1.1 still governs scheduling.

## 2. Experience

- **D2.1** (owner, 2026-11-11): First-person arena shooter.
  Superseded by D2.i46.1.
- **D2.2** (owner, 2026-11-11): First playable: online PvP deathmatch on one arena, hosted through
  game-server, with bots filling empty slots. Bots also make it playable and testable alone.
  Online, the bots are superseded by "Names and no bots online" (2026-12-29).
- **D2.3** (owner, 2026-11-11): Fast arena movement: sprint, slide, double jump, jump pads, rocket
  jumping and air control. No aim-down-sights; large health pools.
  Superseded in intent (owner, 2026-11-17; shooter#123): the fast pacing by D2.i123.7, no
  aim-down-sights by D2.i123.8, the universal (double) jump by D2.i123.9; jump pads stay. Shipped
  movement remains D2.3's until those land; precision aim shipped (shooter#132), and rocket
  jumping now needs a launcher a joint can turn down (D2.i123.8).
- **D2.4** (owner, 2026-11-11): Stylized sci-fi look: a clean modular arena (panels, ramps, jump
  pads, glowing trims), energy weapons (energy rifle, rail gun, rockets). No realistic gore.
  Styling superseded by D2.i46.2.
- **D2.5** (owner, 2026-11-11): One of the guns is a **grapple hook**: fire it at arena geometry and
  get pulled or swing toward the hit point. It is a movement tool in the weapon rotation.
- **D2.6** (owner, 2026-11-11): Players also have **melee weapons** alongside the guns.
- **D2.7** (owner, 2026-11-12; answers Q1): Free-for-all deathmatch is the only mode for now.
  Revisit other modes after people have played it live.
  Superseded by D2.i46.3.
- **D2.8** (owner, 2026-11-12; answers Q2): Keep the shipped bots: one beatable skill level
  (0.35 s reactions, wandering aim error, weapon by range, blade up close, no grapple), seeded
  and deterministic.
- **D2.i46.1** (owner, 2026-11-13; supersedes D2.1): Third-person view.
- **D2.i46.2** (owner, 2026-11-13; revises D2.4's styling): Primarily clean, relatively realistic
  futuristic sci-fi with restrained industrial wear, variation driven by hardware; not strongly
  stylized or cartoonish. No biological gore.
- **D2.i46.3** (owner, 2026-11-13; supersedes D2.7): Free-for-all deathmatch stays the base mode;
  team and objective modes are planned. Which mode comes first and in which beta phase is open
  (Q2.i46.1). Bots remain for solo play and empty slots (D2.2, D2.8).
- **D2.i46.4** (owner, 2026-11-13): Fighters are fully mechanical modular robots, genuinely modeled
  and animated, with replaceable body, head, limb, locomotion and weapon modules. No box or block
  placeholder fighters in the beta.
- **D2.i46.5** (owner, 2026-11-13): Combat stays fast and acrobatic (shooting and grappling, D2.3,
  D2.5) with meaningful build trade-offs. Robots are assembled free-form, bounded by engineering
  constraints (weight, power, cooling, attachment compatibility) and by competitive build points
  (values open, Q2.i46.4). Basic weapons and components are available immediately; no unlock
  grind in the beta.
  Assembly rules superseded by D2.i70.1 and D2.i70.2; cooling superseded by D2.i70.4 (no heat or
  cooling in the beta), power by D2.i70.3 (shared energy).
  Fast, acrobatic combat superseded in intent by D2.i123.7 (owner, 2026-11-17; tactical pacing).
- **D2.i46.6** (owner, 2026-11-13): Limbs are targetable and detachable; losing one changes the
  robot's actual abilities and movement in physically believable, authored ways. Robots can be
  repaired during combat (how, Q2.i46.2); respawn restores the configured build. Fully emergent
  physics-based self-balancing is later, not beta.
  Superseded in part by D2.i70.2 (the core is the only kill; itself superseded by D2.i89.1, the
  root chassis is), D2.i70.8 (damage and permanent destruction) and D2.i70.9 (repair).
- **D2.i46.7** (owner, 2026-11-13): After death and before respawning a player may substantially
  reconfigure the robot; while alive, only repairs, not rebuilds.
  Respawn flow refined by D2.i70.11.
- **D2.i46.8** (owner, 2026-11-13): Weapons build on the shipped rifle, rail gun, rockets, shotgun,
  laser, flamethrower, grapple hook and blade, and allow weapon modifications. Full
  weapon-from-parts engineering is later, not beta.
  Since shooter#92 (owner request, 2026-11-14) a build is its arsenal: a fighter spawns holding
  its build's first weapon and holds, fires and swings only the weapons the build mounts and still
  has; the host refuses a switch to any other. The mouse wheel and Q/E cycle those weapons in the
  fixed rotation order; the blade stays on its own key unless it is the last weapon. No named
  loadout mounts the laser or the flamethrower yet, so until the builder (shooter#57) only the
  tests' over-budget armory build fires them.
  Since shooter#96 (owner, 2026-11-14) a fifth named loadout, `pyro`, mounts the laser (with a
  long barrel) and the flamethrower beside the blade and the grapple, so every weapon stays
  playable until the builder. A fighter spawns holding its build's first weapon in the rotation
  that is not the grapple; the grapple, then the blade, only when it carries nothing else.
  Since shooter#57 the builder mounts any weapon on any build (D2.i70.11).
  The cycle-only arsenal is superseded in intent by D2.i123.5 (owner, 2026-11-17): direct and
  grouped concurrent fire, the cycle an optional convenience; shipped with shooter#127 (see
  D2.i123.5): the cycle picks only what the primary trigger fires.
- **D2.i46.9** (owner, 2026-11-13): Some powerful weapon and movement modules spawn as pickups at
  contested arena points. Any robot can use them, with no compatibility gate; a build may exploit
  one better (for example grapple plus a sniper position). Their lifetime is open (Q2.i46.3).
  Since 2026-12-28 (owner) each pad draws from a catalogue: see **Pickup catalogue**.
- **D2.i46.10** (owner, 2026-11-13): The beta has more than one locomotion configuration (for
  example legs and wheels or tracks). Exotic machines (quadruped, hovering, spider) are later.
  Superseded by D2.i70.6 (four-leg robo-dogs are beta builds).
- **D2.i46.11** (owner, 2026-11-13): Three initial arenas, small, medium and large, with some
  destructible cover, doors and machinery around a stable core topology. Maps differ in combat
  opportunities and player capacity (layouts open, Q2.i46.5).
- **D2.i46.12** (owner, 2026-11-13): About 12 player slots by default, scalable by map and mode.
  Not a commitment to a 32-player beta or to a global maximum.
- **D2.i46.13** (owner, 2026-11-13): No story in the beta. Cosmetic unlocks, elaborate salvage from
  defeated robots, extensive arena destruction and advanced progression are post-beta.
  Live battlefield salvage superseded by D2.i184.1.

The D2.i70 entries reconcile the owner's detailed robot construction and combat record of
2026-11-13 (choices 01–29; shooter#70, tracker shooter#45) and the owner's 2026-11-14 follow-ups
on shooter#57 and shooter#61. They are the one intended beta contract; D2.i70.12 says what ships
today and which issue migrates it. Each capability has one owning issue (D5.i70.1).

- **D2.i70.1** (owner, 2026-11-13; shooter#70; supersedes D2.i46.5's assembly rules, answers
  Q2.i46.4's attachment rules): Robots are assembled free-form on universal mounts: a socket grid
  of 20 cm surface cells (a 20 × 40 × 80 cm chassis exposes 28 face sockets). Parts are oriented
  freely in three dimensions, with optional snaps and exact angles, and attach to a socket on any
  compatible component; a larger part occupies one parent socket and reserves its neighbouring
  footprint without becoming multiply attached. The assembly is a single-parent, acyclic component
  tree; cuboid chassis sections in several predetermined sizes and beams extend it. Ordinary
  attachments are rigid; only joint components move. A build is bounded by a build-point cap and a
  separate technical part-count ceiling. Only objective rules invalidate a build: attachment,
  connectivity, physical occupancy, core count (D2.i70.2) and the budgets. Stationary,
  asymmetrical, sideways-driving, grappling-only or otherwise unconventional robots are valid; no
  build is rejected, warned about or corrected for lacking standard locomotion. Owner: shooter#71.
  The core count is gone with the core (D2.i89.1). Since shooter#125 the validator no longer
  refuses a weapon mounted twice: each copy is an instance addressed by its part (own mount, mod,
  health, refire and muzzle; wire 23, replay format 16), still fired one at a time (shooter#127).
  Since shooter#126 mount rails (20 × 40 and 20 × 80 cm, a row of hardpoints on top) and an
  adapter (a 20 cm cube with five sockets) are catalog parts beside the beams, extending the tree
  through the same validator, placement, damage and detachment (no wire or replay change).
  Since shooter#124 a turned part is seated on its parent's face: it turns about the centre of
  its first cell and rests its lowest corner on the face (a pitched or rolled part no longer
  sinks into its parent), and its footprint is the cells of the face its turned cuboid lies
  over (its shadow, a 10 mm margin), so a part pitched a quarter reserves the cells it lies
  across. Parts turned only about the normal by quarter turns stand and reserve as before
  (every named loadout and fixture); the same bytes now mean other rules for other turns
  (wire 30, replay format 23).
- **D2.i70.2** (owner, 2026-11-13; shooter#70): Every robot has exactly one control core, on an
  exterior socket of the player's choice. Armor may cover it (penetration exists, D2.i70.8); there
  is no exposed-face check. Destroying the core, and only that, eliminates the robot: losing
  weapons, wheels, legs or batteries can incapacitate it but not kill it, and an immobile robot
  whose core survives stays alive. Placement and validation: shooter#71; the kill condition:
  shooter#56.
  Superseded by D2.i89.1: there is no control core; the root chassis is the vital part.
- **D2.i70.3** (owner, 2026-11-13; shooter#70; supersedes D2.i46.5's power constraint): The core
  holds a baseline energy capacity and regenerates it continuously. Optional battery modules add
  stored energy only, and have mass, build-point cost and component health. Every connected part
  draws from one shared pool: no wiring graph, special power sockets or separate circuits. Weapon
  activations, continuous motors and repairs (D2.i70.9) request energy, granted deterministically
  first come, first served; once the pool is empty later requests fail or stop until regeneration
  refills it. No automatic equalisation and no player-set priorities in the beta. A destroyed
  battery loses its charge and capacity and sets off a small local explosion that damages nearby
  components through the ordinary component damage (D2.i70.8), with no chain-reaction mechanic.
  Batteries raising the maximum output, and arena charging stations, are later. Strong pickup
  modules also pay from this pool (owner, 2026-11-14, shooter#62). Owner: shooter#72.
  Since shooter#72's first half (split approved by the owner, 2026-11-14) the pool ships
  (`shooter_sim::energy`): the core's capacity and regeneration, batteries adding stored capacity,
  weapon activations and the pickup boosts paying first come, first served (Q2.i70.4), host-owned,
  in snapshots, predicted and replayed. Its second half, a destroyed battery losing its charge
  and capacity and its local blast, needed per-part damage and ships with it: since shooter#56 a
  lost battery (destroyed, or carried off with a destroyed part it hung from) takes its capacity
  and its share of the charge once, and a destroyed one sets off a small blast through the
  ordinary part damage (a battery it destroys blasts in turn, once each; no chain-reaction
  subsystem). Since shooter#73's first half, motors draw from the pool too: a flat cost each commanded tick, in part-ID order
  (provisional).
  Superseded in part by D2.i89.1: the root chassis, not a core, holds the baseline capacity and
  regenerates it; batteries are unchanged.
  Superseded in intent (owner, 2026-11-17; shooter#123): passive regeneration by D2.i123.1
  (component-driven generation), motor and action costs by D2.i123.2, the single electrical pool
  by D2.i123.3 (electric, combustion and hybrid powertrains), the empty pool's effect by
  D2.i123.4, and the charging stations being later by D2.i123.6. Shipped as above until
  shooter#128 to shooter#130 land.
  Since shooter#128 the pool is migrated in place (`shooter_sim::energy`): the root chassis
  stores its 100 and no longer regenerates; fuel tanks store fuel and generators burn it into
  bounded electricity (D2.i123.1); motors pay by work and load and ask first in the tick
  (D2.i123.2); a refused request stops only its consumer (D2.i123.4). Batteries and the battery
  blast are unchanged.
- **D2.i70.4** (owner, 2026-11-13; shooter#70; supersedes D2.i46.5's cooling constraint): The beta
  has no heat or cooling mechanic: weapons and parts are limited by energy (D2.i70.3) and
  cooldowns, not heat accumulation or cooling modules. The heat and cooling that ship today stay
  until an explicit migration replaces them (D2.i70.12, shooter#72).
  Migrated by shooter#72: the schema has no heat, cooling, power or draw left, the heat sink mod
  is removed (its code retired) and replaced by the efficiency coil, and the other mods trade
  energy a shot instead of heat (Q2.i46.4).
- **D2.i70.5** (owner, 2026-11-13; shooter#70): Robots move mechanically. Rigidly joined parts form
  one compound rigid body with per-part hitboxes and health; movable joints create separate
  articulated bodies. Mass at its actual mounting position sets the centre of mass, rotational
  inertia and stability. Hinge servos turn about one local axis toward an angle within limits;
  continuous rotary motors turn either way with finite torque, angular speed and energy cost, and
  stall under heavy load. A two-axis turret is an assembly of joints, not a separate physics model.
  A part's mounted orientation is authoritative (a wheel mounted sideways drives sideways, a
  mismatched drive spins, asymmetry tips); nothing auto-corrects direction. A beta leg is one
  self-contained module with simple movement controls; biped and quadruped gait presets are
  suggested from the attached legs and can be overridden, and they command physical movement
  without teleporting or guaranteeing stability. No structural stress or fatigue, full
  configurable joint solver or multipart leg construction in the beta. Owner: shooter#73.
  Since shooter#73's first half the mechanics ship in `shooter_sim::mechanics` on
  physics-engine's compound bodies and revolute motors (`shooter_sim::physics::articulated`): every valid build becomes compound bodies on hinge, rotor,
  wheel, track and leg joints (a leg is one module: hip and knee servos and a flat foot), driven
  by per-actuator commands with stall detection, the biped and quadruped presets, per-part poses
  and hits, and an exactly restorable state.
  Since shooter#73's match integration every living fighter is its mechanical robot (no capsule),
  keyed by slot, with the simplest mapping of the shipped controls until the bindings
  (shooter#74): a movement drive sets the whole robot's velocity from the D2.3 movement rules and
  keeps it upright facing the aim, its legs stride and wheels roll along, its bodies slide
  frictionless (the drive carries them) and its legs bend within the gaits' range; a lost part
  leaves the bodies; snapshots, prediction and replays carry the exact state. The drive is a
  chassis force D2.i70.7 rules out for bindings; it stands until shooter#74 replaces it (since
  shooter#74 the actuators take the person's control layout instead of the drive's fixed
  mapping, and the drive stands pending Q2.i74.1). Both
  clients draw every part where those bodies are (the legs' hip and knee, the wheels' and tracks'
  roll and the joints' turn included; shooter#54), not from the kit's leg clips.
  Since shooter#58 (D2.i74.1) the drive carries only robots with a connected leg: a robot on
  wheels or tracks alone moves on its own actuators, with its own friction.
  Since shooter#73's dummies and A/B pass the robots' world holds every standing target dummy as a
  fixed box where its body stands (rebuilt exactly when one goes down, comes back or walks), so
  robots stop against dummies instead of passing through; and a jump pad throws a grounded robot
  rising slower than 0.6 m/s (a walking robot's gait bob), not only one not rising at all.
- **D2.i70.6** (owner, 2026-11-13; shooter#70; supersedes D2.i46.10): Valid beta builds include
  humanoids and other bipeds, four-leg robo-dogs on built-in quadruped walking presets, wheels and
  tracks, stationary platforms and grappling-only machines, all from the same part types and rules.
  Multipart user-assembled legs, sophisticated self-balancing, spider gaits and hovering are later.
  Owner of the locomotion set: shooter#58, on the mechanics of D2.i70.5 (shooter#73).
- **D2.i70.7** (owner, 2026-11-13; shooter#70): Players drive their robot through one active control
  layout of direct bindings: keys, mouse axes and buttons bound to individual actuators or weapons,
  or to action groups of several parts, each binding with its own direction inversion,
  strength or sensitivity, and hold or toggle. Mouse input steers by relative movement or by cursor
  offset, chosen per binding; two joint axes can aim a turret. Presets are editable mappings onto
  the same commands, and inputs never apply fake chassis forces. No programmable or timed
  automation, conditional scripts, automatic attacks, combo planners or automatic correction of
  unusual builds; manually switchable control modes are later. Owner: shooter#74.
  Since shooter#74 the layouts ship (`shooter_sim::bindings`), with the simplest options for
  what was open: at most 24 bindings and 8 parts a group; keys by their W3C codes (48 of them),
  mouse buttons 0 to 4, the mouse's horizontal and vertical movement; a binding gives a stride
  (legs only), a rate (full scale the motor's top rate) or an angle (full scale a quarter turn);
  a part takes the kind of the first binding naming it and the clamped sum of that kind; a key's
  strength is percent of full scale, a mouse axis's its sensitivity (relative: thousandths a
  count; offset: a tenth of that, the offset clamped to full scale); the layout includes the
  legs' gait choice. Presets are suggested from the build (W/S stride the legs or roll each
  wheel and track the way its axle rolls it ahead, A/D differentially; mouse offset to every
  rotor and hinge) and edited like any layout in the builder's controls panel (K); a layout the
  person has not edited follows the build's preset, an edited one keeps its bindings and loses
  only targets the build no longer has. The client resolves its layout each tick and sends the
  per-actuator commands in its input (wire 22, replay format 15), not the layout: the host
  keeps only the commands the robot's connected actuators take (`Motors::controls`; a stride
  for a wheel, or a command for a part that is no actuator, is ignored, and an input past the
  bounds is malformed) and rests every other actuator (a leg standing, a wheel braked, a joint
  centred), so a tampered input moves nothing some layout could not; the layout itself is
  checked against the build (`Bindings::check`) where it is edited and bounded where it is
  decoded (`wire::decode_bindings`). Bots resolve their build's preset from their movement
  keys. The layout lives for the session. **Not yet**: the bindings do not carry the robot. The
  interim movement drive (D2.i70.5) still moves every robot by the D2.3 rules from the
  movement keys; the same keys stride its legs and roll its wheels through the preset, which
  under the drive (frictionless bodies) shows rather than moves, while the joints answer the
  layout alone. Removing the drive is Q2.i74.1.
  Since shooter#58 (D2.i74.1) the bindings carry a robot on wheels or tracks alone: its layout's
  commands roll and turn it and nothing else does; robots with a connected leg stay under the
  drive.
- **D2.i70.8** (owner, 2026-11-13; shooter#70; refines D2.i46.6): Armor is individual plates with
  real hitboxes, and penetration is weapon-specific, so a hit may reach components behind a plate.
  A part works fully until its health reaches zero (no gradual degradation); at zero it is
  destroyed and detached for the rest of that life, and the branch below it in the component tree
  disconnects. Destroyed parts never come back mid-life; respawn restores the configured build.
  Owner: shooter#56.
  Since shooter#56 this ships (`shooter_sim::damage`): every part has health, the host resolves
  hitscan, pellet, rocket, splash, blade and flame strikes onto the parts placed at the fighter's
  (rewound) centre and facing, each part at most once a strike; plates are boxes like the rest
  and a penetrating weapon passes a share of the damage to the part behind. Lost means no longer
  connected to the core through the tree (the core is a leaf: when one of its ancestors is
  destroyed, it is the rest that falls away). A lost weapon part does not fire, and a robot with
  no connected locomotion part does not walk; how surviving legs and wheels move it waits on the
  mechanical robots in the match (shooter#73's second half). The core's destruction is the kill
  (D2.i70.2), replacing fighter health. Snapshots, prediction and replays carry the part
  healths. Field repair is shooter#61, collision damage and physical debris shooter#75.
  Since shooter#89 (D2.i89.1) lost means no longer connected to the root chassis: a destroyed
  part takes its subtree with it, and the root chassis' destruction is the kill.
  Since shooter#73's match integration the parts are placed where the robot's bodies carry them,
  and a lost part leaves the bodies: lost legs no longer hold the robot up, and it walks at the
  share of its locomotion still connected.
- **D2.i70.9** (owner, 2026-11-13 and 2026-11-14; shooter#61; answers Q2.i46.2): Repair is done by
  physically mounted repair modules (mass, health, build points) that the player activates
  manually. A module restores, over time and for energy from the shared pool (D2.i70.3), a
  player-selected component that is damaged but still above zero health and still connected,
  within a limited physical radius around the module's mounting position, so placement and
  coverage matter (2026-11-14, B). Repairs may run while the robot moves and fires; they compete
  with motors and weapons for the same energy (2026-11-14, A). No passive regeneration,
  reconstruction of destroyed parts, salvage from opponents or build change while alive. Owner:
  shooter#61.
  A hit on the component being repaired, or on the module repairing it, pauses the repair for a
  bounded time, keeping its progress, and it resumes by itself if still eligible; hits elsewhere
  do not pause it (2026-11-14, B). The player picks the part from a quick-selection menu of the
  eligible parts in reach of a working module, highlighted on the robot, while the match keeps
  running; the host validates the part and module (2026-11-14, B).
  Since shooter#61 it ships (`shooter_sim::repair`): the repair module (`robot.repair-module`, a
  one-cell part, 12 kg, 8 points, 40 health; drawn as the robot kit's sensor until the kit has a
  model, asset-tooling#742) and the `mechanic` loadout carrying one. The client sends a one-shot
  order (start a part, or stop) through the input-bindings path (R, the wheel or Q/E in the menu);
  the host refuses a part not eligible now. The first module by part ID that reaches the part
  does the work; a module does not repair itself. Reach is measured from the module's centre to
  the part's box where the robot's bodies carry them each tick. Snapshots carry each fighter's
  repair (part, module, progress, pause) and its repairable parts; the client predicts its own;
  bots do not repair. Tuning is provisional (Q2.i70.3).
- **D2.i70.10** (owner, 2026-11-13; shooter#70; its collision damage superseded by D2.i251.1,
  its debris stays): High-energy collisions between robots or objects,
  and high falls, damage the components actually hit, from relative impact speed, effective mass or
  impulse and contact geometry, under the same health and detachment rules as weapon hits
  (D2.i70.8). Ordinary walking, driving, small bumps and resting contact do no damage. Large
  detached pieces stay briefly physical and collidable; small shards are visual only; debris is
  retired deterministically by a bounded lifetime, sleep or budget policy. Persistent wreckage, full
  fracturing, stress and fatigue are later. Owner: shooter#75.
  Since shooter#75 this ships, with the simplest options for what was open (`shooter_sim::impact`,
  `shooter_sim::mechanics`): physics-engine reports contact starts, not impulses
  (moritzbrantner/physics-engine#575), so a robot's impact is measured as a whole: the change one
  step gave its centre of mass's velocity beyond gravity's share and beyond what only takes back
  its own movement drive's setting that tick (walking, driving or leaning into something), which
  carries the relative speed and both sides' masses. Above the threshold it strikes the part
  reaching furthest toward what was hit (ties by part ID, so not by contact order) through the
  weapons' ray resolution with no penetration (a plate there takes it all); nobody is the
  attacker, so a collision kill costs a frag like a fall. A destroyed part shatters (cosmetic); a
  part carried away whole when its parent breaks is large debris at or above a mass threshold,
  one box body per part, colliding with the arena, robots and other debris (shots pass it: strikes
  meet part boxes, not bodies), retired by lifetime, rest, its robot's respawn or the budget
  (oldest first), always at the start of a tick; snapshots (wire 20), the prediction and replays
  carry it exactly, and clients draw those parts where it is. A robot's death leaves no debris
  (a dead robot leaves the world whole, as before). Defaults under Q2.i70.5 and Q2.i70.6.
- **D2.i70.11** (owner, 2026-11-13 and 2026-11-14; shooter#57; refines D2.i46.7): The builder is a
  simplified blueprint workbench, not an elaborate 3D garage: a draggable part catalogue, a central
  blueprint surface with the rotatable chassis, its sockets, placement footprints and the real part
  geometry, a component inspector, and the budget, energy, control and validation status (no heat
  meter). A testing chamber is later. After death the robot respawns automatically with its last
  valid build after the normal countdown unless the player chooses Edit Robot; the builder then
  suspends respawn, with no time limit, until the player presses Ready with a host-accepted build
  (2026-11-14, A). Owner: shooter#57.
  Ships since shooter#57 (`shooter_client::builder`), with the simplest options for what was
  open (the gestures and the plumbing, the owner's to revisit): both clients open on the builder
  before the match (since shooter#154, D2.i154.1, only a directly started match; the menu opens
  it as the Robot Workshop), nothing playing and online nothing connecting until Ready; a robot
  that has applied no input since its person joined is still being set up, so a build configured then
  applies at once (`Session::configure`), every later one at the next spawn. Parts are dragged
  from the catalogue onto a socket, or clicked and then placed on sockets; R, T and F turn a part
  an eighth of a turn about its socket's axes (Shift back, Ctrl about a degree), M cycles a
  weapon's mods, X/Delete removes a part with its subtree (never the root chassis; a new frame
  starts from a chassis), right drag turns the view. The bench checks every edit through
  `Catalog::validate` with the build-point ceiling lifted, refusing structural breaks with the
  rule's reason and showing the beta catalog's verdict; Ready takes only a valid build. Edit
  Robot is B while dead, carried as an input flag (`Intent::edit`, wire 15) that holds the dead
  robot out of its respawn and out of a round's start; the builder closes when a snapshot shows
  the readied build configured, and a person whose inputs stop (a lost connection) lets go of it
  after the input hold. Not yet: typed exact angles. Since shooter#74 the builder's controls
  panel edits the control layout (D2.i70.7) and Ready sends it with the build.
  Since shooter#124 (reliable snapping and turning; the rotation's presentation stays the owner's
  open question, so no gizmo, only keys, buttons and a key hint): the socket under the pointer is
  the cell a ray from the camera meets on the first part box (hidden sockets are neither lit nor
  taken; off any socket face, the nearest lit socket snaps), a placement is previewed valid or
  not (the simulation's footprint, `Catalog::footprint`, and placement, `mechanics::placement_of`;
  refused in red with the part in the way and the reason) and a click commits the previewed
  build. The keys turn the part in hand first, else the selected part, by a quarter turn by
  default (G steps to an eighth and about a degree; Shift back, Ctrl a degree), Z / Y undo and
  redo every edit to the exact build, Escape cancels a drag and a refused drop keeps the part in
  hand; none of these keys fires while the controls panel waits for a binding's key.
- **D2.i70.12** (owner, 2026-11-13; shooter#70): What ships today is the baseline, not the beta
  contract: `shooter_sim::robot` (shooter#47) with its anatomical torso, head, arm and locomotion
  sockets, hand and shoulder hardpoints, named loadouts and its mass, power, heat and cooling
  budgets, and the weapon mods (shooter#51), including the heat sink and the heat the other mods
  add; the defaults are recorded under Q2.i46.4 and described in the README. They stay truthful
  until replaced, and replacing them is an explicit migration of the one schema, never a second
  assembly system beside it: shooter#71 migrates the assembly, the named loadouts and the mods'
  mounting; shooter#72 removes heat and cooling and rebalances the heat-related mods.
  Since shooter#71 the assembly ships as D2.i70.1 and D2.i70.2 describe (the socket-grid component
  tree, one core, the build points and part ceiling), replacing the anatomical sockets and
  hardpoints in place; the named loadouts are humanoid component trees with their mods on their
  weapon parts. The legs' load budget is gone (D2.i70.1 rejects no build for its locomotion).
  Since shooter#72 the power, heat and cooling budgets are gone too, replaced by the shared energy
  pool (D2.i70.3, D2.i70.4); the heat sink became the efficiency coil and the heavy loadout carries
  a battery.
  Since shooter#89 there is no core (D2.i89.1).
  Since shooter#91 (owner, 2026-11-14) the named loadouts carry no arm beams: a sensor on top,
  two legs underneath and every weapon, with its mod, on the root chassis' front facing the aim.
  Each costs the two long beams' 6 build points less (standard 69, skirmisher 84, heavy 99,
  marksman 99; the 110 cap is unchanged); the beams stay in the catalog.

The D2.i89 entry records the owner's decision of 2026-11-14 on shooter#89.

- **D2.i89.1** (owner, 2026-11-14; shooter#89; supersedes D2.i70.2 and the core's role in
  D2.i70.3): The chassis is the most important part of a robot; there is no separate control core.
  The root chassis (the tree's root part, always a chassis) is the robot's vital part: its
  destruction is the only kill (falling out of the arena still kills). Other chassis sections are
  ordinary structure, and destroying any non-root part still disconnects its subtree. No mandatory
  core, no exterior-socket rule and no core count; builds naming the retired core are rejected
  (its code is retired, not reused). The shared pool's baseline capacity and regeneration come
  from the root chassis; batteries still add storage. Armor may cover the root chassis;
  penetration as before.
  Ships since shooter#89: `robot.core` (code 30) is gone from the catalog; the root chassis holds
  the core's former 100 energy and 24 a second; connectivity counts from the root chassis; bots
  aim at it; the HUD shows its health. The chassis healths were raised so front kills take as
  long as before (Q2.i70.1), and the build points fell by the core's 10 so every build keeps its
  headroom. The pinned robot kit still ships a `robot.core` model, which the client skips by name
  until a kit release drops it.
  The root chassis' regeneration is superseded in intent by D2.i123.1 (owner, 2026-11-17;
  component-driven recovery, shooter#128); the root chassis as the vital part stands. Since
  shooter#128 it stores its 100 and regenerates nothing.

- **D2.i102.1** (owner, 2026-11-16; shooter#102, option B): **Camera-targeted, muzzle-authoritative shots.** The third-person camera establishes the intended aim point, but a damaging ranged weapon's actual hit ray or projectile originates at its mounted, connected weapon muzzle and travels toward that point. Geometry between the muzzle and the aim point blocks or intercepts the shot even if the camera sees the target: camera peeking does not enable shooting through cover. The authoritative origin and intersection are simulation/host rules shared with native and WebGPU prediction, reticle and visual effects; the client renderer may not supply independent combat truth. Preserve the existing weapon damage, energy, part-loss, lag-compensation and replay contracts, reconciling muzzle transforms with the real weapon/robot kit and articulation. This applies to mounted damaging ranged weapons, with the grapple's separate movement/rope contract reconciled rather than silently changed. **Shipped (shooter#102):** `shooter_sim::aim` owns the camera rig (behind and over the right shoulder of the eye, pulled in front of walls at once), the camera's centre ray from level with the eye picks the target (lag-compensated among the fighters), and the rifle, rail gun, rockets, shotgun pellets, laser and flame leave the held weapon part's muzzle (the pinned weapons kit's muzzle anchor, the long barrel's, as a checked-in table the client's robot tests hold against the kit; the rocket pod's launches alternate between its two tubes, the simulation choosing and saying which, its snapshots carrying each launcher's next tube, wire 28 and replay format 21) toward it; a muzzle pushed into a wall fires from its near face, and a target not ahead of the muzzle is shot along the aim (since shooter#132, D2.i123.8: a gun flies toward the target only within its 10° convergence cone about its mount, else along the mount). Bots aim their reticle the same way. The clients draw the reticle on the target and a red blocked marker where the muzzle's shot stops short, draw flashes, beams and pellets from the simulation's muzzle (the rocket pod's kick and muzzle on the tube it fired), and online prediction aims every ranged shot (hitscan beams, rockets, shotgun blasts and flame) again among the other fighters as drawn through the same functions (`Session::predicted_shots`), reconciling the next tubes with the host's. The grapple's hook leaves its module's muzzle (shooter#104); the blade keeps leaving the eye. Native and browser (WebGPU) captures of the staged cover shot (the profile run's `cover` scene: the rifle's shots stopping on arena cover short of the reticle on the assembly works and the proving cell) are in `docs/captures/102/`. Draft PR #84 remains its previously defined battery/laser-visual change, without this gameplay redesign unless separately integrated.


- **D2.i104.1** (owner, 2026-11-16; shooter#104; answers Q4's movement and
  target choices, option A): A grapple attached to **arena geometry** supports
  **momentum-based swinging and active pulling/reeling toward its anchor at the
  same time**. It does not latch onto another fighter in the first robot beta.
  The shipped 30 m reach and 0.75 s between hooks are provisional balance
  defaults, not fixed owner-approved values. Preserve deterministic host-owned
  anchor, rope, release and prediction semantics; implementation verification
  for the new mounted-module path remains in #104.

- **D2.i104.2** (owner, 2026-11-16; shooter#104; supersedes D2.5's
  gun-in-rotation classification and only the grapple-as-weapon aspect of
  D2.i46.8): The grappling hook is an **optional socket-mounted robot module**,
  not a standard gun in the weapon rotation or a mandatory movement ability.
  It occupies a legitimate free-form component attachment, spends build points
  and shared energy, and responds to its **own configurable control binding**.
  A robot without an operational mounted grapple cannot use the action; loss,
  detachment or disconnection disables it through the same authoritative part
  rules as other components. Reuse #71's component graph, #57's builder, #74's
  bindings and the existing grapple mechanics. Exact cost, attachment variants,
  use interval and reach remain implementation tuning, not new product policy.
  The legacy gun remains current shipped behavior until #104 migrates both
  clients and the host, with replay, prediction and live visual acceptance.
  **Shipped (shooter#104):** the grapple is no longer in the weapon rotation
  (the wheel, Q/E and the 1 to 6 keys cycle and pick the guns; no robot
  spawns holding or switches to it). The catalog's `weapon.grapple-hook` part
  (the weapons kit's model, 10 kg, 10 build points) is the module on any free
  socket; every named loadout keeps one. Its own key (the right mouse button
  or F, `robot.grapple`; an input flag, wire 21, replay format 14) works
  whatever gun is held: the host hooks only for a robot whose module is
  intact and connected, paying 10 energy from the shared pool with its own
  0.75 s interval, and the hook leaves the module's muzzle toward the
  camera's target (D2.i102.1) onto arena geometry within 30 m. The existing
  rope (reel and swing at once, tied at the eye, a velocity rule through the
  mechanical robot's drive) is unchanged; letting go, losing the module or
  its connection, or dying ends it. Bots grapple loose weapons only (2026-12-28). The map routes'
  grapple scenarios use the module's key. Native HUD capture only; no hooked
  gameplay capture on either client yet.
  **Moved (shooter#132):** the right mouse button is precision aim's now (D2.i123.8); the
  grapple's key is F alone, rebindable like every action.
  **Completed (shooter#104):** the rope is tied at the module, not the eye: the module's
  muzzle where the simulation carries it (`Fighter::rope_tie`) measures the rope's length and
  pull in host, prediction and replay alike, and the clients draw the cable from it. Snapshots
  carry the ticks before the module may hook again (wire 29, replay format 22), so a predicting
  client refuses and grants rapid hooks as the host does. Hosted-latency tests play a person
  through delayed inputs and snapshots (hook, reel, release, swing, late inputs, rapid taps, the
  module shot off mid-swing) with the online client's prediction, which agrees with the host
  (the hook set or not and where, motion and energy exactly, the robot and rope to 2.5 mm: the
  articulated world's restore is not bit for bit through contacts, so an anchor or rope can come
  out a subunit apart and the client corrects by nothing visible), and replay the host's ticks
  exactly. Native and browser (WebGPU) captures of a hooked pull up the assembly works' crane
  tower (the profile run's `swing` scene) are in `docs/captures/104/`. The proving cell's and
  the drydock's grapple routes aim a little higher for the module's rope (both backends land).

- **D2.i45.1** (owner, 2026-11-16; shooter#45; answers Q3, option A):
  The **energy blade is the only quick-melee weapon for the first modular-robot
  beta**. It remains a mounted, functional part of the robot's build, available
  by its own quick-melee binding (V or mouse back by default) while a gun is
  selected, rather than joining the ordinary gun rotation; retain the shipped
  last-weapon selection fallback where it applies (D2.i46.8). No separate
  heavy hammer or additional melee roster is a beta prerequisite. Reconsider
  meaningfully distinct melee modules after actual native/browser match
  playtesting, with any new part and art owned by their existing respective
  repositories (D5.i46.1). Existing blade reach, damage, timing and shove
  values remain provisional balancing, not separately approved numeric policy.

- **D2.i55.1** (owner, 2026-11-16; shooter#55, option B): The
  first large **spaceship shipyard/drydock arena has two docked spacecraft**
  flanking a **central industrial corridor**, rather than one central ship
  or many scattered hull islands. Their contrasting exterior structures and
  surrounding dock machinery form distinct long-range and close-range routes.
  Selected exterior hull sections on the ships are physically walkable and
  grappleable, with credible access from ground lanes and dock gantries;
  ramps/flanks, intermittent cover and counter-sightlines must prevent either
  elevated hull from becoming an uncontestable sniper perch. Preserve viable
  routes for different robot locomotion builds, safe spawns and meaningful
  multi-robot combat across the dock. **No ship interiors** in this beta;
  author both ships through the already approved reusable arena kit and any
  minimal reusable hull surfaces it needs (D2.i46.11, D5.i46.1), with no
  separate spaceship asset pipeline. Exact dimensions, named landmarks,
  spawn count, arena capacity, hull surface extent and route geometry remain
  layout and balance work for #55, validated in native and browser playtests.


- **D2.i55.2** (owner, 2026-11-17; shooter#55, option C): The two-ship
  drydock arena uses **hybrid symmetry**. Keep the competitive skeleton
  broadly balanced: comparable safe-spawn protection, access to contested
  pickups and repair anchors, ground-to-hull routes, flanking opportunities
  and ways to challenge elevated firing positions from either side. Give
  the **two spacecraft distinct silhouettes, industrial details, gantries,
  cover shapes and local route geometry**, rather than mirroring one ship
  exactly onto the other. Balance tactical opportunities and counterplay,
  not individual polygons or identical paths. Verify the result with
  traversal/spawn and bot tests, plus native/browser matches using
  different locomotion, close-range and long-range robot builds. This
  refines D2.i55.1; exact footprints, distances, spawns, slot capacity
  and local landmarks remain design/playtest tuning in #55. Keep the
  existing no-interiors rule, shared arena-kit pipeline and Shooter-owned
  gameplay/collision authority.

The D2.i123 entries record the owner's steering of 2026-11-17 (decisions 1–11; shooter#123,
tracker shooter#45). They are intent, not shipped behaviour: none of their mechanics ships unless
its entry has a shipped note, each names the issue that implements it, and the entries they
supersede stay as written with a pointer here. What ships today is otherwise still described in
the older entries' shipped notes and the README. Numeric balance and the builder's rotation UI stay open (Q2.i123.1, Q2.i123.2), as does
whether resupply locks movement or firing (Q2.i123.3).

- **D2.i123.1** (owner, 2026-11-17; shooter#123, decision 1, C; supersedes the passive
  regeneration of D2.i70.3 and D2.i89.1): Energy recovery comes from installed components
  (generators, solar or other suitable modules); arena recharge (D2.i123.6) is much faster. The
  root chassis stays the vital part (D2.i89.1, unchanged); any baseline capacity it keeps and its
  passive regeneration are reconciled with the #72/#89 pool, not kept as guaranteed free
  recovery. Owner: shooter#128.
  Shipped (shooter#128, `shooter_sim::energy`): the root chassis stores 100 electricity and
  recovers nothing by itself; a generator part burns fuel from the fuel tanks into twice as much
  electricity, at most its burn rate, never more fuel than there is and only into room the
  electricity storage has (a full robot burns nothing; no electricity from nothing). Every named
  loadout and fixture carries a tank on its roof beside the sensor with a generator on it; a
  build without a connected generator, or out of fuel, never recharges until its next life. A
  lost tank takes its fuel (and what hangs from it), a lost generator stops the recharge. Solar
  modules are not built; arena recharge ships since shooter#129 (D2.i123.6). Values provisional
  (Q2.i70.1).
- **D2.i123.2** (owner, 2026-11-17; shooter#123, decision 2, B): Locomotion motors consume
  electricity or fuel according to their powertrain (D2.i123.3), with demand that follows load
  and activity; weapons and abilities spend their own appropriate resources. No idle drain.
  Owner: shooter#128.
  Shipped (shooter#128): every motor is electric (powertrains are shooter#130). In the match a
  robot's locomotion pays for the walk the movement drive carries it on, one request a tick by
  speed (a walk's share of a sprint) and the robot's mass against a rated 200 kg; its joints pay
  for their commands by how hard they drive them (a rate against the top rate, a servo angle off
  centre); outside the match every actuator pays by its command likewise. Standing, braking,
  idle and airborne motors cost nothing. The motors ask first in the tick, then a thruster jump,
  the hook, the swing, the guns and a repair; the generators run after them (Q2.i70.4). Weapons,
  repairs, the grapple and the pickup boosts spend electricity as before.
- **D2.i123.3** (owner, 2026-11-17; shooter#123, decision 3, B): Electric and combustion chassis
  have distinct native strengths; tanks, batteries, generators and converters enable hybrid
  builds. Fuel propulsion needs fuel; electrical weapons on a fuel chassis need electrical
  generation or conversion; a flamethrower on an electric chassis needs a fuel supply. Modular
  construction (D2.i70.1) and one authoritative resource model stay: no free unmodelled
  conversion and no second resource system beside the shared pool's owner. Owner: shooter#130,
  with the resource model in shooter#128. Since shooter#128 a robot has an electricity pool and
  a fuel pool (the one resource model, migrated in place), fuel tanks and fuel-burning
  generators; every consumer still runs on electricity and fuel feeds only the generators.
  Combustion chassis, fuel propulsion and fuel weapons remain shooter#130.
  Shipped (shooter#130, `shooter_sim::energy`, `shooter_sim::robot::Power`): each chassis size
  comes electric or combustion (part codes 1 to 3 and 4 to 6, the same cuboids, mass, points and
  health); the root chassis' power is the robot's. An electric root stores the 100 electricity
  and its locomotion draws electricity. A combustion root stores nothing; its locomotion burns
  fuel through a connected engine (a new part, `robot.engine`: as much fuel as an electric drive
  would draw electricity) and cannot walk without one or without fuel. The flamethrower burns
  fuel on either chassis; every other weapon, the joints, repairs and the thruster jump draw
  electricity. The existing generator is the converter: on a combustion chassis it makes 1
  electricity a fuel, on an electric one 2 (the electric strength: faster recharge; the
  combustion one: its drive runs on the tanks' larger store). Hybrids use the same parts and
  budgets and always validate; the catalog's advisory notices (`Catalog::notices`, the builder's
  supply line) say what a build's powertrain cannot supply. A lost engine, tank, generator or
  battery stops only its dependents (D2.i123.4). The `stoker` loadout is a combustion hybrid;
  the other named loadouts and the bots' stay electric. Values provisional (Q2.i123.2).
- **D2.i123.4** (owner, 2026-11-17; shooter#123, decision 4, A): Depletion stops only the
  components deprived of the resource they need; independent components keep working. No global
  zero-energy death or limp mode. A stranded robot can self-destruct (D2.i123.10). Owner:
  shooter#128.
  Shipped (shooter#128): a refused request stops only its consumer: no shot (no cooldown
  spent), no swing or hook, a walk that does not start (the robot stands, its legs at rest), a
  joint off for the tick, a repair tick without work. Out of fuel the stored electricity still
  walks and fires; out of electricity the generator still burns fuel and restarts them; with
  neither the robot stands, aims and lives. A robot whose tank or generator is shot off fights
  on what it holds and then stands until it dies or, since shooter#131, self-destructs
  (D2.i123.10: stranded, it may still arm it).
- **D2.i123.5** (owner, 2026-11-17; shooter#123, decision 5, B and C; supersedes the
  weapon-cycle-only arsenal of shooter#92 in D2.i46.8): Any mounted weapon may be bound directly
  to a key and optionally included in player-defined firing groups, and groups may fire
  concurrently. No mandatory single active weapon and no timed or conditional attack macros
  (D2.i70.7). The wheel and Q/E cycle (shooter#92) may stay as an optional convenience, not an
  exclusive firing gate. A build may mount several copies of one weapon type within its objective
  constraints, each an instance with its own mount, mod, health and muzzle (shooter#125,
  shipped). Several launchers of one family must not fire in the same instant: a tunable shared weapon-family salvo or rate limit (four rocket
  launchers do not launch four rockets at once) bounds them without forbidding the mounts; its
  cap and interval are open (Q2.i123.2). Owners: shooter#127 (direct and grouped concurrent fire,
  salvo limit), shooter#125 (multiple copies), with the bindings in shooter#74.
  Shipped with shooter#127: a control layout's fire binding names guns by part, one (a direct
  weapon button) or several (a weapon group), keys and mouse buttons held or toggled; groups
  overlap and fire together, and every preset fires all guns on the middle mouse button. The
  left button fires the held copy, the wheel and Q/E stay a convenience, and a switch delays
  nothing. An input carries the guns asked to fire (`shooter_sim::weapons::Triggers`); the host
  grants them first come, first served by part after the hook and the swing, each on its own
  refire, its family's salvo limit and the energy pool, a refusal refusing only that copy. The
  rocket launchers' salvo limit is one launch a tick and 6 ticks between launches (provisional,
  Q2.i123.2); no other family has one. Bots fire every copy of the gun they pick through the
  same requests.
- **D2.i123.6** (owner, 2026-11-17; shooter#123, decision 6, B; supersedes D2.i70.3's arena
  charging stations being later): Arenas carry distinct energy, ammunition and fuel resupply
  stations. Refilling is a deliberate hold-to-interact action that takes time and leaves the robot
  positionally exposed, not passive recharge on a pad. Whether the interaction itself blocks
  movement or firing is open until assessed (Q2.i123.3). The module pickup pads (D2.i46.9) stay a
  separate mechanic. Owner: shooter#129.
  **Shipped (shooter#129, `shooter_sim::resupply`; the simplest options, the owner's to
  revisit):** map data (`Arena::stations`): on each kit-built arena an energy, a fuel and an
  ammunition station in either half as point-symmetric twins, none within 5 m of a spawn point
  (the works: energy by the floor's generators, fuel by the corridor containers, ammunition in the
  floor's cells under the mezzanines' open ends; the proving cell: energy at the galleries' far
  ends, fuel and ammunition either side of the stage's ramps; the drydock: energy on the corridor
  floor, fuel in the outer lanes, ammunition on the dock gantries); none on the greybox maps. It
  shipped as a plate as wide as its reach with a glowing beacon and no collision. Since
  2026-12-29 a charger, a pump or an ammunition rack stands at the edge of a marked pad, solid at
  the owner's request (`resupply::housed`: two fixed pieces each, on the side with room and a wall or
  cover behind; wire 55, replay format 45). A new held binding (`robot.resupply`, X; the touch bar's Resupply), not G,
  which is salvage's press (D2.i184.1). While it is held within a station's reach (4 m square,
  1 m up or down) the host refills a tick at a time (30 electricity or 120 fuel a second, one
  round of each type with a magazine five times a second), never past the connected storage;
  letting go, leaving, death and the round's end stop it. A station serves one robot a tick, the
  nearest holder (then the lowest slot); a robot full or without the storage claims nothing and
  keeps nobody out. Stations are always available (no stock, no cooldown). The ammunition
  station refills shells and rockets (D2.i185.1). Snapshots carry the station serving each
  fighter and for how many ticks (wire 35, replay format 28); the HUD prompts and the serving
  station lights for everyone. Bots resupply when low (2026-12-28). Rates and reach provisional (Q2.i123.2).
  Tests in `tests/resupply.rs`; captures in `docs/captures/129/`.
- **D2.i123.7** (owner, 2026-11-17; shooter#123, decision 7, B; supersedes D2.3's fast movement
  and D2.i46.5's fast, acrobatic combat): Moderately slower movement, acceleration and aerial
  manoeuvring, with more deliberate aiming and weapon handling; controls stay responsive and
  weapons lethal. Baseline measurement and playtests set the numbers: no guessed global slow
  motion and no unapproved time-to-kill target (Q2.i123.2). Owner: shooter#133.
  **Shipped in part (shooter#133, legged pacing, provisional):** on the match's 9.84 m/s²
  (D2.i58.1) a robot carried by the interim drive walks 4.5 m/s (was 7.2, the top of Q2.i58.1's
  legged targets), sprints 6 (was 10.5) and slides from 9 (was 15), losing 6.75 m/s a second
  (was 9); its jump, air jump, air control (capped at the slower wished speed) and the world
  devices are unchanged, so a running jump carries about 40 % less far. Since shooter#133's aim slice the
  drive turns a legged robot to face the aim at most 6 rad/s (was 16): a half turn takes about
  half a second, so its chassis' guns trail a fast camera turn, their own marks showing where
  they point (provisional; precision aim, weapons and bots unchanged). A bot that is stuck
  walking or strafing backs out for 0.75 s (after its hop, on legs) as wheeled ones did.
  Wheels and tracks keep their motors' pace (about 3.5 m/s). **Not yet:** aim and weapon
  handling beyond movement accuracy (D2.i133.1), the native and browser measurements and
  captures. Since D2.i133.2 sprint stays while the slide and the air jump go.
- **D2.i123.8** (owner, 2026-11-17; shooter#123, decision 8, B; supersedes D2.3's no
  aim-down-sights): Holding the right mouse button (rebindable through shooter#74) scopes or zooms
  for precision aim. Controllable turrets and hinges aim physically within their range and
  actuation; fixed guns keep their mount direction. Every shot still leaves its authoritative
  muzzle (D2.i102.1); no fixed gun converges by visual pose alone. Owner: shooter#132.
  Coordination: since shooter#104 (D2.i104.2) the grapple module's key is the right mouse button
  or F; shooter#132 moves precision aim onto the right mouse button by default, so the grapple's
  default binding changes with it (F stays), through shooter#74's layouts. No binding changes
  until shooter#132 lands.
  **Shipped (shooter#132):** *Precision aim* is the input-bindings action `weapon.aim`, the
  right mouse button by default (the grapple keeps F alone): held with the pointer captured, the
  client zooms the view (field of view only: the camera does not move, so the simulation's
  target and every shot are unchanged), slows the mouse and frames the reticle in a scope.
  *Tracking joints:* a control-layout binding may track the aim (`bindings::Output::Track`, keys
  and buttons); every preset tracks with every rotor and hinge on the right mouse button. The
  input carries only a track word per joint (wire 25, replay format 18); the host resolves it
  from its own state into the servo angle that turns the first gun the joint carries toward the
  camera's target about the joint's own axis, clamped to its limits (`aim::track`), and the joint
  moves there at its servo's speed and torque on the pool's energy like any command: a target
  past a hinge's quarter turn holds it at the limit, a joint that has lost its gun holds, a lost
  or unpowered joint aims nothing. *Fixed guns and D2.i102.1:* every gun's shot still leaves its
  muzzle; it flies toward the camera's target only when that lies within a provisional 10° cone
  about the gun's barrel as mounted (its part's own outward axis, turned with every joint that
  carries it), else straight along the barrel; the grapple's hook (not a gun) still turns freely
  toward a target ahead. So a fixed gun on the chassis hits what the robot faces (the movement
  drive turns it to the aim's yaw) but not a target far above, below or beside its mount; up
  close the camera's right-shoulder offset and an off-centre mount can put the target outside the
  cone. Rocket jumps therefore need a launcher a joint can turn down (the scenario's
  `robot::ROCKET_JUMPER`: the launcher on a hinge); the shooting and close ranges turn the robot
  before they fire. *Reticle:* every gun the robot still has marks where its own shot would land
  now (`aim::Shot::lands`): on the target, blocked short of it, or unreachable and where its
  mount sends it, so a weapon group's guns each show theirs. Host, prediction and replay run the
  same functions. Native captures only (`docs/captures/132`); the browser build is compiled, not
  run. Numbers in Q2.i123.2; optics modules that change the zoom are not modelled.
- **D2.i123.9** (owner, 2026-11-17; shooter#123, decision 9, B; supersedes D2.3's universal
  double jump): Operational leg modules suited to it give a robot a natural jump; wheels or tracks
  alone do not. Dedicated jump jets, springs or other jump modules can grant a jump without legs,
  depending on the actual build, mass and energy. Arena jump pads and the grapple (D2.i104.1,
  D2.i104.2) stay as separate world and mobility mechanics. Owner: shooter#58, on the mechanics
  of D2.i70.5. The interim movement drive now allows natural jumping (including its remaining
  air jump) only with a connected leg; wheels and tracks alone cannot jump. Camera yaw no longer
  spins a wheel/track-only chassis; actual differential steering still needs actuator-driven
  movement. This bears on shooter#74's open question on the interim
  drive (Q2.i74.1, proposed with shooter#74): whatever replaces the drive must derive the jump from
  the build's legs or jump modules, not grant it to every robot, and a jump module's thrust is
  the part's own force, not a fake chassis force (D2.i70.7).
  Since shooter#58 (D2.i74.1) a robot on wheels or tracks alone jumps only with the thruster
  module (its jump press does nothing without it); legged robots keep the drive's jump.
- **D2.i133.2** (owner, 2026-12-07; shooter#133; answers Q2.i133.2 with option A; refines
  D2.i123.7 and completes D2.i123.9): Sprint stays; the slide and the air jump go. Sprint costs
  accuracy (D2.i133.1), so it stays a deliberate choice; the slide and the air jump were the fast,
  acrobatic moves D2.i123.7 superseded, and aerial manoeuvring stays with jump modules, the
  grapple and the arena's pads. **Ships since shooter#133:** the interim drive
  (`player::Motion::drive`) has one jump from the ground and no air jump or slide; crouch moves
  nothing; the eye no longer dips. A thruster module still jumps a robot on wheels or tracks alone
  from the air (`Motion::act`). Wire 36. The scripted moves sprint with crouch held, show a second
  jump press in the air doing nothing at a 1.6 m ledge and climb the assembly works' 1 m work
  platforms with a jump each onto the crane tower; a jump onto the works' 1.2 m low cover's lip
  and another off it still clear it.
- **D2.i123.10** (owner, 2026-11-17; shooter#123, decision 10, C): Every robot can trigger a
  self-destruct with a clear warning. Its blast depends on the connected components and the
  volatile resources left (fuel, ammunition, dedicated explosive modules), resolved through the
  existing authoritative damage, respawn and replay systems (D2.i70.8; no separate explosion or
  chain-reaction simulator). Blast damage and balance are open (Q2.i123.2). Owner: shooter#131.
  **Shipped (shooter#131, `shooter_sim::destruct`):** *Arming and cancelling:* an input action
  (`robot.selfDestruct`, Backspace by default, rebindable through the client's action catalog;
  the touch bar's Destruct button) is a press sent once like a repair order: a living robot's
  press while the round is played arms a 3 s host countdown, another press during it cancels it.
  Nothing else is asked: a robot stranded without electricity, fuel or locomotion, or in the air,
  arms and goes off alike. Death cancels it (a robot destroyed during the countdown does not go
  off: the counterplay), and so does the round's end; a dead robot or one between rounds cannot
  arm. Snapshots carry each fighter's countdown, the arm and cancel events and the blast (wire
  31, replay format 24); a predicting client resumes the host's countdown and replays reproduce
  it. *The blast:* when the countdown ends the robot dies at once, its own kill, and blows up at
  its centre with what it still carries: the fuel in its connected tanks and the charge its
  connected batteries hold (their share of the pool; not the root chassis' baseline). A tank or
  battery lost earlier took its contents with it, a battery destroyed earlier already blasted
  (the existing battery blast) and adds nothing, and the robot's own death sets off no battery
  blast, so nothing counts twice; an empty robot only dies. There is no explosive module and no
  ammunition (shooter#129's open question), so fuel and battery charge are the only volatile
  contents. It resolves through the existing part damage: every other living robot's connected
  parts in reach take the linear falloff to their nearest point unless the arena's geometry
  stands between (cover shelters), batteries it destroys blast in turn, damageable placeables in
  reach and dummies in sight take it too; it pushes nothing. Simultaneous self-destructs all go
  off: every robot whose countdown ends dies first, then each blast resolves in slot order.
  *Scoring:* the robot's own death is a suicide (a frag lost, as every self-kill), each robot its
  blast kills a frag for it, so taking one opponent along scores nothing net; respawn and Edit
  Robot between lives are unchanged. Bots never self-destruct. *Telegraph:* everyone sees a red
  warning light pulsing on the robot (faster in the last second) and hears a warning tone where
  it was armed; the owner's HUD shows a red banner with the seconds left, the blast its contents
  would make now and how to cancel; the blast is a fireball as large as its reach with the
  rocket's boom (generated tones until asset-tooling provides sounds). The scripted practice
  match arms, cancels and sets one off (`scenarios::scripted_intent`), so the cross-build hashes
  and replays cover it. Native captures only (`docs/captures/131`: the banner, the warning light,
  the blast); the browser build is compiled, not run. Numbers in Q2.i123.2.
- **D2.i182.1** (owner direction, 2026-12-04; shooter#182; tracks shooter#45, extends D2.i123.10
  rather than duplicating it): No surviving robot is trapped in a useless life. Every robot keeps
  the deliberate self-destruct whatever it lost or never had (mobility, batteries or fuel,
  armament, optional components, resources), discoverable on keyboard, rebindable controls and
  touch with clear countdown and cancel feedback. An optional mountable demolition component
  adds to the existing component-dependent blast while connected, under the normal mass, budget,
  damage, detachment and asset rules; it is never a prerequisite, and losing it never prevents
  exit. Countdown, cover, scoring, death and respawn stay D2.i123.10's; tuning is catalog data
  and provisional. **Shipped (shooter#182):** tests prove a bare chassis, a robot with no
  electricity or fuel, one with both legs destroyed, a wheeled one with nothing to drive its
  wheels and one whose charge was destroyed each self-destruct and respawn as their build. The
  demolition charge (`robot.demolition-charge`, code 38, `Kind::Demolition`, 120 blast) adds its
  blast through `destruct::Charge` only while connected; it does not blow when destroyed. The
  HUD names the bound key (not a fixed one) in the banner and, while a living robot is stranded
  (`destruct::stranded`: no connected locomotion or nothing to drive it), in a hint; on touch it
  names the Destruct button; a pad's Back button is bound too. The charge is drawn as the battery
  at half its length until the kit models it. The hint is not captured natively or in a browser.
- **D2.i183.1** (owner direction, 2026-12-04, decision 2 of 2026-12-05: C; shooter#183; tracks
  shooter#45, #58, #73, #74, #54): The pre-built blueprints are a small set of distinct, armored,
  playable roles on the same catalog and assembly rules as player builds (no privileged bots or
  hidden stats); armor protects through its installed position and hit geometry with the existing
  per-part damage and penetration (#56), no parallel damage model; the dog has a horizontal
  animal-like body on four legs, not a humanoid torso. **Shipped (shooter#183):** the presets are
  `standard` and five roles (`interceptor` on wheels, `bulwark` on tracks, `stalker` on four legs
  under the new flat 80 × 40 × 20 cm chassis, `warden` with a rotor turret and a repair module,
  `brawler`), each with two or three plates and its own power plant, within 118 points, with no
  powertrain notices and valid preset controls; a frontal rail beam strikes each front plate
  first; the former presets stay as fixtures. Seeded bot playtests on the proving cell and the
  assembly works strand none (`the_role_presets_play_without_stranding`); kills are slow.
  The flat chassis is drawn as the small chassis' model laid forward until the kit models it;
  browser captures and a coordinated quadruped gait (#58, #73) are not done.
  **Turret presets (2026-12-27).** Ranger starts new players. The original `standard` stays
  available to scripts and existing saves. All six presets use ordinary rotor and hinge parts.
  The shared budget rises to 150 points to leave room for joints and additional gear. Longer
  arms on walkers kept both barrels inside the convergence cone in the elevated-target test.
- **D2.i184.1** (owner, 2026-12-04, with decision 3 of 2026-12-05 as corrected: C, full
  battlefield reconstruction; shooter#184; tracks shooter#45, #56, #61, #62, #71, #73, #74;
  supersedes D2.i46.13's post-beta salvage and the no-live-reconstruction restriction for live
  battlefield salvage): Intact surviving battlefield components may be recovered and attached
  during a match, and surviving components rearranged, through the same canonical assembly
  validation, stable part identities, physical placement, damage, resource accounting, mechanics
  and authoritative host transactions as every build; the Workshop stays the pre-match
  configuration. No free parts, healing by remounting, duplication or revival of destroyed
  components; socket, connectivity, budget and vital-chassis rules hold. Weapons first as a
  vertical slice, then other functional components and live rearrangement. Interaction mode and
  time, combat interruption, storage access and location limits are open. **Shipped
  (shooter#184, weapons only, `shooter_sim::salvage`):** an intact weapon lost (support or robot
  destroyed) lies as an item (stable ID, health, mod; 30 s, at most 16, cleared at round end); a
  press (`robot.salvage`, G, touch Salvage) claims the nearest item in 1.5 m; it mounts on the
  first free forward-facing socket that keeps the build valid as a new part, else replaces the
  held weapon (which drops), else is refused; contested claims go to the nearest, then the
  lowest slot, once. Instant on the press, during combat; the mount search is the simplest
  deterministic choice pending the open placement UX. Wire 33, replay format 26; tests in
  `tests/salvage.rs`; native captures of the staged `salvage` scene in `docs/captures/184`.
- **D2.i185.1** (owner direction, 2026-12-04; shooter#185; tracks shooter#45, #128, #129, #125,
  #131, #184): Typed physical ammunition only for the weapons that need it (energy weapons keep
  electricity and fuel), obtainable from defeated robots or stations; consumption and capacity
  are catalog data; carried ammunition lives in connected components and drops without
  duplication; a shot consumes its pool once, a denied one none, melee none; counts, depletion
  and nearby pickups shown; stations integrate shooter#129's; no resource framework outside
  `shooter-sim`. **Shipped (shooter#185, `shooter_sim::ammo`):** shells (the shotgun) and rockets
  (the rocket launcher), one round a granted shot beside its energy; magazines on the fed weapons
  and on two new catalog racks (`robot.ammo-rack.rockets`, `robot.ammo-box.shells`, drawn as the
  battery until the kit models them); a lost part takes its share; a dead robot's rounds drop and
  the living in reach take what fits, the nearest first (then the lowest slot); bots skip an empty
  weapon; the HUD chips show the rounds and a full robot is told what lies in reach. Wire 34,
  replay format 27; tests in `tests/ammo.rs`. Stations refill both since shooter#129 (D2.i123.6). Not done:
  bullets (no weapon fires them), a self-destruct contribution, browser captures.
- **D2.i123.11** (owner, 2026-11-17; shooter#123, decision 11, B; extends D2.i70.1): Mount rails,
  adapters and structural extensions are ordinary parts on the universal socket tree that expose
  further sockets and hardpoints, with mass, health, points and detachment like any part; precise
  free three-axis orientation and its mechanical consequences stay. No parallel free-placement
  authority. Owner: shooter#126. The builder must also make socket snapping reliable and part
  rotation effective about all three axes (decided); how the rotation is presented is open
  (Q2.i123.1). Owner: shooter#124, on shooter#57's workbench (D2.i70.11).
- **D2.i74.1** (owner, 2026-11-17; shooter#74, option D; answers Q2.i74.1; owner of the
  behaviour shooter#58, actuator mechanics shooter#73, bindings shooter#74): Minimal physical
  balance assistance in the leg modules plus retuned default loadouts, replacing the interim
  movement drive (D2.i70.5) as the real locomotion becomes viable. A deterministic leg or gait
  controller may keep a robot upright by commanding only the leg module's own joints and
  actuators: no hidden chassis forces, no arbitrary forward thrust and no perfect recovery for
  every unconventional build. Default footprints, mass distribution, motors and movement tuning
  may be retuned as needed; bipeds, quadrupeds, wheels and tracks each move through their actual
  mechanisms, and poor or asymmetric builds may stay hard to control. A robot with only one
  functioning leg may travel by hopping forward, driven by that leg's actuation in response to
  held movement input and subject to contact, orientation, load, power and damage; this grants
  no jump to wheel/track-only robots. The direct-binding, no-unskilled-automation and
  deterministic native, browser, server and replay contracts stay (D2.i70.6, D2.i70.7).
  Component-dependent jumping (D2.i123.9) applies: working legs may jump, wheels and tracks
  alone do not, dedicated jump mechanisms (the thruster module among them) may; arena jump pads
  stay world devices and the grapple a module.
  **Shipped in part (shooter#58):** *Wheels and tracks:* a robot without a connected leg moves
  only on its own actuators in the match: no drive carries or turns it, its bodies keep their
  own friction, W and S roll its wheels and tracks and A and D turn it differentially through
  the preset (D2.i70.7), the camera turns nothing, its locomotion pays by its commands
  (`mechanics::draw`; a refused wheel or track brakes, so depletion stops it), a jump press
  fires the thruster module if it carries one and does nothing otherwise, and the arena's pads
  throw it. Bots on wheels or tracks alone steer their chassis themselves (`bots::steer`:
  turn toward where they go, roll once within 45°, fire their chassis' guns within 10°), and
  scripts can too; a client predicts such a robot and a replay continues it bit for bit
  (`tests/locomotion.rs`). *Ground clearance* (shooter#58's track note), the simplest option: a
  track's road wheels reach 4 units past its cuboid (`mechanics::TRACK_CLEARANCE`), so a track
  mounted level with its hull's bottom holds the hull off flat ground and drives it (the
  clients stand a tracked robot on them; the kit's drawn road wheels are 4 cm smaller). *Drive
  retune*, provisional (Q2.i123.2): a wheel's top rate 20 rad/s (about 3.6 m/s), a track's
  25 rad/s (about 3.5 m/s) and 60 N·m; legs unchanged. *Ramps* (shooter#174): a wheel's motor
  gives 60 N·m too and its tyre grips the arena at 1.0 (Q2.i70.1), so wheels as well as tracks
  climb the arena kit's 1:4 ramps on every kit-built map, on physics-engine; no ramp or chassis force does it. *Steering motors*
  (shooter#170): a joint turning about the robot's vertical that carries a wheel with a level
  axle steers it (`mechanics::Layout::steering_joints`, found from what the joint carries, no
  vehicle class); the preset's A and D hold such servos at 15 % of a quarter turn
  (`bindings::STEER`, provisional) the way that turns the rolling robot (wheels ahead of its
  other axles into the turn, behind them out of it), back to straight on release, and drop the
  differential for its wheels (tracks keep it); the mouse and the precision aim leave them alone,
  W and S roll the wheels, and nothing turns the chassis but the wheels' contacts. Fixed wheels
  and tracks keep the differential. A joint carrying only locomotion turns as a whole, its mass
  on its output and its collider its output flange (half its mass there let the wheel fold at
  the match's gravity). The `steer-car` loadout steers its rear wheels (front ones lead their
  kingpins on this chassis and fold); its bots roll ahead to turn (`bots::steered`); a client
  predicts it and a replay continues it bit for bit. By the works' mezzanine it still does not make the turn onto the bridge,
  and on the drydock it reaches the prow step's level but not the foredeck. **Not yet**: legs. A robot with a
  connected leg stays on the interim movement drive (D2.i70.5, unchanged: walk, sprint, slide,
  its jump and air jump, step-up, facing the aim): the bounded fallback until legs balance and
  walk on their own servos in the match. Measured on physics-engine at the match's 18 m/s²
  without the drive (shooter#58's experiments, kept off `main`): a leg module given an ankle,
  40 × 40 cm feet and a flat-foot gait whose assist sets each foot under the centre of mass and
  catches the robot's speed with the swinging foot keeps four-legged medium-chassis loadouts
  upright walking straight at about 1 m/s; they still topple turning on the spot, backing up,
  leaping and on kerbs, bipeds fall within about a second of walking, and eleven of twelve bots
  fell within 30 s on the yard. So the leg balance assist, the leg jump and the one-leg hop,
  retuned (four-legged) default loadouts and retiring the drive for legs remain shooter#58's.
- **D2.i58.1** (owner, 2026-11-26 and 2026-12-05; shooter#58; answers Q2.i58.1 with option A,
  refined by the hybrid direction): One match gravity of 9.81 m/s² replaces 18 m/s², a
  development baseline and not a balance approval; the provisional movement targets and the
  gate before the interim drive retires for legs are in shooter#58's Q2.i58.1 answer. Since
  2026-12-05 mobility is hybrid assisted physical/arcade: mass, armor, propulsion type,
  component orientation, damage and power keep meaningful effects on acceleration, speed,
  traction and turning, while automatic gait coordination, stabilisation and intuitive commands
  keep normal builds responsive (no manual leg balancing). D2.i74.1's actuator-only constraint
  still stands; a test that shows it blocks the wanted play proposes the narrowest relaxation
  instead of a parallel movement model.
  **Shipped in part (shooter#58, gravity slice):** `player::GRAVITY` is 70 subunits a tick²,
  9.84 m/s² (the exact fixed-point value nearest 9.81), for the movement rules and the robots'
  mechanics alike. What gravity shapes is scaled with it so its arcs and landings stay where
  they were (speeds by its square root, accelerations with it): a jump leaves at 4.5 m/s (a
  1.03 m jump, was 6), a thruster jump at 6.75 (2.3 m, was 9), air control at 9.84 m/s², every
  jump pad's throw (the greybox, the yard and the cell 8.85 up and 4.5 across, was 12 and 6;
  the works' crane-tower pad and the dock's foredeck pads 11.1 up, was 15; the dock's stern
  pad 13.35, was 18), a rocket's knockback 11.1 m/s at the blast (was 15) and the grapple's
  reel at 2.5 g up to 17.7 m/s (was 45 m/s² and 24). A wheel's motor gives 33 N·m (shooter#174's
  60 scaled; at 60 the car's front wheels lift on a launch and climb a wall). The impact
  threshold stays 20 m/s (Q2.i70.5): rams hurt as before, a fall needs about 20 m and no shipped
  drop or the reel reaches it. Walking, sprinting and sliding speeds are unchanged, so a running
  jump carries about a third further and stays in the air about a third longer. A bot on a
  steered car that means to turn and has turned under 5° in 0.5 s backs out as when it is stuck
  (pinned on a corner it neither moved nor, as under 18 m/s², tipped over). Measured before →
  after in the PR. **Not yet**: physical legs (the interim drive stays
  for legs until the gate passes), the leg balance assist, the one-leg hop and #133's pacing.
- **D2.i58.2** (owner, 2026-12-07; shooter#58; answers Q2.i58.2 with option A; refines D2.i74.1
  and D2.i58.1): The shipped legged movement (the movement drive's velocity and facing on the
  chassis) is the hybrid assist, not an interim fallback. It acts only while a connected,
  powered leg is in stance, scales by the working legs, the load and the power, adds no thrust
  in the air beyond air control, and goes with the legs. The legs keep animating their gaits
  physically. D2.i74.1's actuator-only gate before the drive retires for legs is retired: the
  measured actuator-only legs (Q2.i58.2) stay a research path, not a gate.
  **Shipped (shooter#58):** the wished speeds scale by the connected locomotion's share (three of
  four legs: three quarters) and by the load. Each connected leg supports
  `player::LEG_CAPACITY_KG` at full speed, raised from 100 to 150 kg for turret presets
  (2026-12-27). Heavier walkers slow in proportion, down to half speed. A refused locomotion draw still stands the robot (shooter#128). On one
  connected leg a robot hops (D2.i74.1's one-leg travel): each hop leaves the ground at 1.8 m/s
  and 0.9 m/s toward where it means to go, unsteered in the air, with no air jump, about
  0.9 m/s over the ground. A bot stuck walking or strafing backs out aside, so a hopper wedged in
  a corner gets clear. The blade's shove is 3.75 m/s (was 6, faster than a loaded robot's
  sprint) and lifts 1.8 m/s (was 2.4, scaled with the gravity of D2.i58.1).
- **D2.i54.1** (owner, 2026-12-08; shooter#54; option A; under D2.i58.2): While a legged robot
  moves sideways its legs step in place, through a deterministic leg command in the simulation
  drawn the same in both clients, replacing the "missing animation" marker for this case.
  **Ships since shooter#54's side step:** a tick of the legged assist on the ground whose wished
  move is straight sideways (strafe without forward or back, the walk not refused) commands
  every connected leg a full step in place (`mechanics::Controls::stepping`, `in_place`): each
  leg keeps its gait's timing and knee lift, its hip stays at rest, whatever the control layout
  told the legs that tick. A robot on its last leg hops as before. The flag is the match's,
  set alike on the host, in prediction and in replays, and travels on no wire. The clients'
  missing-animation marker is gone. Test: `tests/match_robots.rs`,
  `legged_robots_step_in_place_while_they_move_sideways`.
- **D2.i133.1** (owner, 2026-12-07; shooter#133; answers Q2.i133.1 with option A; refines
  D2.i123.7): Movement accuracy. A gun's shots spread with its robot's speed and while it is
  airborne, and settle within about 0.3 s of standing or crouch-walking; damage, refire and time
  to kill on a standing target stay unchanged. No handling time, refire or TTK change comes with
  it. **Ships since shooter#133 (`shooter_sim::accuracy`, numbers provisional):** each fighter's
  unsteadiness (thousandths) is its ground speed against a sprint (6 m/s), whole while airborne
  and nothing below 0.5 m/s or crouched; standing it falls by 56 a tick, whole to settled in 18
  ticks (0.3 s). Every hitscan shot (rifle, rail gun, laser), rocket and shotgun blast leaves along
  its aim turned in yaw and pitch by an offset within ±2.5° times the unsteadiness (about ±1.9°
  at the 4.5 m/s walk), drawn from a seed of the aim, the weapon copy, its tube and where the
  robot stands, so the host, a predicting client and a replay agree. The flamer, blades and
  grapple are unaffected. Snapshots carry each fighter's unsteadiness (wire 37). Tests in
  `accuracy.rs` and `tests/deathmatch.rs`. Bots on wheels or tracks stop to fire once their guns
  face a target within 18 m, and a stuck bot picks another waypoint than the one it gave up on.
- **D2.i154.1** (owner, 2026-11-25; shooter#154; tracks shooter#45 and #63): Replace the
  developer-style, server-address-first startup with a game main menu, native and in the browser
  with the same choices: Play Online, Practice, Robot Workshop, Private Match and Settings, in a
  clean sci-fi look over real rendered arena and robot art. **Temporary bot behaviour (owner
  approved):** for now Play Online starts at once an in-process deathmatch against bots, with a
  valid saved or default robot and no server entry or builder before playing, and says it is an
  offline bot match; it claims no connection to a public host. No public host, matchmaking,
  account or private-room service comes with it; real online routing stays a separate
  capability. **Player-facing maps and defaults:** Play Online plays the assembly works with 12
  fighters (the person and 11 bots); Practice offers the proving cell (2 to 6 fighters), the
  assembly works (4 to 12) and the drydock (8 to 12), capacity and identity from
  `shooter_sim::maps` (Q2.i46.5's provisional ranges, bounded by spawn points), the count
  including the person, starting at 6, 12 and 12; the greybox maps stay development and test
  fixtures (the command line and page query still reach them). The Robot Workshop opens the
  existing builder without a match (its full navigation is shooter#155); Private Match is shown
  as not available until its flow exists; Settings hold normal settings and put a manual server
  URL and certificate only under an advanced developer connection. Returning from a match or the
  Workshop keeps saved builds and preferences; the command-line and query entry points that
  start something directly keep doing so without the menu.
  Ships since shooter#154 (`shooter_client::menu`, with the simplest options for what was open,
  the owner's to revisit): the menu is drawn with the client's UI over a
  live view of the assembly works with the person's robot standing on its floor (in Practice the
  chosen arena from above), a tap acting as a click; the map previews are renders of the real
  arenas with the arena kit, checked in as PNGs (`--example arena_views -- <map> <dir>
  thumbnail`); the robot a menu match plays is the last one readied (the Workshop's Done or a
  Ready) else `--loadout` / `?loadout=` else the standard build, one the beta catalog refuses
  falling back to the standard build, kept for the session (since shooter#155 kept across
  restarts, `--loadout` only for its run, D2.i155.1); Settings hold the name played under online and the look sensitivity (files in
  the config directory natively, `localStorage` in the browser, the name under the keys `--name`
  and the page always used), and under Advanced a match URL and a development host's certificate
  (natively its PEM file, in the browser its SHA-256; typed in place, since 2026-12-30 in the
  browser too), whose Connect joins with the
  existing online client; while the pointer is free a match shows Leave match, back to the menu
  (an online match's connection ends). `--connect` / `?connect=` and `--map` / `?map=` start
  directly on the builder before the match as before, and the profile runs (`--frames`,
  `?frames=`) stay scripted and menu-free.
- **D2.i74.2** (owner, 2026-11-17 and 2026-12-04; shooter#74, refining D2.i70.7 and
  D2.i154.1): The direct-action controls are rebindable, the hold-to-aim (shooter#132),
  self-destruct (shooter#131) and hold-to-resupply (shooter#129) among them, and the rebindable
  controls are surfaced natively, in the browser and on touch. **Ships since shooter#74's
  rebinding (the simplest options, the owner's to revisit):** Settings has a Controls page
  listing every catalog action but moving and firing (those are the robot's control layout,
  edited in the Workshop): jump, sprint, crouch, the blade, the grapple, precision aim, next
  and previous weapon, the six select keys, repair, salvage, resupply and the self-destruct.
  Clicking one waits for a key (letters, digits, Space, Shift, Backspace, Enter) or a mouse
  button (right, back or forward; the middle one fires every gun in the default layout);
  Escape keeps the old one; a key or button another action holds is refused
  with that action's name; Reset brings the defaults back. A rebinding replaces the action's
  main key or button only (its pad button and any second key or the wheel stay), applied as an
  input-bindings profile over the catalog (`controls::Keymap`), kept with the preferences
  (`keys`: an `action=key` line each) and played from the next match. The HUD's prompts name
  the bound key, and the touch buttons press their actions through whatever they are bound to.
  Test: `controls::tests::rebound_actions_play_on_their_new_keys_and_refuse_taken_ones`,
  `menu::tests::controls_rebind_an_action_to_the_next_key_and_keep_it`; `menu_views` walks it.
  **Since shooter#74's turret follow-up (owner, 2026-12-04; simplest options):** the precision
  aim held through whatever it is bound to (a rebound key or button, a pad, touch) also holds
  the control layout's tracking button (`bindings::AIM_BUTTON`), so turrets track wherever the
  view zooms; the right button keeps holding it too. The touch controls gain Aim (a toggle:
  precision aim) and All (held: the layout's all-guns button, the middle mouse button). After a
  live salvage (D2.i184.1) the weapon cycle reaches the salvaged copy like any other and the
  layout's weapon groups keep the copies they name: a salvaged copy on a new socket joins no
  group by itself (the primary trigger fires it once cycled to, or a group the person binds it
  to), while one that took the held weapon's place keeps that part's ID and so its groups.
  Tests: `precision_aim.rs` (`a_turret_keeps_tracking_while_its_chassis_moves`, the warden's
  rotor on the tracking button), `salvage.rs` (`the_weapon_cycle_and_groups_after_a_live_salvage`),
  `touch::tests::aim_tracks_turrets_and_all_guns_fires_the_group`.
- **D2.i155.1** (owner, 2026-11-25; shooter#155; tracks shooter#45 and #154; refines D2.i154.1):
  The main menu's Robot Workshop is the real interactive workbench on its own, with no match and
  no connection: build, edit, name, save, load and delete builds with the existing saved builds
  and validation, and choose the active valid build that later Play Online and Practice matches
  play, kept across restarts. An invalid edit never blocks the way back to the menu and never
  replaces the last valid active build without an explicit save. The same builder (schema,
  renderer, component and controls editing, kit geometry, large preview) serves before the match,
  between lives and the Workshop, each with its own exits and help.
  Ships since shooter#155 (`shooter_client::builder::saved::{read_active, write_active}`), with
  the simplest options for what was open, the owner's to revisit: *selecting* is readying: the
  Workshop's Done (Enter) makes the valid build on the bench and its control layout active, as
  does a match's Ready (the menu's matches already played the last one readied); Done takes only
  a valid build, and Back (or Escape) drops the edit, so an invalid build never becomes active
  (saving it under a name keeps it to finish). *Where it is kept*: as a whole copy, not a
  reference to a save, in the saved-build envelope (format 1, unchanged; no format was extended)
  under the preference key `active`, with the other preferences (natively the config directory's
  `shooter/active`, in the browser `localStorage`'s `shooter.active`), so deleting or
  overwriting a save never changes what plays. Its name is the save holding exactly the readied
  build and layout (the builds panel's typed or selected name first), empty if none; the menu's
  robot line shows it ("Your robot: SCOUT, 10 parts"), else the loadout's name or a custom
  build. Read back, it passes the beta catalog's full verdict (the build points too, unlike a
  save loaded onto the bench); one refused plays the standard build with a menu notice and stays
  kept until the next Done or Ready replaces it. `--loadout` / `?loadout=` plays its loadout for
  the run without replacing the active build; direct starts (`--connect`, `--map`) still open
  the builder on the requested loadout or the standard build. In the Workshop the help reads
  "ESC: CANCEL, DROP, BACK" and "ENTER: DONE" and the status "DONE MAKES THIS BUILD ACTIVE".
- **D2.i223.1** (owner, 2026-12-08; shooter#223; under D2.i58.1's hybrid direction): The
  owner fears the handling became too slow and complicated to manoeuvre; settings adjust how
  realistic the controls are, to find where the game is most fun. **Per match, with presets:**
  the match (a lobby host, or an offline practice or bot match) picks a handling level that
  everyone in it shares, so it stays fair and deterministic, and replays and bots record and
  follow it. Presets Arcade, Assisted and Simulation are named sets of knobs (data, not code
  branches); Simulation is the shipped handling and stays the default until the owner picks
  another. An experiment panel for live tuning in practice and a traversal comparison per
  preset follow (shooter#223's split). **Ships since shooter#223's first part
  (`shooter_sim::handling`, provisional values):** the knobs are a legged robot's ground speed
  (thousandths of the walk and sprint), the legged assist's turn cap (milliradians a second), how
  much of the load slowdown and of the lost-locomotion slowdown apply (thousandths), the legs'
  jump strength and the movement inaccuracy (thousandths of the spread). Simulation is 1 000,
  6 000, 1 000, 1 000, 1 000 and 1 000 (exactly the rules before: the same matches); Assisted
  1 150, 10 000, 500, 500, 1 100 and 600; Arcade 1 330 (6 m/s walks), 20 000, 0, 0, 1 200 and 250.
  A robot on its last leg hops under every preset; wheels and tracks are unchanged (until
  D2.i238.1: the presets cover them too, Simulation's values included). The handling
  is in the match's rules; snapshots carry it (wire 39) and a predicting client adopts it; a
  hosted match takes `SHOOTER_HANDLING`; replays record it (format 29, `shooter-replay record
  --handling`); the menu's Practice page picks it for Practice and Play Online, kept with the
  preferences. Tests: `tests/handling.rs`, the replay's `a_replay_keeps_its_handling`.
  Since shooter#223's panel (`shooter_client::tuning`): F7 in a match in this process opens a
  panel that steps each knob (leg speed, jump and spread 5 %, load and damage slowdown 10 %, turn
  1 rad/s), puts a preset back, and saves the knobs as the Custom handling (`custom-handling` in
  the preferences, a `name=value` line each), which Practice then offers as a fourth choice; a
  change plays for everyone in the match from the next tick. A hosted match ignores it.
- **D2.i170.1** (owner, 2026-12-07; shooter#170; answers Q2.i170.1 with option A; under
  D2.i58.1's hybrid direction): Wheels get traction control on their motors, then a faster top
  rate toward about 28 rad/s. A wheel's commanded rate ramps toward its target as fast as its
  tyre grips; torque, mass and power still bound everything, and it adds no force, only control
  (like the legs' automatic gait coordination). A car must start from rest on a 1:4 ramp without
  veering or tipping. **Ships since shooter#170 (provisional):** a wheel's motor turns at most
  `mechanics::TRACTION_SLIP` (2 rad/s) faster or slower than its hub's speed over the ground
  would roll it (the hub's velocity along its axle across the world's up, over its radius);
  tracks and legs are unchanged. The wheel's top rate is 28 rad/s (about 5 m/s; was 20), its
  torque 33 N·m and its draw 2 a second at the top rate. From rest on a 1:4 ramp the bare car
  climbs about 1.8 m in 6 s and the armed one about 3 m, each within about 7 % of straight and
  upright (at 28 rad/s without it they slid 16 % and 48 % sideways; main's 20 rad/s motors 17 %
  and 38 %). On flat ground the car covers 20 m in 5 s. Test:
  `tests/bindings.rs`, `a_car_starts_from_rest_up_a_one_in_four_ramp_without_veering_or_tipping`.
- **D2.i73.1** (owner, 2026-12-04; shooter#73; refines D2.i70.1 and D2.i70.5): The root chassis can
  be turned in the Workshop and in blueprints, so its physical geometry can lie horizontally (an
  animal-like quadruped's body), since turning the parts mounted on an upright root is not enough.
  Attachment frames, the locomotion's forward and reference axes, the centre of mass, hitboxes,
  the drawn pose and the one Candidate → Assembly validation stay consistent; there is no second
  transform authority. **Ships since shooter#73's root turn:** a build has a root turn
  (`Assembly::root_turn`: yaw, pitch and roll as binary angles in canonical form, like a mounted
  part's orientation), applied in the root's upright frame about its centre, which stays on the
  robot's origin. Every part's place follows from it through the tree (`mechanics::placements`),
  so bodies, mass, hitboxes, sockets, the builder's preview and both clients' drawing turn with
  it; the robot's own frame (+X forward), which its movement, aim, gaits and bindings refer to,
  does not. Footprints are per face and unchanged. The wire (version 38) and saved builds carry it
  as the root part's turn flag and angles, blueprints as the root's `yaw`, `pitch` and `roll`. In
  the Workshop R, T and F turn the selected root as they turn any selected part. The `hound`
  fixture is the 40 × 40 × 80 chassis pitched a quarter turn on four legs. Tests:
  `tests/robot.rs`, `a_turned_root_lays_its_chassis_and_everything_on_it_along_the_robot`;
  `tests/match_robots.rs`, `robots_on_turned_roots_walk_roll_and_are_predicted_exactly` (the
  hound walking on the legged assist and a pitched wheeled chassis on its wheels, upright, and
  predicted exactly from snapshots, the hound also on three legs).
- **D2.i60.1** (owner, 2026-12-08; shooter#60; answers Q2.i60.1 with option A): The shipped
  destruction defaults are the decided balance: each kit-built map's marked candidates break (low
  cover 150, a barrier 250, a crate 60, a door 200 when a map places one), a candidate another
  module rests on carries it and does not break, every weapon damages them as it damages the robot
  part it meets first (a battery's blast does not), and broken stays broken for the round until a
  new round restores every placeable. Revisions from playtests go through a new issue.
- **D2.i59.1** (owner, 2026-12-08; shooter#59; answers Q2.i46.1 with option A; under D2.i46.3):
  The first team and objective mode is a **single contested control point**: two teams of up to 6;
  one central zone per map; a team standing in it uncontested scores 1 point a second; the first
  to the target (provisionally 120) wins the round; respawns as in deathmatch; bots contest the
  zone; first on the assembly works. Free-for-all deathmatch stays unchanged. The numbers are
  provisional tuning. **Ships since shooter#59 (defaults chosen in the implementation, provisional
  until playtests):** a match has a mode in its rules (`shooter_sim::control::Mode`: deathmatch
  or control point); a control-point match has at most 12 slots, its teams alternate by slot
  (even slots Blue, odd Red); the zone is a column 5 m in radius and 6 m high on the middle of
  the map's floor (`control::zone_of`; on the assembly works the floor round the assembly cradle
  and the gantry bridge's middle over it; the other maps take their middle too); a team with a
  living robot's feet in the zone and the other team with none holds it and its held time grows
  by the tick (a point each 60 ticks), both in it is contested and nobody scores; at the target
  the team wins; at the round's time limit (5 minutes) more points win and equal points are a
  draw; the frag limit ends no round there, kills still count as frags; friendly fire is off (a
  teammate's hits do no damage; knockback stays; a robot's own still hurt it); spawns, respawns,
  intermission and the next round as in deathmatch, the next starting from no points. Bots fight
  only the other team, and with nobody in sight walk into the zone (straight to one of eight ways
  in round its middle when the walk is clear, else by the waypoints nearer it) and hold it. The
  host is authoritative; snapshots carry the zone, the teams' held ticks, the holder and the
  round's winning team (wire 40), replays the mode (format 30), and both clients' HUD (team points,
  bars toward the target, who holds the zone, the local team outlined, the text HUD's scores and
  teams) and the zone's ring in the world (in the holder's colour) come from them. The mode is
  chosen on the menu's Practice page (kept with the preferences; Play Online stays a deathmatch),
  by `--mode` / `?mode=` for a directly started practice match, and by `SHOOTER_MODE` for every
  match a host serves (`shooter-replay record --mode`). No matchmaking, team picking or accounts.
  Tests: `tests/control_point.rs` (scores, contest, target, time limit and draw, the next round,
  friendly fire, respawn, snapshots, bots contesting on the assembly works over 90 s, exact
  replay) and `shooter-server`'s `a_control_point_replay_keeps_its_mode`.
- **D2.i73.2** (owner, 2026-12-08; shooter#73; answers Q2.i73.2 with option A; refines
  D2.i58.2): The legged assist moves a robot along its legs' average stride direction, so leg
  mounting is authoritative as it is for wheels: legs turned a quarter about the vertical walk
  sideways (as the strafer's wheels roll it), legs turned half walk backward, and if the legs'
  directions cancel out the assist does not move the robot. Correctly built robots and strafing
  (D2.i54.1) are unchanged. **Ships since shooter#73's turned legs:** each connected leg's stride
  direction is its own +Y (a forward stride's stance sweep pushes the robot that way) in the
  robot frame, levelled and rounded to a unit of 1/4096; their sum's yaw offset from the robot's
  forward (`mechanics::stride_offset`, `player::Traction::stride`) turns the wished walk and the
  one-leg hop, and a sum shorter than half one leg's means the legs cancel and the assist carries
  nothing (air control is not the legs' and is unchanged). Every shipped blueprint's legs stride
  ahead. Holding W for 3 s through the preset layout, the robo-dog walks 13.5 m ahead as before;
  its legs turned a quarter now walk it sideways instead of ahead, turned half backward, and two
  legs turned half against the other two leave it in place. Test: `tests/match_robots.rs`,
  `the_legged_assist_walks_the_way_the_legs_stride` (also the turned dog predicted exactly from
  the host's snapshots).
- **D2.i156.1** (owner, 2026-12-08; shooter#156; tracks shooter#45, #63 and #154; refines
  D2.i154.1's temporary Play Online): Play Online joins real public matches on a deployed host,
  automatically, with no server URL or certificate hash: the public host runs on the shared
  Hetzner production host behind moenarch.com with its trusted certificate (the owner's
  deployment decision; nothing heavy runs there: built elsewhere, the service's memory and CPU
  capped, verified from outside), and serves the proving cell (6 slots), the assembly works (12)
  and the drydock (12), bots filling every slot nobody holds. Play Online picks a match by the
  host's actual availability, never invented counts, and when it cannot join it says why and
  offers an offline bot match that never claims to be online. No matchmaking or accounts; the
  developer direct connection stays. **Ships since shooter#156 (the simplest options, the
  owner's to revisit after playtests):** the host lists its matches over HTTPS on the TCP port of
  its WebTransport port's number (`GET /shooter/status`, `shooter_server::status`: map, slots,
  mode, the people game-server counts holding a slot, and whether it admits people), and the
  client (`shooter_client::public`) reads `https://moenarch.com:4433/shooter/status` and joins
  the open match with the most people, ties going to the assembly works, then by ID. While it
  looks the entry says "Finding a public match"; a list that does not read, no open match, a
  session refused or ended sends the menu back with "Could not join a public match: <why>" and a
  **Play Offline** entry under Play Online (the assembly works with 12 fighters in this process,
  the person's handling, labelled "Offline bot match, not online"). A public match's label
  names the map and how many slots people held when it was joined; a lost session resumes its
  slot as before. Deployment: moenarch.com's `deploy/` (`SHOOTER_REV`, the unit with
  `MemoryMax=512M`, `MemorySwapMax=0`, `CPUQuota=80%`, `CPUWeight=50`, ufw `4433/udp` and
  `4433/tcp`), `docs/hosting.md`. Tests: `public::tests`, `status::tests`, `menu::tests::
  play_online_looks_for_a_public_match_and_offers_play_offline_when_it_cannot_join`, and against
  the deployed host `tests/online.rs`'s ignored
  `the_public_host_admits_play_online_and_resumes_a_lost_connection`; `menu_views` and
  `menu-web.mjs` walk the failure and Play Offline, and with `SHOOTER_MENU_PUBLIC=1` the public
  join (the browser from the Pages origin).
- **D2.i157.1** (owner direction, 2026-12-08; shooter#157; tracks shooter#45 and #154; refines
  D2.i154.1's Private Match entry; the semantics below are the simplest sound ones, chosen for the
  issue and the owner's to revisit): Private matches run on the same public host as Play Online
  (D2.i156.1) with no new infrastructure beyond game-server's: its live host places and retires
  the matches (`LiveMatchHost::place` / `retire`), and its sessions, reconnect and the existing
  authoritative map and slot configuration (`shooter_server::MatchSpec`) carry them. game-server
  has no room or invite capability for a WebTransport host (filed as game-server#119), so the
  host's own HTTPS listener (the match list's, `shooter_server::private`) creates and looks up
  rooms, for that piece only (D4.1). **Access:** a private match is *unlisted*, not
  access-controlled: possession of its room code is the only admission. The code is 8 symbols from
  a 31-symbol alphabet without look-alikes (`23456789abcdefghjkmnpqrstuvwxyz`, about 40 bits),
  drawn from the operating system's random source, shown as `XXXX-XXXX` and typed in any case with
  or without the dash; the match's route ID is `room-<code>`, never in the match list, and the
  host answers an unknown code exactly like any route it does not serve, so codes are found only
  by guessing at network speed against at most a handful of rooms. Anyone holding the code joins
  until every slot is held by people; there is no owner, kick, password, account or matchmaking.
  **Creation:** the menu's Private Match picks one of the three beta arenas and the total fighters
  within Practice's ranges (the proving cell 2 to 6, the assembly works 4 to 12, the drydock 8 to
  12); the match is a deathmatch with the host's handling, bots filling every slot nobody holds;
  the creator joins it at once and its label names the code and the invitation link.
  **Invitation:** the link is the Pages client with `?room=<code>`
  (`https://moenarch-games.github.io/shooter/?room=XXXX-XXXX`), natively `--room <code>`, or the
  code typed under Private Match → Join; each looks the room up first and says why it cannot join:
  not a code, no such room (or the host restarted), closed, full, or the host unreachable.
  **Lifecycle:** the creator has no role after creating; leaving ends nothing. A room closes
  (retired, its sessions ended) once no person has held a slot for 5 minutes, counted from its
  creation too, or when the host restarts or is redeployed (it keeps no state). A code is never
  reused; the host remembers the last 64 closed codes to say "closed" rather than "no such room".
  **Bounds:** at most 4 private rooms at once (`SHOOTER_PRIVATE_ROOMS`); creating a fifth is
  refused with "try again later". Four rooms add at most about 50 MB and a quarter of a core within
  the unit's existing `MemoryMax=512M` and `CPUQuota=80%`. Anyone reaching the host can create a
  room (as anyone can join a public match), so the cap and the idle expiry are what bound abuse;
  browser creation is gated by the host's origin allowlist like its sessions. Offline practice and
  Play Online are unchanged. **Ships since shooter#157:** `shooter_server::private` and the routes
  in `shooter_server::status`, `shooter_client::private` and the menu's Private Match page; a
  native client leaving a hosted match now closes its session, so its slot frees after the
  reconnect grace rather than the connection's timeout. Tests: `private::tests`,
  `status::tests::private_rooms_refuse_what_they_cannot_make_or_find`, `menu::tests::
  private_match_creates_on_the_chosen_arena_or_joins_by_code`, `tests/online.rs`'s
  `a_private_match_is_made_joined_by_code_filled_and_closed`; `menu_views` and `menu-web.mjs` walk
  the refusals, and against a running host (`SHOOTER_MENU_PRIVATE_HOST`) a room created, joined
  by its invitation and full.
- **D2.i238.1** (owner correction, 2026-12-08; shooter#238; refines D2.i223.1 and D2.i170.1):
  The handling presets were meant to make **every** locomotion easier to drive, not only legs.
  The owner's words: "Right now it is super hard to get anything done with a wheeled robot. The
  wheels are super bad and way slower than a legged robot, which shouldn't be. They also tumble
  very easily. My hope was that tumbling would only happen in the simulation mode." **Outcome:**
  under every preset wheels roll faster than the legs sprint at that preset and accelerate and
  turn well enough to be the fast way round; tracks are at least as quick as a legged walk and
  stay the slow, sure option; only Simulation lets a robot tumble: under Arcade and Assisted an
  upright assist, applied as control like traction control and the legged assist (it adds no
  push), keeps a robot on its own wheels and tracks upright through driving, turning at speed,
  ramps, collisions and blasts. All of it is `Handling` knobs (data), in the F7 panel and the
  Custom handling. Simulation stays the default and its wheel and track numbers change so wheels
  beat legs there too. **Ships since shooter#238 (provisional, tunable from F7):** five knobs
  join the six (wire 41, replay format 31): a wheel's top rate and a track's (thousandths of the
  part's, its full command scaled alike), a wheel motor's torque (thousandths; tracks keep
  theirs, more makes them veer off a ramp), the steering servos' angle (thousandths of the
  layout's command; the presets' lock is `bindings::STEER`) and the upright assist (milliradians
  a second; 0 off). Arcade 1 900, 1 800, 2 000, 1 500 and 20 000; Assisted 1 600, 1 550, 1 750,
  1 500 and 10 000; Simulation 1 230, 1 320, 1 000, 1 000 and 0 (its torque stays the part's: at 1 500 a car let off at speed spun as its wheels braked; faster wheels and tracks than these sent the bot-steered steer-car and tank off the assembly works' loading ramp and deck, `tests/assembly_works.rs`). The assist acts once a robot
  without a connected leg leans past 25° (`handling::UPRIGHT_LEAN`; a 1:4 ramp leans it 14°):
  each tick before the step its tipping spin is replaced by one back toward upright, the lean's
  excess times 60 a second up to the knob, its spin about the up kept (`session::righting`). A
  mechanics world outside a match drives the parts as authored (`Handling::AUTHORED`). Measured
  (`tests/wheel_gate.rs`): the wheeled loadouts top 9.6 m/s in Arcade (sprint 8), 8.1 in
  Assisted (6.9) and 6.2 in Simulation (6; 5.0 before), reaching 80 % in 2.25 to 2.75 s
  (2 s to 5.0 before); the skid-steered ones turn 90° from rest in 0.7 to 0.9 s in Arcade and Assisted (1.8 to 2.0 in Simulation, as
  before); the tracked ones top 6.3, 5.4 and 4.6 m/s (walks 6, 5.2 and 4.5; 3.5 before). A
  grip knob for the traction control's slip was tried and dropped: the wheels are torque- and
  tyre-bound, it changed nothing. **Not met yet:** the steer-car turns 90° from rest in 2.9 s in Simulation but 4.1 to
  4.5 s in Assisted and Arcade (3.2 before: it understeers at their higher speed), and on an open slalom (the traversal's
  open course) a bot-style driver gets the rover round slower than the legs (about 4 m/s
  in Arcade and Assisted, 3.4 in Simulation), overshooting the points at speed and circling back; a cornering or
  stability control is a follow-up. Tests: `tests/handling.rs`'s
  `wheels_outrun_the_legs_sprint_and_tracks_keep_up_with_their_walk_under_every_preset`,
  `only_simulation_lets_wheels_and_tracks_tumble` (a full-lock turn at top speed, a drive off a
  2 m ledge and a hard hit: Arcade and Assisted never lean past 60° and end upright, the hit
  turns every loadout over under Simulation) and the prediction on wheels and tracks.
  Simulation's tumbling superseded by D2.i249.1.
- **D2.i249.1** (owner, 2026-12-14; shooter#249; supersedes D2.i238.1's Simulation-only
  tumbling): The ragdoll direction is dropped. The owner's words: "I don't want the idea of
  ragdoll physics anymore, especially not for the robots with wheels. It was an interesting
  idea, we tried it, but driving is too hard and getting knocked over is just too much of a
  burden." **Outcome:** nothing ever tips a living robot, under every handling: hits, blasts,
  collisions, ramps and falls may push it but never knock it over. Kept: knockback and rocket
  jumps, lost parts falling as debris, dead robots collapsing. Wheels and tracks drive like a
  tank (shooter#250) and collision damage goes (shooter#251), each its own Decision with its
  change. **Ships since shooter#249:** the upright assist acts under every preset at 20 rad/s
  (Simulation's was 0), and no handling has less than 10 rad/s (`Handling::MIN_UPRIGHT`: a
  custom handling of 0 is raised to it). Tests: `tests/handling.rs`'s
  `no_preset_lets_wheels_and_tracks_tumble` (every preset and a custom handling of 0: the
  full-lock turn, the ledge and the hard hit never lean a loadout past 60°, and it ends upright).
- **D2.i250.1** (owner, 2026-12-14; shooter#250; under D2.i249.1; supersedes D2.i74.1's robots
  on their own wheels and tracks and D2.i170.1's motor tuning): Wheels and tracks no longer
  drive on their own physics motors. The owner's words: "You can't walk sideways, A and D turn
  you, but rather sharp turns, the acceleration to top speed should be minimal, like half a
  second windup." **Outcome:** a robot on wheels or tracks drives like a tank: W and S along its
  chassis, A and D turning it sharply, no sideways movement, its top speed in about half a
  second. **Ships since shooter#250 (`shooter_sim::tank`, provisional):** on the ground the
  drive sets the chassis' velocity along the way its connected wheels and tracks roll
  (`mechanics::roll_direction`: square to their axles, turned toward its front; along the
  chassis on an ordinary build, sideways on a build whose wheels are on its front and back),
  winding up and down by a thirtieth of its top speed a tick, with nothing sideways, and its
  turn about the world's up at 3 rad/s from A and D, the same in reverse; its tilt stays
  physics' under the upright assist (D2.i249.1). Top speeds: wheels 5 m/s and tracks 3.5 m/s at
  a knob of 1 000, scaled by the handling's wheel and track knobs (6.2 and 4.6 m/s under
  Simulation, 8 and 5.4 under Assisted, 9.5 and 6.3 under Arcade, as the motors reached), lost
  wheels and tracks slowing it by the handling's damage slowdown. Its wheels and tracks roll free
  (`Command::Idle`); driving or turning pays a tick of their full-activity draw from the
  chassis' drive resource (`session::power_tank`), and refused it stops; joints and steering
  servos keep their commands (the servos still show A and D). Without connected wheels or
  tracks it lies where it is; in the air or on a rope the drive leaves it to physics. The
  handling's wheel torque knob no longer acts in a match (the motors are free). Bots and the
  test drivers turn every chassis alike (`bots::steered`, the car-like reverse, is gone). Tests:
  `tests/locomotion.rs` (the windup, the turn on the spot and in reverse, the camera turning
  nothing, the steer-car), `tests/match_robots.rs`'s strafer driving sideways,
  `tank`'s unit tests.
- **D2.i251.1** (owner, 2026-12-14; shooter#251; under D2.i249.1; supersedes D2.i70.10's
  collision damage, its debris stays): Collision damage is dropped with the ragdoll direction:
  nothing a robot runs into (robots, walls, debris) and no fall damages it. Kept: knockback and
  rocket jumps, lost parts falling as debris, dead robots collapsing. **Ships since
  shooter#251:** `shooter_sim::impact` and the session's collision pass are gone;
  `Session::damage_part` deals scripted damage by nobody (tests and staged scenes) through the
  same rules as any strike. Tests: `tests/collisions.rs`'s
  `nothing_a_robot_runs_into_and_no_fall_damages_it` (a broadside ram at 30 m/s each, a wall at
  30 m/s, 60 m falls on its feet and on its bare chassis: no blow, no kill), its debris tests
  breaking the beam by scripted damage.
- **Match movement tuning** (2026-12-19, provisional, revises D2.i223.1 and D2.i250.1).
  A single upright capsule lets robots pivot against walls. Connected parts contribute their
  mass times squared horizontal distance from the pivot in the authored pose. Divide by the
  full build mass and take the square root so losing parts cannot increase clearance needs.
  `Layout::movement_radius` adds half the spread above 18 cm to a 30 cm radius, capped at
  40 cm. New builds use the same rule. Check narrow doors, sliding past corners and turn times
  in `tests/handling.rs`. Walkers turn toward aim at up to 12, 20 and 40 rad/s in Simulation,
  Assisted and Arcade. Wheels and tracks pivot at 6 rad/s in either direction.
  In Simulation, connected mass scales acceleration time from 25 ticks at 170 kg to 35
  at 530 kg. Braking takes half as long. Steering at top speed eases by 6–18 percent
  over that range. The reference mass rose from 300 to 350 kg for the turret presets
  (2026-12-27). The handling load knob scales the difference from that mass.
  Wheel travel and foot placement follow short scenery probes on the client.
- **Combat camera** (2026-12-19, extends D2.i102.1). Only the rendered view moves around
  obstructions. Keep the simulation's targeting ray and muzzle checks independent of frame
  history. Score alternative offsets in the aim frame by clear depth, distance from the robot,
  preferred shoulder and previous offset. Check each eased position against the same scenery
  as the simulation. Extend the candidate list in `Follow::shoulder` and exercise new obstacles
  with the projection and clearance checks in the client camera tests.
  Look ahead up to 100 ms or 55 cm to start shifting before reaching a post.
  The client course test drives every playable blueprint both ways through staggered
  walls and over a step, checking camera clearance and the projected chassis and target.
- **Damage and salvage** (2026-12-19, provisional). Light weapon parts have 60 HP and
  heavy ones 90. Only intact weapons drop, keeping their actual health. The nearest
  available item in pickup range gets a depth-tested outline and a prompt at its projection.
  The catalog supplies the maximum health. Use the SMG and rail gun views in
  `precision_views` to check both skinned and animated models.
- **Rebuild shortcuts and combat HUD** (2026-12-19, provisional). The host assigns
  the first free bag slot on collection or detachment. Carry its zero-based index
  in snapshots so other items keep their shortcuts across removals and reconnects.
  Reject duplicate slots per carrier and indices outside the six slots. Use the same
  slot for the pickup notice, numbered card and key. Test fit with the live mount
  validator in the initial orientation, keeping manual rotation available.
  Use the hit event's weapon for delayed impacts. Wire 49 and replay format 39
  carry these changes. Exercise pickups and quick selection with `field_views`.
- **The Workshop and Reassemble on phones, and both reworked** (owner, 2026-12-24: usable on phones,
  and the Workshop and the live rebuild significantly improved; the design is provisional). Parts
  are picked by picture in tabs instead of one list. A part taken is suggested a place and faces the
  way it works there (`builder::placing`): suggestions only, every placement still goes through the
  one validation, and nothing changes on the wire. Parts can be moved, copied and mirrored. On the
  live rebuild there is no detach mode: a part of the robot is picked and taken off, and what the
  robot lost of the build it set out with (`configured`) goes back with one press, as ordinary
  mount orders one after the other. One layout serves both screen sizes (`builder::view::panels`);
  a finger's gestures are `builder::view::touch`. The control layout's panel stays desktop only,
  since a phone plays on the page's fixed buttons.
- **Reassemble targeting** (owner, 2026-12-27). Highlight available mounts and make them easier
  to click. The selected part follows the pointer as a ghost until it snaps to a visible mount.
  The live picker gives nearby compatible sockets priority over occupied cells. The player
  confirms the placement and the match still validates it.
- **Hip aim and the laser's burn** (owner, 2026-12-27). Guns on joints must not swing about
  while the aim button is up. The default Aim binding now tracks with every joint that carries a
  gun on every drive, where wheels and tracks used to steer theirs by a mouse offset that turned
  with the chassis. The movement drive's change of velocity reaches a robot's jointed bodies in
  the same tick, so starting, stopping and strafing no longer whip the arms. Elbow and wrist
  split the pitch evenly, and a target under the muzzle is taken 60 cm ahead of it. The laser
  burns 9 s from cold, then cools for 3 s (it was 2 s and 2 s). It draws 0.35 electricity a tick,
  down from 0.6, so a walking robot with a generator can finish a burn. Damage and range are
  unchanged. Provisional: the draw and the cooling time.
- **Turrets and bot builds** (owner, 2026-12-28). Guns bolted to the chassis are a niche strategy:
  every gun of the six presets rides an aim arm, and batteries, fuel tanks and generators belong on
  the back. In the matches people play the bots now play those presets by slot
  (`Rules::bot_presets`), where every bot used to be the fixed-gun `standard`; scripts, tests and
  replays keep `standard`. Arms no longer turn to a wall or floor closer than 5 m but point along
  the view (an enemy is still aimed at where it is), so a gun a metre from a wall fires beside the
  reticle by about its own offset from the camera. On wheels and tracks an arm has no yaw stop, is
  stronger and leads the chassis' turn; a bot there keeps driving across its target while the turret
  fires, instead of parking to shoot. An unpowered arm brakes. Arms on
  the chassis' sides, front or back, or turned aside, have no yaw stops either: their guns rest up to
  half a turn from the view. On wheels and tracks a side arm trails hard steering by up to about
  70°. The presets cost the host about
  twice the `standard` bots' tick time and snapshot size.
- **Supply routes** (2026-12-19, provisional). Widen the three square kit maps by
  6 m on each side. Keep the centre routes and add paired stations and staggered
  screens with `resupply::circuit` and `screens`. Retain the gallery layouts.
  Give each station one weapon via `Station::weapon`. Station stock uses the
  reserved origin `salvage::STATION_STOCK` until collected, mounted or reeled in.
  Restock empty positions on the shared 30-second tick and reset on round start.
  Maps with fuel stations issue half a tank and full batteries. At one quarter
  remaining, bots may detour along short open routes. The minimap that pointed
  people to the nearest station is out for now (owner, 2026-12-23). Check new layouts with the station collection,
  spawn clearance and round restart tests in `tests/resupply.rs`.
- **Bot response** (2026-12-19, provisional). Walkers check both lateral routes at each
  strafe decision using their own movement radius. At 85 chassis HP or less they prefer
  cover. Between engagements bots may order a mounted module to repair eligible damage,
  prioritising the chassis. Ordinary energy, range and interruption rules apply.
- **Pickup catalogue** (owner, 2026-12-28; extends D2.i46.9): each pickup pad has a list of what can
  spawn on it: modules, weapons and ammunition, with weights and return times, one file per map
  (`content/pickups/<map ID>.json`, compiled by `build.rs`, `shooter_sim::pickups::catalogue`).
  The host draws at the round's start and whenever a pad is emptied, from its own stream on the
  match's seed. A pad's first entry is its module, on the maps' former positions. Weapons lie as loose
  parts (origin `salvage::PAD_STOCK`) and expire after 30 s, so a pad nobody wants moves on;
  bots fetch the ones they lack. Snapshots carry what each pad holds, or gets next (wire 56, replay
  format 46). Provisional: the lists, weights and times (modules 30 s, weapons 45 s, ammunition
  20 s). Tests: `tests/pickups.rs`.
- **Bots provide for themselves** (owner, 2026-12-28; supersedes D2.8's "no grapple"): between
  fights a bot fetches loose weapons of kinds it has no copy of left, if one fits a free forward
  socket: with its grapple module from 4 to 27 m in sight, else on foot within 18 m (9 m while it
  has a control point to hold), from anywhere once it has no gun left. It walks onto ammunition
  and modules it can use within 12 m. For electricity or fuel at a quarter it heads for the
  nearest station from anywhere on the map, by the shortest way over the arena's waypoints
  (`bots::route`); electricity nothing recharges counts as low at three fifths, since a full
  battery walks a robot only about 40 m, and then it breaks off a fight too. The halls gained
  waypoints in the aisles behind the ramps and along the outer walls, where bots that dropped off
  a gallery got lost. Two-minute 12-bot matches: about 20 weapons mounted (was none), about 1 %
  of living time stranded without power (was 8 %). Bots still never self-destruct. Provisional: the
  distances and thresholds. `session::forage`; tests in `tests/foraging.rs`.
- **Bots turn and miss as people do** (owner, 2026-12-29; refines D2.8): a bot's view gathers speed
  and eases out, at most 270° a second round and 135° up or down (it turned at up to 690° a second
  from one tick to the next). It keeps up with a target that crosses it, but its hand drifts up to
  5.5° off (3.3° up or down), twice that when it has just spotted someone. It stays with its target
  until another is half again as near, fires the next best gun for the range when it lacks the
  first, and on legs walks where it means to while its view still comes round. In twelve 90 s
  preset matches the SMG hit 48 % of its rounds (was 59 %), the laser 38 % of its ticks (was
  52 %), with 209 kills (was 266). Provisional: the numbers. Replay format 48. `bots::ease`.
- **Acid is a real liquid** (owner, 2026-12-30: it should be sprayed on the ground, spread and flow down
  slopes, and look like it; since 2026-12-31 wire 60, replay format 51). Physics-engine simulates it and
  render-engine draws it. Its jet takes time to arrive, so a shooter leads a moving target: there is no lag
  compensation for it. Damage per droplet and per puddle stays as it was.
  The model is a very simple one (owner, 2026-12-31: "We don't need splash or something, we need a very
  simplified model"): droplets that fly, and a few coarse puddles. Provisional: the numbers.
  "There should be much more coming out, creating bigger puddles", and a viscosity number (owner, 2026-12-31):
  60 litres a second (was 15) at unchanged damage a second, puddles up to 1.4 m wide, and
  `liquid::Fluid::viscosity`, which sets how fast the acid runs, spreads and drains.
  "Too much splatter, for gameplay sake, the acid should [land] exactly where you target" (owner, 2026-12-31;
  wire 61, replay format 52): the jet does not scatter, its nozzle swivels (exempt from D2.i123.8's cone),
  and its launch is solved to come down under the reticle, up to twelve metres off.
- **Oil** (owner, 2026-12-31: "Also do oil"): a sprayer like the acid's. Robots slide on oil, everyone alike,
  and fire lights it and runs through the pool. Provisional: what it does and the numbers.
- **Acid shows on what it eats** (owner, 2026-12-31): it clings to and runs down the parts it hits, they fizz
  and darken, and what it destroys melts. Drawn only; the host's rules stay.
- **Balance menu** (owner, 2026-12-31: "Create a menu where the Host can adjust numerical values for balancing the
  game"; wire 62, replay format 53). The host is whoever plays Practice or an offline bot match, or made a private
  match (supersedes "the creator has no role" of D2.i157.1); public matches keep the shipped
  numbers. Provisional: which numbers there are, that each is a percentage of the shipped one, and their limits.
- **Playtest requests of 2026-12-29** (owner; wire 58, replay format 49). Numbers are provisional.
  - Refuelling, recharging and taking on ammunition need no key: a robot that stands still in a
    station's reach refills (supersedes the held binding of D2.i123.6; Q2.i123.3 is moot). Standing
    still is asking for no move, on the ground. Bots no longer refill while they strafe in a fight.
  - More legs, wheels and tracks on the ground are faster: 5 % for each beyond two, up to eight
    (refines D2.i58.2, D2.i238.1 and D2.i250.1). `mechanics::grounded_drives`.
  - The energy blade swings where it is mounted, not at the eye (supersedes that part of
    D2.i102.1). The energy sword is a second part of its weapon: 4 m and 90 damage.
  - Acid damages the parts it is on: the stream the part it hits, a pool every part standing in it.
  - A bazooka blast does 65 at its centre (was 100); its push stays, so rocket jumps do too.
  - Nobody leaves a map: robots meet invisible walls above the perimeter and a lid over the halls.
  - What a robot loses in the air falls to the ground below it.
  - A weapon the magnet brings in is picked up: mounted if a socket is free, else carried
    (refines D2.i104.2). B opens Reassemble and G picks up; they were the other way round.
  - First person is a choice in Settings (refines D2.i46.1 and D2.i102.1): the host then aims from
    the eye.
- **No weight limit in a match** (owner, 2026-12-28; refines D2.i184.1): the build points and the
  load bound only the robot a fighter starts with. In a match a mount passes every other rule
  (`robot::FIELD`: sockets, footprints, 32 parts), and the locomotion never carries more than the
  robot weighed at the start of that life (`Fighter::load`: walking speed, acceleration and the
  motors' draw). A grapple's pull still uses the real masses. A build a person asks for is
  checked against the points as before. Wire 57, replay format 47.
- **Ten seconds dead** (owner, 2026-12-28): the respawn countdown is 10 s (was 2 s), for people and
  bots alike (`session::RESPAWN_TICKS`). Edit Robot still suspends it (D2.i70.11).
- **Self-destruct always at hand** (owner, 2026-12-28; refines D2.i123.10 and D2.i182.1): the host
  always allowed it in every state of a living robot; now the HUD names its key all the time, not
  only while stranded, the touch bar has a button, and it works while reassembling.
- **Names and no bots online** (owner, 2026-12-29; revises D2.2, D2.i46.3, D2.i156.1 and
  D2.i157.1). Playing online needs a player name, and an online match has no bots unless the
  players choose them. Provisional, the simplest reading: bots belong to a match, not to a
  person, so nobody's choice puts bots into somebody else's match. A host's match has them only
  if its spec ends in `+bots`, its list and rooms say so (`bots`), and Play Online joins a match
  without them unless **With bots** is chosen; a private match has them if its creator chose
  them. The choice starts at players only every time. The client asks for the name and starts
  nothing online without it (Play Online, Private Match, an invitation, the developer connection,
  `--connect` and `?connect=`); the host still admits an unnamed session as "Player N". Slots
  nobody holds stay open, and someone alone reads "Waiting for other players". Offline matches
  keep their bots. Tests: `menu::tests::nothing_online_starts_without_a_player_name`,
  `tests::a_match_without_bots_is_only_its_people`, `public::tests`, `tests/online.rs`.
- **No browser dialogs** (owner, 2026-12-30; revises D2.i154.1): text is typed into fields the
  game draws, never into the browser's own prompt, which takes a player out of the game. The page
  has one unseen input over the drawn field, so that a phone opens its keyboard and pasting works
  (`typing`). Checks: `menu::tests::a_field_takes_what_the_page_types`; `scripts/menu-web.mjs`
  fails on any dialog.
- **Rotating maps** (owner, 2026-12-30; revises D2.i156.1): by default the public host's matches
  change maps, so that the different maps come up. Provisional, the simplest reading: a match
  whose spec says `rotation` plays each round on the next of the eight kit-built and hall maps,
  passing over those too small for the people in it, and the public host runs two of them, one
  for people only and one with bots, instead of one match per map. Private matches and practice
  stay on the map chosen for them. `docs/hosting.md`, Map rotation. Tests:
  `tests::a_rotating_match_plays_every_map_in_turn`,
  `tests::the_rotation_passes_over_maps_too_small_for_the_people_there`,
  `status::tests::a_rotating_match_is_listed_on_its_map`.

## 3. Platforms

- **D3.1** (owner, 2026-11-11): Native wgpu client on render-engine plus a browser client on Pages.
  Both join the same game-server match.
- **D3.2** (owner, 2026-11-11): Assume mouse and keyboard for now. Gamepad support is not a
  current goal; existing gamepad paths may stay, but no work or acceptance depends on them.

## 4. Foundations and data

- **D4.1** (owner, 2026-11-11): Use the owner's foundation crates from day one (physics-engine,
  render-engine, game-audio, input-bindings, game-server). Updated by the owner on 2026-12-15. Use physics-engine
  alone for gameplay and validation, render-engine for native and browser rendering (WebGPU
  first, then its shared three-lighting WebGL 2 package) and game-server for hosting. Report gaps to the owning foundation.
- **D4.2** (owner, 2026-11-11): Data flows back as (a) deterministic replays of bot matches, with
  chosen ones promoted to fixtures in the foundation repos (physics A/B, game-server lag
  compensation, render-engine scenes); (b) runtime-profiler traces from scripted bot matches on
  both clients in CI; (c) issues on the owning crate for gaps and regressions. Nothing is
  collected from real players.
- **D4.3** (owner, 2026-11-12): The shooter does not depend on mmorpg. It uses physics-engine
  directly through its own thin adapter (`shooter_sim::physics`) and builds every character move
  itself, choosing the most performant option; the integer trig, bot RNG and melee coverage
  live in `shooter-sim`. The owner retired the comparison backend on 2026-12-15.
- **D4.i70.1** (owner, 2026-11-13; shooter#70): The robot beta keeps the existing owners. Build
  validation, energy, damage, repair, controls and debris are authoritative in `shooter-sim`; the
  native and browser UI only consume validated build state through the same rules path. Compound
  bodies, joints and motors use physics-engine through `shooter_sim::physics`. A shared capability that is genuinely missing is filed on physics-engine,
  never solved by a duplicate solver in the shooter (D4.1). Controls build on
  `input-bindings-core`; render-engine and asset-tooling keep their ownership (D5.i46.1).
- **D4.i181.1** (owner direction, 2026-12-04; shooter#181; tracks shooter#45, #47, #71): Robot
  parts and loadouts are authored as typed, validated JSON catalog data, so a new variant of an
  already supported component is a data entry (with its kit asset) and needs no simulation code.
  `shooter_sim::robot`'s `Catalog`, `Candidate` → `Assembly` validation and stable part codes stay
  the single semantic authority: no DSL, scripts, second catalog or new repository; genuinely new
  behaviour stays a Rust kind. Content is parsed, normalised and validated once at its boundary
  and reused as typed immutable data everywhere; nothing parses it in the simulation's hot paths;
  wire and replay identity keep their meaning. **Shipped (shooter#181):**
  `crates/shooter-sim/content/catalog.json` (part types with their label and drawing kit entry,
  mods, build points) and `content/blueprints.json` (presets and fixtures) are checked and
  compiled to the same constants by `shooter-sim`'s build script; the client's stand-in models
  and part names come from them; every blueprint passes `Catalog::validate` in the tests; the
  battery cell was added as data only. Generated builds are byte-identical to the former
  hand-written ones.

## 5. Repository

- **D5.1** (owner, 2026-11-11): Lives at `moenarch-games/shooter`, public, with Pages for the
  browser client. Art is authored through asset-tooling (CC0 first; Mixamo only as inspiration).
- **D5.i46.1** (owner, 2026-11-13; shooter#45): asset-tooling owns the authored, reviewed and
  exported beta assets: the arena modules and destructible cover (moritzbrantner/asset-tooling#593),
  the third-person weapon, grapple and blade models with modular mounts
  (moritzbrantner/asset-tooling#594) and the modular combat robot with rig, detachable parts and
  animations (moritzbrantner/asset-tooling#595). The shooter owns simulation, loadouts, physics
  semantics, placement, rendering and game modes. Genuine foundation gaps go to their owners
  (D4.1).
- **D5.i394.1** (owner, 2026-12-30, for all the owner's games; asset-tooling's Decision 9.1.3;
  shooter#394): A game's models live in the game. "I think we shouldn't commit models to
  asset-tooling anymore, because it will bloat the repo. We should let the models be in household
  or create special kits and push them to moenarch-games, if we are dealing with shared assets."
  The robot, weapons, locomotion, arena and sound kits and the halls of the large maps, which only
  the shooter uses, are built by `kits/` here and committed in `assets/kits/`. asset-tooling stays
  the tool that builds them. This replaces asset-tooling's ownership in D5.i46.1.
- **D5.i70.1** (owner, 2026-11-13; shooter#70, tracker shooter#45): One issue owns each robot beta
  capability: the canonical decisions shooter#70; the socket-grid assembly, the control core's
  placement and the shipped schema's migration shooter#71 (D2.i70.1, D2.i70.2, D2.i70.12); shared
  energy, batteries and the removal of heat shooter#72 (D2.i70.3, D2.i70.4); compound bodies,
  motors and self-contained legs shooter#73 (D2.i70.5); bindings and action groups shooter#74
  (D2.i70.7); collision damage and debris shooter#75 (D2.i70.10); per-part damage, armor,
  penetration and the core kill shooter#56 (D2.i70.2, D2.i70.8), the root chassis as the vital
  part instead of a core shooter#89 (D2.i89.1); the builder and respawn flow
  shooter#57 (D2.i70.11); the locomotion set shooter#58 (D2.i70.6); field repair shooter#61
  (D2.i70.9); contested pickups shooter#62. shooter#63 is the integration gate that proves them
  together; it owns no capability itself.

## Questions

- **Q1**: Game modes beyond deathmatch (team deathmatch, capture the flag, …). Answered by D2.7.
- **Q2**: Bot skill and behavior beyond "fills empty slots and is beatable". Answered by D2.8.
- **Q3**: Weapon count and how distinct each one is; which melee weapons (energy blade, hammer, …);
  whether melee is a separate slot or part of the rotation.
  Defaults in use until decided (shooter#6): one melee weapon, an energy blade, as a quick melee
  on its own key (V, or the mouse's back button) usable whatever gun is held, not a rotation slot.
  50 damage, a swing every 0.5 s, the gun ready 0.3 s after a swing, a 6 m/s shove; mmorpg's player
  swing reach (2.5 m), arc (50° either side) and height band (1 m below to 2 m above the
  feet), striking every fighter it covers in line of sight.
- **Q4**: Grapple details: pull versus swing, range, cooldown, whether it can hook players.
  Defaults in use until decided (shooter#5): pull and swing together (a reel toward the hook
  while the rope swings), 30 m range, 0.75 s between hooks, arena geometry only (no players).
- **Q2.i46.1**: Which team or objective mode comes first, and in which beta phase (D2.i46.3). Answered
  2026-12-08 by D2.i59.1 (A, a single contested control point).
- **Q2.i46.2**: What repairs cost or consume (resources, time, pickups) and how a player repairs
  during combat (D2.i46.6).
  Answered by D2.i70.9; its tuning stays open as Q2.i70.3.
- **Q2.i46.3**: How long pickup modules last once taken, and when they respawn (D2.i46.9).
  Owner, 2026-11-14 (shooter#62): a collected module lasts until its holder dies or the round
  ends, not on a timer, and a strong one is paid for in shared robot energy (#72) and/or limited
  uses; values are tuning, not approved. Owner, 2026-11-14 (shooter#62, death drops): a robot
  dying with a module leaves it at its death location with its remaining uses for any living
  robot to collect under the same universal rules; the old holder loses the effect; ties resolve
  deterministically; drops are authoritative, visible and replayable, expire at round end and
  after a bounded provisional ground lifetime, and never change the pad's own respawn schedule.
  Open: the module list, costs, respawn intervals, the drop lifetime. Defaults in use until
  decided (shooter#62): `shooter_sim::pickups`, pads as map
  data (`Arena::module_pads`); the rail capacitor (rail gun 150% damage, 75% refire time, 5
  boosted shots) and thrusters (9 m/s jumps instead of 6, 6 boosted jumps); one module per robot,
  a new one replaces it; since shooter#72 a boosted rail shot costs 150% of the shot's energy and
  a thruster jump 15 energy (a jump the pool cannot pay is a plain one); a
  pad is back 30 s after it was taken and every pad is ready at a round's or map's start; a pad
  contested in one tick goes to the nearest living robot, then the lowest slot. A death drop lies
  at the dead robot's feet for 30 s (provisional), is contested like a pad (after the pads, oldest
  drop first) and keeps the uses it had; a robot falling out of the arena drops nothing.
- **Q2.i46.4**: The exact engineering budgets (weight, power, cooling), attachment rules and build
  point values (D2.i46.5).
  Defaults in use until decided (shooter#47): provisional, tunable catalog data in
  `shooter_sim::robot::BETA`. Sockets for torso, head, two arms and locomotion (torso, head and
  locomotion required); a hand hardpoint per arm and two shoulder hardpoints on the torso, each
  light or heavy; the blade mounts only on a hand; a weapon mounts at most once (lifted by
  shooter#125). The locomotion
  carries the mass of everything else, the torso supplies the power everything draws, the parts'
  cooling sheds the weapons' heat, and a build costs at most 120 build points. Two of each part
  (light and heavy) and the eight shipped weapons, all available from the start.
  Weapon mods (shooter#51, D2.i46.8), same catalog: at most one mod per mounted weapon, costing
  points, mass, power and heat or adding cooling, fitting named weapons only, and tuning its
  weapon's damage, refire and range in percent: rapid cycler, overcharger, long barrel (makes its
  weapon heavy) and heat sink. Every mod that changes the fire gives up damage, refire or range.
  Until the builder (shooter#57), people pick a named loadout (`robot::LOADOUTS`: standard,
  heavy, skirmisher, marksman; pyro since shooter#96), sent through the existing build request.
  Since shooter#57 they are where the builder starts from (D2.i70.11).
  Since shooter#169 (owner, 2026-11-26) three of them stand on other locomotion, on the
  mechanics fixtures' geometry: `robo-dog` (four legs, a shotgun; its legs on the interim drive
  like every leg), `rover` (four wheels, the energy rifle: the armed car) and `mini-tank` (two
  flat tracks, the rail gun), each with its own fuel tank and generator; wheels and tracks drive
  and turn them on their own actuators (D2.i74.1). Since shooter#170 a fourth, `steer-car` (the
  rover with its rear wheels on two hinge servos), steers through the servos (D2.i74.1).
  Attachment rules answered by D2.i70.1 and D2.i70.2, cooling superseded by D2.i70.4; the numbers
  remain open as Q2.i70.1 and Q2.i70.2. The defaults above stay shipped until migrated
  (D2.i70.12). The sockets, hardpoints and load budget were migrated by shooter#71; the power and
  heat budgets by shooter#72, which also rebalanced the mods on energy (provisional): a mod costs
  points and mass only and tunes damage, refire, range and energy a shot; rapid cycler 75%
  damage, 65% refire time (half again the energy a second); overcharger 125% damage, 130% refire
  time, 150% energy a shot; long barrel unchanged; the heat sink (code 4, retired) replaced by
  the efficiency coil (code 5: rifle, rail gun, rockets, shotgun; 60% energy a shot, 125% refire
  time, 6 kg, 5 points). Loadouts: the heavy build gains a battery (115 points), the skirmisher's
  shotgun carries the efficiency coil instead of the heat sink, standard and marksman unchanged.
- **Q2.i46.5**: Layout details of the three arenas: topology, destructible pieces, pickup points
  and each map's player capacity (D2.i46.11, D2.i46.12).
  The owner requested larger maps with more corners and rooms to rebuild under cover
  (2026-12-27). This supersedes the earlier sizes below for the playable arenas. The current
  layout adds roofed, two-exit rooms beyond the resupply lanes or at the ends of the halls.
  Their protection comes from solid cover. Dimensions and room counts remain tunable.
  Defaults in use until decided (shooter#48, #82): the map catalog (`shooter_sim::maps`) holds
  two interim greybox maps, the default `greybox-yard` (76 m, a raised walkway, recommending 6 to
  12 players, 14 spawn points; owner request #82) and the 40 m `greybox`, the test
  fixture (2 to 12 players, 13 spawn points); a map's recommended capacity does not change the
  slot count. Since shooter#50 a deathmatch has 12 slots unless the host sets another count per
  match (`SHOOTER_MATCH_IDS=<id>=<map>:<slots>`), bounded by one slot per spawn point of the map;
  no global maximum (D2.i46.12). Since shooter#52 the medium arena is in: `assembly-works`, a
  56 m multilevel robotic assembly factory (owner decisions on #52) built from the arena kit
  (4 to 12 players, 14 spawn points), point-symmetric with mezzanines and a gantry bridge at 3 m
  and crane towers at 5 m; its name, size, layout, pickup and repair anchors and destruction
  candidates (its low cover, barriers and crates) are provisional choices, to be tuned in
  playtests. The yard stays the default. Since shooter#53 the small arena is in: `proving-cell`,
  a 32 m purpose-built combat test cell (owner decisions B and C on #53) built from the same arena
  kit (2 to 6 players recommended, 12 spawn points so the default 12 slots still fit),
  point-symmetric with a 2 m test stage carrying the rail capacitor in the middle, 3 m
  observation galleries along two walls carrying thrusters, a control booth with two doorways in
  two corners and a test bay in two side walls; its name, size, layout, spawn count, pickup and
  repair anchors (in the booths) and destruction candidates (its low cover, open-floor barriers
  and crates) are provisional choices, to be tuned in playtests. Since shooter#151 its layout is
  tuned from deterministic bot playtests (`crates/shooter-sim/tests/proving_cell.rs`: 2 and 6
  fighters on the named legged loadouts, an armed car and an armed tank; its ignored report sums
  five seeds of two minutes): the stage carries a test rig, a 4 m pillar at each corner under a
  lit canopy of ceiling panels at 6 m (the cell's landmark), with the stage's low cover between
  the pillars, and the galleries instrument pipes against the wall; each booth's two blast
  screens moved to cover the lines from its doorways into its back corner while leaving ways
  out at least 2.4 m wide, its generator (the rig's console) in that corner, its spawn point
  between the screens facing the way out and its repair anchor in the open corner between the
  doorways; the passage end's screen moved to leave a 2.5 m way in along the wall (its pipes went
  up to the gallery); each test bay gained a blast screen of its own, the bay open north and
  south along it; the spawn point between a gallery and a booth moved 2.3 m toward the booth;
  bot points were added on the stage, at the bay mouths and in the middle of the passage's lane;
  and bots on wheels or tracks back out when stuck instead of hopping (`shooter_sim::bots`).
  Measured before → after (five seeds): robots stranded at a spawn point (alive 20 s without
  getting 3 m from it) 0 → 0 on legs, 11 → 0 on wheels and 16 → 0 on tracks (the booths and the
  passage end held them); respawns killed within 3 s 0 → 0 everywhere; respawns first hit within
  2 s, 6 on legs, 12 → 11 (the east test bay 3 of 7 → 0); first contact median 6.4 → 3.6 s for
  two on legs and 1.7 → 1.9 s for six; two tracked robots never met before and fight now (0 → 5
  kills, median contact 24.5 s), while six wheeled ones fight less (55 → 26 kills, median
  contact 3.0 → 6.8 s: they back out and turn rather than sit stranded); in the six-fighter
  matches no position other than the open
  floor makes more than a third of the kills (the ramps and the container 34% → 22% on legs; the
  stage and galleries about 1%).
  Performance is unchanged: the simulation 0.30 → 0.31 ms a tick with 6 bots and 0.66 → 0.68 with
  12 (different matches), the native client 2.33 ms a frame on an RTX 3060 Ti either way.
  Capacity is unchanged (2 to 6 recommended, 12 spawn points). Open: wheels do not climb the
  kit's 1:4 ramps on any map (shooter#174; since it they climb both), and two wheeled or tracked bots rarely find each
  other (a skid-steered chassis turns in place slowly, shooter#170); resupply stations came with
  shooter#129 (D2.i123.6). Its white and amber light came with per-map lighting (see below). Captures in
  `docs/captures/151/`.
  **Kit props (owner decision 2026-12-08 on shooter#151: rework the layout so asset-tooling#838's
  props fit rather than skip them):** the container by each of the stage's two corners became an
  assembly line in the same place, the 2 m assembly cradle meeting the stage's corner as the
  container's top did, an assembly arm against it reaching over it and a 1 m conveyor feeding the
  arm (all face to face: with 40 cm slots between them a tracked robot stranded at the lee's spawn
  point), and a second conveyor filling the 1 m slot between the cradle and the stage's ramp (a
  bot stood 6 s in it); a railing guards each gallery's edge at the head of its ramp, and a gantry
  crane head on the rig's canopy over two of its pillars is its hoist (7 m up, out of play). A bot
  point lies west of each assembly line. The ship parts (asset-tooling#839) stay the drydock's:
  none fits the test cell without displacing its tuned cover. Measured before → after (five
  seeds of 120 s): stranded 0 → 0 on every drive; respawns hit within 2 s 11 → 10 (six on legs),
  8 → 9 (wheels), 4 → 4 (steered), 8 → 12 (tracks); first contact median 5.1 → 5.5 s (two on
  legs) and 2.0 → 1.8 s (six); kills by six on legs 84 → 96, the open floor 50% → 44% of them and
  the ramps and raised places 21% → 27%; no position other than the floor makes most of the
  kills. Captures `overview-props.jpg` and `view-assembly-line.jpg`.
  Since shooter#152 the assembly works, the menu's flagship (D2.i154.1), is tuned the same way
  (`crates/shooter-sim/tests/assembly_works.rs`, on the harness the proving cell's playtests
  now share, `tests/playtest`: 4 and 12 fighters on the named legged loadouts, the armed car,
  the armed tank and a mix of the three; its ignored report sums five seeds of two minutes).
  Map ID, size, topology, kit and capacity (4 to 12, 14 spawn points) are unchanged. Changes:
  a 12 m loading ramp climbs from the floor onto each side of the gantry bridge (the bridge's
  own non-grapple way up, beside the mezzanine ramp, the pad and the grapple); each bay wall has
  a second doorway at its far end, so the bay's half behind the first doorway is no dead end;
  that half's blast screen moved to leave 3.9 m and 3.5 m round it and to cover the line from
  the new doorway to the bay's spawn point; the middle bay spawn point moved 4 m west between a
  container and a new blast screen against the bay's back aisle (its old place was hit along
  that aisle); the container by the work platforms now stands against them (it left a 1 m slot
  bots drove chassis into); the spawn point beside the mezzanine ramp moved 4 m off the new
  doorway's mouth; every bay spawn point faces its way out (a chassis turns in place slowly,
  shooter#170: one faced the back wall, one a container 3 m off); bot points were added for
  the new ramp, doorway and aisle, one moved off the ramp. Measured before → after (five seeds,
  4 / 12 fighters): robots stranded at a spawn point 0 → 0 on legs and tracks, 4 / 5 → 0 / 0 on
  wheels, 0 → 0 mixed; respawns killed within 3 s 0 → 0 everywhere; four wheeled robots fight
  (2 → 13 kills, first contact median 35 → 10 s; bays 73% → 58% of their time) and twelve fight
  twice as much (63 → 133 kills); the two middle bay spawn points' respawns first hit within 2 s
  12 of 36 → 2 of 18 at twelve on legs, while all respawns first hit within 2 s stay about the
  same share (on legs 7.3% → 7.8%; wheels and tracks 3% → 6% and 4% → 5%, now that they reach
  each other); first contact median 4.5 → 5.3 s for four and 1.8 → 1.5 s for twelve on legs;
  kills are close and mid range (0–10 m about 70%, 10–20 m 25–30%, beyond 20 m 1–2%, on legs
  both before and after); the open floor makes about 55% of the kills, the bays about 15% (legs)
  to 25%, no other position more than a fifth (the top of crates, cover and containers, and
  jumps, together). Bots seldom climb (bridge, mezzanines and towers 1–2% of their time before
  and after, as on the other maps), so the high ground is judged by sightlines too: from the
  bridge's middle (the rail capacitor) a fighter sees 43% → 42% of the floor within 30 m, the
  bridge's ends 41% → 40%, the mezzanines 25–34%, the tower tops 27% → 26% (sight is mutual:
  as much of the floor can shoot back; the test holds every high place between a sixth and a
  half). Tracks drive up both ramps onto the bridge; wheels do not climb the kit's 1:4 ramps on
  any map (shooter#174) and keep to the floor and bays, whose fights the changes opened to them
  (since shooter#174 they climb onto the bridge by the loading ramp).
  Performance is unchanged: the simulation 0.56 → 0.59 ms a tick with 12 bots on legs
  (different matches), the native client 2.33 → 2.36 ms a frame (RTX 3060 Ti). Since
  asset-tooling#838's props the works reads as an assembly line: the 2 m cradle under the
  bridge is the kit's assembly cradle (the platform block's walkable box), an assembly arm
  reaches into it from the west (its twin from the east) and a 4 m conveyor (1 m, walkable)
  leads north from it under the bridge (its twin south); an assembly arm stands under each
  mezzanine's open end against the bay wall (2.3 m, under the 2.6 m deck); each crane tower's
  mast carries the gantry crane head, its jib reaching back over the work platforms, every part
  beyond the mast's foot above 8.5 m (out of the tower pad's 6.25 m throw; the maps test holds
  it). The props are fixed machinery, not destruction candidates (the kit has no broken
  variants of them). The walkway railing is not placed: its 1.1 m solid proxy would give the
  bridge's and mezzanines' holders cover from the floor, stop the pad's throw over the bridge's
  edge and the drops off the decks, and a railing drawn without its proxy would break "what a
  fighter sees is what it collides with". Measured after (five seeds, 4 / 12 fighters): 0
  stranded and 0 respawns killed within 3 s on every locomotion; on legs first contact median
  4.7 s / 1.8 s, 61 / 240 kills, respawns first hit within 2 s 1 of 80 / 15 of 298 (5%); twelve
  wheeled robots 134 kills; kills 0–10 m about 72%; the sightlines unchanged (bridge middle 43%,
  ends 41%, mezzanines 23–33%, tower tops 26%). Resupply stations came with
  shooter#129 (D2.i123.6) and the cool lighting with per-map lighting (see below). Open: the
  owner's own playtest and visual review. Captures in `docs/captures/152/`.
  Since shooter#55 the large arena
  is in: `drydock`, an 80 m repurposed spaceship shipyard (D2.i55.1) built from the same arena
  kit (8 to 12 players recommended, 14 spawn points, all on the ground), point-symmetric: two
  identical docked ships head to tail either side of a 32 m central corridor, each hull 12 m
  wide and 56 m long from the kit's hull modules (no interiors) with a walkable 4 m foredeck and
  a raised 6 m stern deck carrying thrusters; a 4 m dock gantry along each hull with a 16 m ramp
  at either end and two gangways onto the foredeck; a 12 m outer lane behind each hull with a
  jump pad onto the foredeck; masts for the grapple; an 8 m crane pylon in the corridor's middle
  with the rail capacitor at its foot. Its name, size, hull heights, layout, spawn count, pickup
  and repair anchors (under the gantries and in the outer lanes) and destruction candidates (its
  low cover, floor barriers and crates) are provisional choices, to be tuned in playtests.
  Since shooter#153 the drydock follows D2.i55.2's hybrid symmetry and is tuned the same way as
  the other two (`crates/shooter-sim/tests/drydock.rs` on the shared harness: 8 and 12 fighters
  on the named legged loadouts, the armed car, the armed tank and a mix of the three; its
  ignored report sums five seeds of two minutes). Map ID, size, kit, footprint, lanes and
  capacity (8 to 12, 14 spawn points) are unchanged; the dock floor, spawn points, pickups and
  repair anchors stay point-symmetric, the ships do not. The west ship (the freighter) keeps the
  shipped hull (every existing route fixture is on it): a long flat foredeck and a high blunt
  6 m stern castle, now also thrown onto by a second jump pad in its outer lane (18 m/s up, 13.35
  since D2.i58.1's gravity;
  by the wall, off the line bots walk down the lane, which first threw them up by chance), its
  stern deck's non-grapple way besides its ramp. The east ship (the cutter) is new on the
  same 12 m by 56 m footprint: a 2 m prow step, 16 m long, across its bow, an 8 m ramp up from
  it onto the foredeck, and the step meets its gantry's bow ramp at 2 m (a way onto the hull
  from the corridor besides the gantry's top, which tracks drive); a narrow 6 m bridge
  midships, 8 m long and 4 m wide, an 8 m ramp up onto it at either end, with the thrusters, a
  mast and a 2 m bulkhead along its outer side; a rib, a generator and a mast on its after deck;
  its gangways land before and beside the bridge, and its gantry's cover is stacked crates and
  two barriers (the freighter's: two low covers); its outer lane's pad throws onto the foredeck
  before the bridge. Without the bulkhead the bridge saw 29% of the dock floor within 40 m
  against the stern deck's 18% (it looked down the whole outer lane, the covered flank past
  the corridor's long lines); with it both 6 m decks see 18%, the foredecks 19% and 24%, the
  gantries 23% and 19%, the prow step 21% (the test holds each between a tenth and a half and
  each ship's place within 10 points of its twin's). The crane pylon no longer cuts the line
  between the two 6 m decks: the cutter's bridge lies midships, past its line, and the two
  answer each other across the corridor, about 45 m, the dock's long precision duel (the test
  holds that instead). Spawn points: the corridor one north of its container faces the open
  corridor (it faced the container 2 m off), the one behind the barrier faces south along it,
  the one in the pylon's lee faces north-west past the pylon, the outer lane ones face north-east
  and south-east past their containers, and the stern lane one stands 1.7 m clear of its
  container (a chassis turning in place caught on it; a skid-steered chassis turns in place
  slowly, shooter#170). Measured before → after (five seeds, 8 / 12 fighters): robots stranded
  at a spawn point 0 → 0 on legs, tracks and mixed builds, 4 / 4 → 1 / 1 on wheels (the stern
  lane's spawn pair, #170); respawns killed within 3 s 0 → 0 everywhere; respawns first hit
  within 2 s on legs 9 of 191 → 6 of 194 and 23 of 336 → 14 of 328; wheeled robots fight more
  (eight 78 → 100 kills, twelve 118 → 194); first contact median on legs 3.7 →
  3.2 s and 1.8 → 2.5 s; kills are close and mid range (0–10 m 60–70%, 10–20 m 30–40%, beyond
  20 m 1–3%, before and after); the corridor and the end lanes make about a third of the kills
  each, the outer lanes 5–13%, fights on cover, crates and containers or in the air 12–29%.
  Bots seldom climb (hull
  tops and gantries 0–2% of their time before and after, as on the other maps), so the high
  ground is judged by sightlines and the route fixtures (`tests/moves.rs`): the freighter's stern pad, the cutter's prow, bridge and pad. Tracks drive up the
  cutter's prow onto its foredeck and up its bridge; wheels do not climb the kit's 1:4 ramps on
  any map (shooter#174; since it they climb the gantries' and the bridge's). Performance is unchanged: the simulation 0.53 → 0.55 ms a tick with 12
  bots on legs (different matches), the native client 2.45 → 2.38 ms a frame on an RTX 3060 Ti
  (the profile run, a median of repeated runs: within their noise). Since asset-tooling#839's
  spacecraft props the ships read apart and as spacecraft: the cutter's lower hull course is the
  livery plate (the plain plate's box) and its bridge carries the window band along its corridor
  edge (only its 30 cm sill collides: the bridge and the freighter's stern deck still see
  18% of the floor within 40 m each); an engine nozzle cluster stands against each stern end (4 m wide
  and 2 m deep, leaving 2.5 m to the stern lane's container) and a pair of docking clamps
  midships against each hull in its outer lane, clear of the pads' throws and of the grapple
  lines from the lane to every mast (at the bow mast's line a clamp, 4 m against the 2 m side,
  caught the route fixture's fighter reeled up). They
  are fixed props, not destruction candidates. Measured before → after on the same harness
  (five seeds, 8 / 12 fighters): 0 → 0 stranded on legs, tracks, the steer-car and mixed
  builds, 1 / 2 → 1 / 2 on wheels (the corridor's north spawn pair, unchanged, shooter#170); 0
  respawns killed within 3 s; on legs 156 → 131 and 270 → 244 kills over 194 → 170 and
  328 → 303 lives (in an earlier run with the clamps further aft 156 and 260: bot noise of
  about a tenth), first contact median 3.2 → 3.7 s and 2.5 → 2.4 s; wheels 94 → 101 and
  217 → 220 kills, tracks 127 → 118 and 246 → 249. Open: resupply stations came with shooter#129 (D2.i123.6); the expansive shipyard light came with per-map
  lighting (see below); the owner's own
  playtest and visual review. Captures in `docs/captures/153/`.
  Per-map lighting (shooter#151, #152, #153; presentation only, nothing in the simulation):
  each kit-built map has its own light (`shooter_client::scene::Lighting`, by map ID) in the
  match, the menu's live view and the `arena_views` captures, on render-engine and the lite
  renderer alike; the greybox maps, drawn in the arena kit since 2026-12-31, take the works'. The proving cell is a white key almost
  straight down, a warm-white fill and an amber sky over the open roof; the assembly works a
  blue-white sun, a steel-teal fill and sky and a thin cool haze past 20 m; the drydock a
  strong warm sun at 43°, a high bright blue sky and an atmospheric haze past 40 m (a quarter
  at most, about 6% at 80 m). Every sun comes from the north or the south, so the east and
  west halves (the drydock's two ships) are lit alike, and the robots stay as readable as
  before. The simplest options, the owner's to revisit: no fixed arena lamps, and render-engine's linear fog as the haze.
  Frame times unchanged (native 2.3-2.4 ms
  on an RTX 3060 Ti). Captures in `docs/captures/lighting/`.
- **Q2.i70.1**: The numeric budgets of the beta contract: the build-point cap, the technical
  part-count ceiling, each part's points, mass and health, motor torque and speed, the core's
  capacity and regeneration, battery capacity, action energy costs and cooldowns, and penetration
  values (D2.i70.1, D2.i70.3, D2.i70.5, D2.i70.8). Implementations record provisional defaults
  here; none is owner-approved.
  Defaults in use until decided (shooter#71, `shooter_sim::robot::BETA`): 120 build points and
  a ceiling of 32 parts. Points: chassis 10, 20 and 30 by size, beams 2 and 3, hinge 5, rotor 6,
  core 10, sensor 5, leg 7, wheel 6, track 12, armor plate 4; the weapons and mods keep their
  shipped points. Energy since shooter#72 (`shooter_sim::energy`, milli-unit fixed point): the
  core stores 100 and regenerates 24 a second (0.4 a tick); a battery (`robot.battery`, 20 × 40 ×
  20 cm, 20 kg, 5 points) stores 60. Activations: rifle bolt
  2, rail shot 30, rocket 20, grapple hook 10, blade swing 5, shotgun blast 12, laser 0.6 and
  flamethrower 0.5 a tick; cooldowns are the weapons' shipped refire times.
  Part damage since shooter#56 (`shooter_sim::damage`): component health chassis 120, 160 and
  200 by size, beams 50 (short) and 60 (long), hinge and rotor 40, core 100, battery 60, sensor
  30, leg 70, wheel 50, track 90, armor plate 120, light weapons 40 and heavy ones (rail gun,
  rocket launcher) 60. Penetration, the share of a strike's damage an armor plate passes to the
  part behind it: rail gun 50 %, energy rifle and laser 20 %, every other weapon 0. The weapons'
  damage is unchanged (rifle 12, rail 85, rocket splash up to 100 within 3 m, pellets 9, laser
  2 and flame 3 a tick, blade 50); the old 200 fighter health is gone.
  Since shooter#89 (D2.i89.1) there is no core: 110 build points (120 less the core's 10, so every
  build keeps its headroom); the root chassis stores the core's 100 and regenerates its 24 a
  second (other chassis sections nothing); chassis health 270, 290 and 310 by size (was 120, 160
  and 200), within the (255, 318] that keeps a front rail kill at four unmodded hits (85) or three
  overcharged ones (106), as when the chassis and then the core (100) had to break. A rail
  capacitor kill (127 a hit) now takes three hits instead of two.
  Since shooter#128 (D2.i123.1–4): the root chassis stores 100 electricity and regenerates
  nothing; a fuel tank (`robot.fuel-tank`, 20 cm cube, 1 kg, 3 points, health 60, a socket on
  top) stores 1000 fuel; a generator (`robot.generator`, 20 cm cube, 1 kg, 5 points, health 50)
  burns at most 12 fuel a second (0.2 a tick) into 2 electricity each (24 a second, the former
  regeneration), only into room there is. Both are light so the shipped movement stays as it
  was. Every named loadout and fixture carries them on its chassis' roof beside the sensor (the
  generator on the tank), so the build points rose by their 8 to 118 and every build keeps its
  headroom. A motor draws its rated draw (unchanged: leg 4, wheel 2, track 3, hinge 1, rotor 2
  a second) scaled by its work (a stride's length, a rate against the top rate, a servo angle
  off centre against a quarter turn) and, for locomotion, by the robot's mass against 200 kg;
  in the match the locomotion pays for the drive's walk at a walk's or sprint's share of a
  sprint (the standard robot's two legs: about 4.7 a second walking, 6.7 sprinting), nothing
  standing or airborne.
  Since shooter#174 a wheel's motor gives at most 60 N·m (was 30, a track road wheel's 60) and
  a wheel's tyre has friction 1.5 (1.0 against the arena's 0.5, averaged; tracks and feet keep
  1.0), tuned to the match's 18 m/s² gravity: four such wheels push the armed car (254 kg) up the
  arena kit's 1:4 ramps (it needs about 1100 N; 30 N·m gave about 670 and it stalled half a metre
  up), short of lifting its front wheels on a launch (its 80 cm tall chassis stands on a 40 cm
  wheelbase), and the tyre keeps those unloaded front wheels gripping rather than spinning. The
  draw is unchanged (by work and load, not by the motor's torque).
  Since shooter#58 (D2.i58.1) the motor gives 33 N·m under 9.84 m/s², and since shooter#170
  (2026-12-07) the tyre's friction is 0.8: at 1.5 a skid-steered car (the interceptor, the
  rover) could not turn on the spot at all, and 50–60 N·m brought back wheelies, climbing
  dummies and walls and veering. Measured (flat ground, from rest): rover and interceptor top
  3.6 m/s, 80 % in 1.25–1.5 s, a 90° turn on the spot in about 2 s, a 1.7 m radius at speed;
  the steer-car turns 9 m wide at speed (4 m on the 1.5 tyre); tracks 90° in 0.7 s. Wheels'
  top rate and speed are unchanged. Since D2.i170.1 (shooter#170) wheels have traction control
  and a top rate of 28 rad/s (about 5 m/s).
- **Q2.i170.1**: Whether wheels may get traction control to reach Q2.i58.1's 5–6 m/s
  (shooter#170): raising their rate alone spun them up from rest on the 1:4 ramps and slid the
  cars off. A, traction control on the motors, then a rate toward ~28 rad/s; B, chassis and
  wheel geometry first (shooter#183); C, keep 3.6 m/s wheels. Answered 2026-12-07 by D2.i170.1
  (A).
- **Q2.i70.2**: The predetermined chassis sizes and their costs, and whether the 20 cm socket cell
  is final (D2.i70.1).
  Defaults in use until decided (shooter#71): a 20 cm cell; chassis sections of 20 × 40 × 80,
  40 × 40 × 80 and 40 × 60 × 80 cm (28, 40 and 52 sockets); beams of 20 × 20 × 40 and 80 cm.
  Orientations are binary angles (65 536 a turn, so quarter, eighth and finer binary turns are
  exact) in one canonical yaw-pitch-roll form; a footprint turns with the yaw's nearest quarter
  turn and may overhang its face's edge. Overlaps are checked per face, not between parts in
  space.
- **Q2.i70.3**: Repair targeting and range: the module's radius, the target-selection gesture, the
  repair rate, energy cost and cooldown, and whether incoming damage interrupts a repair
  (D2.i70.9).
  The gesture (a quick-selection menu) and the interruption (direct hits pause it) were decided
  2026-11-14 (D2.i70.9). Provisional defaults in use until tuned (shooter#61): a 60-unit (0.6 m)
  radius from the module's centre to the part's box; one health point every 6 granted ticks
  (10 a second); 250 milli-units a tick of work (15 energy a second), asked whole each tick, no
  separate cooldown; a 45-tick (0.75 s) pause on a direct hit, started over by each further hit.
  The menu's default binding is R (the wheel or Q/E move through it while open; no gamepad
  default yet).
- **Q2.i70.4**: The details of first-come-first-served energy requests: how requests in the same
  tick are ordered, how continuous motor draws and one-off activations share a tick, and whether
  a request can be granted in part (D2.i70.3).
  Defaults in use until decided (shooter#72): every robot has its own pool, so robots never
  compete; a robot's requests are granted in the order its tick resolves them, a thruster jump
  (during movement), then the blade swing, then the gun (a refused swing leaves the gun its
  turn); regeneration follows every request of the tick. A request is granted whole or refused,
  never in part, and a refused one costs nothing and spends no cooldown. Motor draw (shooter#73)
  and repairs (shooter#61) are not ordered yet.
  Since shooter#61 a repair asks after the gun and after every hit of the tick has landed (a
  rocket or pellet that pauses it lands first), then the motors ask, then the pool regenerates;
  a refused repair tick does no work and waits for the next.
  Since shooter#128 the motors ask first (the locomotion's walk as one request, then the joints
  in part-ID order), so a refused walk is known before the movement drive; then the thruster
  jump, the hook, the swing, the guns and the repair as before; the generators run after every
  request of the tick.
- **Q2.i70.5**: Impact thresholds: the speed, impulse and fall heights at which collisions start to
  damage, how damage scales above them, and the battery blast's radius and damage (D2.i70.3,
  D2.i70.10).
  Defaults in use until decided (shooter#56): a destroyed battery's blast reaches 80 units
  (0.8 m) from its centre and deals 40 there, falling off linearly to nothing at its edge, to
  every connected part of every robot within reach; it pushes nothing.
  Since shooter#75 (`shooter_sim::impact`): an impact damages from a one-step velocity change
  of 20 m/s (above a slide's 15 m/s and the bots' landings in the shipped maps, at most about
  18 m/s measured; about a 10 m fall, a broadside ram at 20 m/s each), dealing 20 for every
  metre a second above it, rounded down, to the one part struck (a 30 m fall breaks a leg, a
  60 m fall onto a legless chassis kills). The grapple's pull (up to 24 m/s) can reach it: a
  robot reeled into a wall at nearly top speed takes a little damage. Since shooter#58's
  9.84 m/s² (D2.i58.1) the threshold stays 20 m/s: a fall needs about 20 m, and the reel's
  17.7 m/s no longer reaches it.
- **Q2.i70.6**: Performance limits: parts per robot, articulated bodies and active debris per match,
  debris lifetime, and the representative multi-robot scenes they are measured on (D2.i70.1,
  D2.i70.5, D2.i70.10).
  Defaults in use until decided (shooter#75, `shooter_sim::mechanics`): at most 16 pieces of
  debris at once per match (the oldest retires first), each retiring 5 s after it came off or
  after lying still (under 5 cm/s and 0.5 rad/s) 1 s, or when it falls out of the arena or its
  robot respawns; only parts of 12 kg or more (with their mod) become debris. Measured on twelve
  standard robots shedding their weapons once a second each (native, release, `collisions --
  --ignored`): about 0.46 ms a tick with them shattered and about 0.61 ms with them as debris,
  the budget full throughout.
- **Q2.i74.1**: How robots move once the interim movement drive goes (D2.i70.5, D2.i70.7): what
  keeps a legged robot standing and walking on its actuators alone, given that nothing may
  auto-correct a build and sophisticated self-balancing is later. Measured on physics-engine
  without the drive (shooter#74, the match's 18 m/s², feet on the floor with the gaits'
  friction): five of the six named loadouts (two legs under a 20 cm deep chassis, the guns on
  its front) tip onto their faces within two seconds standing still, and all six, and the
  biped fixture, fall when they walk; the bipeds also fall turning on the spot; the robo-dog
  walks about 0.35 m/s at Earth's gravity but a few centimetres a second at 18 m/s²; the car
  rolls about 2 m/s; the tank fixture's tracks spin free under a hull resting on the floor
  (shooter#58's ground-clearance note). Longer feet (60 cm) let four of the six loadouts stand
  but not walk. Options include: a leg module with an ankle and a simple stance controller of
  its own; named loadouts on four legs, wheels or tracks; the drive kept for legs only; or
  movement stats derived from the actuators' commands. Until decided the drive stands and the
  layouts drive the actuators under it.
  Answered 2026-11-17 by D2.i74.1 (option D: a leg balance assist plus retuned loadouts).
- **Q2.i58.1**: What speed and feel physical legs should aim for, given the match's gravity
  (shooter#58): at 18 m/s² experiments kept quadrupeds to about 1 m/s and bipeds fell within a
  second. Options: A, a lower gravity (toward 9.8 m/s²) with stronger leg motors; B, keep
  18 m/s² and accept slow, fragile legs; C, keep the interim drive for legs through beta.
  Answered 2026-11-26 by D2.i58.1 (A, 9.81 m/s²), refined 2026-12-05 (hybrid assisted
  physical/arcade mobility).
- **Q2.i58.2**: Whether the legged assist may be a chassis force, since actuator-only legs
  measured at 9.84 m/s² (`tests/leg_gate.rs`, shooter#206) walk 0.1–0.4 m/s, barely turn or back
  up, and bipeds topple within about 2 s. Options: A, keep the shipped drive as the hybrid
  assist, gated and scaled by the actual legs; B, a chassis uprighting torque only; C, keep
  D2.i74.1 strictly and research gaits. Answered 2026-12-07 by D2.i58.2 (A).
- **Q2.i73.2**: Whether the legged assist should follow the way the legs are mounted (shooter#73):
  a robo-dog with every leg turned a quarter walked straight ahead at full speed, as if mounted
  right. Options: A, move along the legs' average stride direction (cancelling legs carry
  nothing); B, scale the assist by how well the legs' strides line up with forward; C, accept
  that leg yaw does not matter to the assist. Answered 2026-12-08 by D2.i73.2 (A).
- **Q2.i60.1**: Arena destruction balance: which placeables of each map break, their health, what
  damages them and how much, and whether a broken one ever comes back within a round (D2.i46.11;
  shooter#60 leaves pieces and thresholds to map and content balance).
  Defaults in use until decided (shooter#60, `shooter_sim::scenery`): each kit-built map's marked
  destruction candidates break (its low cover, barriers and crates; a door once a map places one),
  except a candidate another module rests on (the lower crate of a stack), which carries it.
  Health: low cover 150, a barrier 250, a crate 60, a door 200. Every weapon damages them as it
  damages a robot part it meets first: hitscan and pellets that stop on one, the flame on the one
  it stops on, a blade swing that strikes no robot, a rocket's blast by the nearest point of its
  pieces with the robots' falloff (100 at the blast, nothing at 3 m); a battery's blast does
  not. Broken is final for the round (deaths and respawns keep it); a new round restores every
  placeable. Answered 2026-12-08 by D2.i60.1 (A, the defaults as decided).
- **Q2.i123.1**: The builder's rotation UI (the owner's Question 12 on shooter#123): a visible
  three-axis gizmo, or a keyboard, numeric and auto-align workflow (D2.i123.11). That snapping
  must be reliable and parts rotatable about all three axes is decided; the presentation is not.
  The recommendation offered with the question (B) was not selected and is not an owner choice.
  Until decided the shipped gestures stay (D2.i70.11). Implementation: shooter#124.
- **Q2.i123.2**: The numbers behind D2.i123: energy and fuel capacities, generation and recovery
  rates, the weapon-family salvo cap and interval (rockets), refill durations, self-destruct blast
  damage, the pacing reductions and their balance (D2.i123.1–D2.i123.10). Measured baselines and
  playtests set them (shooter#128 to shooter#133); implementations record provisional defaults
  here, none owner-approved. Provisional (shooter#127): the rocket launchers' family salvo limit
  is at most 1 launch per tick per robot and 6 ticks (0.1 s) between launches, so a pod of four
  staggers over 18 ticks (`Weapon::salvo`); every other family has none. Provisional
  (shooter#132): a gun's convergence cone is 10° about its mount (`aim::CONVERGENCE_COS`),
  precision aim zooms 2× (the field of view's half-angle tangent halved, eased over 0.12 s) and
  slows the mouse to half; the scope is a shaded square sight with cross hairs; no optics module
  changes the zoom yet. Provisional (shooter#130): an electric root chassis stores 100
  electricity and a combustion one nothing; a generator makes 2 electricity a fuel on an electric
  chassis and 1 on a combustion one; a combustion drive burns as much fuel a tick as an electric
  one draws electricity; the flamethrower burns 0.5 fuel a tick (its former electricity cost);
  the engine is 20 × 40 × 20 cm, 1 kg, 5 points and 60 health; the combustion chassis copy the
  electric ones' sizes, mass, points and health. Provisional (shooter#58, D2.i74.1): a wheel's top
  rate 20 rad/s (was 12; about 3.6 m/s on its 18 cm sphere; 28 since D2.i170.1), a track's
  25 rad/s and 60 N·m (were 12 rad/s and 40 N·m; about 3.5 m/s on road wheels of 14 cm with the
  4 cm clearance), legs unchanged. Provisional (shooter#131, D2.i123.10): the self-destruct counts down 3 s
  (`destruct::COUNTDOWN_TICKS`); its blast deals 1 a 10 fuel in the connected tanks plus 1 a
  unit of charge in the connected batteries (a full tank 100, a full battery 60), at most 300,
  at its centre, falling off linearly to nothing at 1.5 m plus 1 cm a point of damage (at most
  4.5 m; a full standard build 100 within 2.5 m, a full heavy 160 within 3.1 m), no knockback.
  Provisional (shooter#170): the hinge servo gives 150 N·m (was 40; at 40 a steered wheel's tyre
  under the match's gravity turned it off its angle and folded the leading wheels in reverse);
  the presets steer at 15 % of a quarter turn, about 13.5° (`bindings::STEER`; at 30° the
  steer-car's 40 cm wheelbase pulled about the match's gravity sideways at its top speed); a
  joint carrying only locomotion keeps its whole mass on its output and collides as its outer
  eighth.
- **Q2.i133.2**: Whether sprint, slide and the air jump stay (D2.i123.7; shooter#133): A, keep
  sprint and drop the slide and the air jump; B, keep sprint and slide and drop the air jump; C,
  keep all three; D, drop all three. Answered 2026-12-07 by D2.i133.2 (A).
- **Q2.i123.3**: Whether holding a resupply interaction locks the robot's ordinary movement or
  firing (D2.i123.6). Not prescribed until assessed in shooter#129. Default in use since
  shooter#129 (the simplest option, open for playtests): nothing is locked; a robot that moves or
  is pushed off a station just leaves its reach.
- **Q2.i133.1**: Which weapon-handling levers should make the pace more deliberate (D2.i123.7;
  shooter#133): A, movement accuracy (shots spread with speed and while airborne, settling within
  about 0.3 s of standing); B, a 0.2–0.4 s handling time before a newly held copy fires; C,
  slower refire or a longer time to kill (needs an approved target, Q2.i123.2); D, none beyond
  the chassis turn cap. Answered 2026-12-07 by D2.i133.1 (A).
