//! The browser's frame rate when the player has chosen none: the display's (`fps::matching`).

use fcop::platform::fps::matching;

#[test]
fn a_display_gets_its_own_rate() {
    assert_eq!(matching(60.0), 60);
    assert_eq!(matching(144.0), 144);
    // as browsers measure them
    assert_eq!(matching(59.94), 60);
    assert_eq!(matching(143.86), 144);
}

#[test]
fn a_rate_that_is_no_choice_takes_the_next_below() {
    assert_eq!(matching(90.0), 75);
    assert_eq!(matching(360.0), 300);
}

#[test]
fn a_slow_or_unknown_display_keeps_the_games_rate() {
    assert_eq!(matching(50.0), 0);
    assert_eq!(matching(0.0), 0);
    assert_eq!(matching(f64::NAN), 0);
}
