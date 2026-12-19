//! Exercise the real robot, camera and collision together for each playable blueprint.
use render_engine::glam::Vec3;
use shooter_client::camera::{Follow, HIDE_WITHIN, Precision, clear_reach};
use shooter_client::scene::METRES_PER_UNIT;
use shooter_sim::{Arena, Intent, Piece, Session, physics::Vec3i, robot::BLUEPRINTS};

fn course() -> Arena {
    let mut arena = Arena::greybox();
    arena.spawn = Vec3i::new(0, 0, -600);
    arena.spawn_yaw = 0;
    arena.pieces.clear();
    arena.posts.clear();
    arena.pads.clear();
    // A one-metre throat between staggered walls, followed by a low step.
    for sign in [-1, 1] {
        arena.pieces.push(Piece::Block {
            center: Vec3i::new(150 * sign, 150, 100 * sign),
            half: Vec3i::new(100, 150, 200),
        });
    }
    arena.pieces.push(Piece::Block {
        center: Vec3i::new(0, 10, 500),
        half: Vec3i::new(220, 10, 100),
    });
    arena
}

#[test]
fn drive_through_the_throat_over_the_step_and_back() {
    for blueprint in BLUEPRINTS.iter().filter(|b| !b.over_budget) {
        let name = blueprint.name;
        let mut session = Session::new(course()).unwrap();
        assert!(session.configure(0, blueprint.build), "{name}");
        let mut follow = Follow::default();
        for (forward, goal) in [(1, 750.), (-1, -500.)] {
            let mut climbed = false;
            for _ in 0..420 {
                session
                    .tick(session.with_preset(
                        0,
                        Intent {
                            forward,
                            ..Intent::IDLE
                        },
                    ))
                    .unwrap();
                let [x, y, z] = session.local().feet();
                let eye = Vec3::from(session.local().eye()) * METRES_PER_UNIT;
                let at = follow.shoulder(Some(&session.world), eye, Vec3::Z, 1. / 60.);
                assert!(
                    at.distance(eye) >= HIDE_WITHIN
                        && clear_reach(&session.world, eye, at) + 0.002 >= at.distance(eye),
                    "{name} {eye} {at}"
                );
                let pivot = Vec3::from(session.local().center()) * METRES_PER_UNIT;
                let shot = shooter_sim::aim::aimed(
                    &session.world,
                    session.local().eye(),
                    None,
                    0,
                    0,
                    shooter_sim::physics::BodyId(shooter_sim::arena::FIRST_PLAYER_BODY),
                    |id| id.0 < shooter_sim::arena::FIRST_PLAYER_BODY,
                    [],
                );
                let target = Vec3::from(shot.target.end) * METRES_PER_UNIT;
                let view =
                    follow.combat_view(at - pivot, (target - at).normalize(), Precision::default());
                for point in [pivot, target] {
                    let screen = view
                        .project(pivot, point, 1280, 720)
                        .expect("in front of camera");
                    assert!(
                        (0.0..1280.).contains(&screen.x) && (0.0..720.).contains(&screen.y),
                        "{name} {point} {screen}"
                    );
                }
                climbed |= (430.0..570.0).contains(&z) && y > 18.;
                if (z - goal) * f32::from(forward) >= 0. {
                    assert!(climbed && x.abs() < 10., "{name} {x} {y} {z}");
                    break;
                }
            }
            let feet = session.local().feet();
            assert!(
                (feet[2] - goal) * f32::from(forward) >= 0.,
                "{name} {feet:?} toward {goal}"
            );
        }
    }
}
