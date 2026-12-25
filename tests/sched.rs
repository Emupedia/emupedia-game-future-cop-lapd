//! Who runs next in the browser (`host::sched`).

use fcop::host::sched::{Next, Scheduler};

#[test]
fn ready_tasks_run_in_the_order_they_became_ready() {
    let mut s = Scheduler::new();
    let (a, b) = (s.add(), s.add());
    assert_eq!(s.next(0.0), Next::Run(a));
    s.yield_now(a);
    assert_eq!(s.next(0.0), Next::Run(b));
    assert_eq!(s.next(0.0), Next::Run(a));
    assert_eq!(s.next(0.0), Next::Idle);
}

#[test]
fn a_sleeper_runs_only_after_its_time() {
    let mut s = Scheduler::new();
    let a = s.add();
    s.next(0.0);
    s.sleep(a, 10.0);
    assert_eq!(s.next(5.0), Next::SleepUntil(10.0));
    assert_eq!(s.next(10.0), Next::Run(a));
}

#[test]
fn notify_wakes_every_waiter_on_that_signal_only() {
    let mut s = Scheduler::new();
    let (a, b, c) = (s.add(), s.add(), s.add());
    for _ in 0..3 {
        s.next(0.0);
    }
    s.wait(a, 1, None);
    s.wait(b, 1, Some(100.0));
    s.wait(c, 2, None);
    s.notify_all(1);
    assert_eq!(s.next(0.0), Next::Run(a));
    assert_eq!(s.next(0.0), Next::Run(b));
    assert!(!s.timed_out(b));
    assert_eq!(s.next(0.0), Next::Idle);
}

#[test]
fn a_wait_with_a_deadline_ends_by_time() {
    let mut s = Scheduler::new();
    let a = s.add();
    s.next(0.0);
    s.wait(a, 1, Some(7.0));
    assert_eq!(s.next(1.0), Next::SleepUntil(7.0));
    assert_eq!(s.next(8.0), Next::Run(a));
    assert!(s.timed_out(a));
}
