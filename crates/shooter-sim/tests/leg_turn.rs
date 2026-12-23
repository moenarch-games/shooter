//! Every legged blueprint turns its whole chassis to a new aim at 120° a second or faster,
//! standing and walking, whatever it carries.

use shooter_sim::robot::BLUEPRINTS;
use shooter_sim::session::LOCAL_PLAYER;
use shooter_sim::{Arena, Intent, Session};

/// Ticks a quarter turn at 120° a second takes.
const QUARTER_TICKS: u32 = 45;

#[test]
fn every_legged_blueprint_turns_at_least_120_degrees_a_second() {
    let mut legged = 0;
    for blueprint in &BLUEPRINTS {
        for forward in [0, 1] {
            let mut session = Session::new(Arena::greybox()).unwrap();
            assert!(session.configure(LOCAL_PLAYER, blueprint.build));
            let start = session.local().heading();
            let turn = |session: &mut Session, yaw, forward| {
                let intent = Intent {
                    yaw,
                    forward,
                    ..Intent::IDLE
                };
                let input = session.with_preset(0, intent);
                session.tick(input).unwrap();
            };
            for _ in 0..30 {
                turn(&mut session, start, 0);
            }
            if session.local().traction().legs == 0 {
                continue;
            }
            legged += 1;
            for _ in 0..QUARTER_TICKS {
                turn(&mut session, start.wrapping_add(16_384), forward);
            }
            // Within 5° of it: the last degrees ease in.
            let turned = session.local().heading().wrapping_sub(start);
            assert!(
                turned.abs_diff(16_384) < 910,
                "{} (forward {forward}): {turned} of 16384",
                blueprint.name
            );
        }
    }
    assert!(legged > 20, "{legged}");
}
