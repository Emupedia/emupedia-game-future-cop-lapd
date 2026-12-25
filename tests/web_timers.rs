//! The browser's multimedia timers after time away (`misc::next_period`).

use fcop::platform::misc::next_period;

#[test]
fn a_timer_a_little_late_catches_up_one_by_one() {
    // period 5 of 10 ms done, 80 ms gone by: the sixth is 20 ms late
    assert_eq!(next_period(5, 80, 10), 6);
}

#[test]
fn a_timer_far_behind_skips_what_it_missed() {
    // ten minutes away: not 60,000 calls, only the one due now
    assert_eq!(next_period(5, 600_000, 10), 60_000);
}

#[test]
fn a_slow_timer_is_not_skipped_ahead_of_time() {
    assert_eq!(next_period(3, 3_000, 1_000), 4);
}
