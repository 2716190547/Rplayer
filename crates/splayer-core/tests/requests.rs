use serde_json::Value;
use splayer_core::{
    queue::{Action, Navigation, Queue},
    requests::{Failure, Recovery, Requests},
};

#[test]
fn replay_p0_02_loads_errors_and_ended() {
    let mut queue = Queue::new(vec![("A", "low"), ("B", "high"), ("C", "low")], 0);
    let mut requests = Requests::default();
    let mut loads = Vec::new();
    let mut plays = 0;
    let mut endings = 0;
    for line in include_str!("../../../docs/specs/p0-02.jsonl").lines() {
        let row: Value = serde_json::from_str(line).unwrap();
        let input = row["input"].as_str().unwrap();
        if let Some(id) = input.strip_prefix("select ") {
            let i = (0..queue.len())
                .find(|i| queue.get(*i).unwrap().0 == id)
                .unwrap();
            queue.select(i);
            let load = requests.select();
            loads.push(load);
            // 后半段宿主不再延迟完成回调。
            if loads.len() > 3 {
                assert!(requests.loaded(load));
            }
            assert_eq!(queue.current().unwrap().1, row["trackId"]);
        } else if let Some(number) = input.strip_prefix("loaded #") {
            let i = number.parse::<usize>().unwrap() - 1;
            if requests.loaded(loads[i]) {
                plays += 1;
            }
            assert_eq!(row["plays"], plays);
            assert_eq!(row["queueItemId"], queue.current().unwrap().0);
        } else if input.starts_with("sourceError #2") {
            assert_eq!(
                requests.failed(loads[1], Failure::Exhausted, queue.len(), 3100),
                Recovery::Ignore
            );
            // 旧版错误地从 C 跳到了同文件的 A。
            assert_eq!(row["queueItemId"], "A");
            assert_eq!(queue.current().unwrap().0, "C");
        } else if input == "ended #4" {
            endings += 1;
            if requests.ended(loads[3]) {
                assert_eq!(queue.navigate(Navigation::Ended, |_| 0), Action::Load(1));
                let load = requests.select();
                loads.push(load);
                assert!(requests.loaded(load));
            }
            assert_eq!(queue.current().unwrap().0, "B");
        } else if input == "cold" {
            assert_eq!(row["queueItemId"], queue.current().unwrap().0);
            assert_eq!(queue.current_index(), Some(2));
        }
    }
    assert_eq!((plays, endings, loads.len()), (1, 3, 6));
}

#[test]
fn an_expired_url_can_refresh_only_once_and_old_attempts_are_inert() {
    let mut r = Requests::default();
    let a = r.select();
    let Recovery::Load(b) = r.failed(a, Failure::Alternative, 3, 0) else {
        panic!()
    };
    assert_ne!(a, b);
    assert_eq!(a.selection(), b.selection());
    assert!(!r.loaded(a));
    assert!(r.loaded(b));
    assert!(!r.loaded(b));
    let Recovery::Load(c) = r.failed(b, Failure::Expired, 3, 50) else {
        panic!()
    };
    assert!(!r.ended(b));
    assert_eq!(r.failed(b, Failure::Exhausted, 3, 80), Recovery::Ignore);
    assert!(r.loaded(c));
    assert_eq!(
        r.failed(c, Failure::Expired, 3, 90),
        Recovery::WaitUntil(1090)
    );
    assert_eq!(r.failed(c, Failure::Expired, 3, 91), Recovery::Ignore);
    assert!(!r.skip_due(c, 1089));
    assert!(r.skip_due(c, 1090));
    assert!(!r.skip_due(c, 1091));
}

#[test]
fn stop_or_reselect_cancels_delayed_skip_and_success_clears_the_streak() {
    let mut r = Requests::default();
    let a = r.select();
    assert_eq!(
        r.failed(a, Failure::Exhausted, 2, 0),
        Recovery::WaitUntil(1000)
    );
    let b = r.select();
    assert!(!r.skip_due(a, 1000));
    assert!(r.loaded(b));
    assert_eq!(
        r.failed(b, Failure::Exhausted, 2, 1200),
        Recovery::WaitUntil(2200)
    );
    r.stop();
    assert!(!r.skip_due(b, 2300));
    assert!(!r.loaded(b));
    assert!(!r.ended(b));
}

#[test]
fn failure_limit_is_bounded_by_queue_length_and_five() {
    for len in [0, 1, 3, 5, 20] {
        let mut r = Requests::default();
        for n in 1..=len.clamp(1, 5) {
            let load = r.select();
            assert!(!r.ended(load));
            let action = r.failed(load, Failure::Exhausted, len, 0);
            if n == len.clamp(1, 5) {
                assert_eq!(action, Recovery::Stop);
                assert!(!r.skip_due(load, 1000));
            } else {
                assert_eq!(action, Recovery::WaitUntil(1000));
                assert!(r.skip_due(load, 1000));
            }
        }
    }
}
