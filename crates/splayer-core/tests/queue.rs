use splayer_core::queue::{Action, Navigation::*, Queue};

fn items(q: &Queue<&'static str>) -> Vec<&'static str> {
    (0..q.len()).map(|i| *q.get(i).unwrap()).collect()
}

#[test]
fn p0_02_select_and_unshuffle_duplicate_occurrence() {
    let mut q = Queue::new(vec![("low", "A"), ("high", "B"), ("low", "C")], 0);
    assert_eq!(q.select(1), Action::Load(1));
    assert_eq!(q.select(2), Action::Load(2));
    assert_eq!(q.select(2), Action::Stay);
    q.shuffle(|_| 0);
    assert_eq!(q.current(), Some(&("low", "C")));
    q.shuffle(|_| 0);
    q.unshuffle();
    assert_eq!(q.current_index(), Some(2));
    assert_eq!(q.current(), Some(&("low", "C")));
    assert_eq!(q.navigate(Next, |_| 0), Action::Load(0));
    assert_eq!(q.navigate(Previous, |_| 0), Action::Load(2));
}

#[test]
fn shuffle_edits_preserve_current_and_append_to_original_order() {
    let mut q = Queue::new(vec!["A", "B", "C"], 1);
    q.shuffle(|_| 0);
    assert_eq!(items(&q), ["B", "C", "A"]);
    q.insert(0, vec!["D", "E"]);
    q.move_item(2, 4);
    assert_eq!(q.current_index(), Some(4));
    assert_eq!(q.remove(2), Some("C"));
    assert_eq!(q.current(), Some(&"B"));
    q.unshuffle();
    assert_eq!(items(&q), ["A", "B", "D", "E"]);
    assert_eq!(q.current_index(), Some(1));
    q.move_item(3, 0);
    q.insert(999, vec!["F"]);
    assert_eq!(items(&q), ["E", "A", "B", "D", "F"]);
    assert_eq!(q.current(), Some(&"B"));
}

#[test]
fn repeat_and_fm_only_affect_the_expected_actions() {
    let mut q = Queue::new(vec!["A", "B"], 0);
    q.repeat_one = true;
    assert_eq!(q.navigate(Ended, |_| 0), Action::Restart);
    assert_eq!(q.navigate(Next, |_| 0), Action::Load(1));
    q.fm = true;
    assert_eq!(q.navigate(Ended, |_| 0), Action::NextFm);
    assert_eq!(q.navigate(Previous, |_| 0), Action::Stay);
    assert_eq!(q.candidate(|_| false), None);
    assert_eq!(q.select(1), Action::Load(1));
    assert!(!q.fm);
}

#[test]
fn candidate_skips_filtered_entries_and_stops_at_shuffle_boundary() {
    let mut q = Queue::new(vec!["A", "DJ", "C"], 0);
    assert_eq!(q.candidate(|t| *t == "DJ"), Some(2));
    assert_eq!(q.candidate(|_| true), None);
    q.select(2);
    assert_eq!(q.candidate(|_| false), Some(0));
    q.shuffle(|_| 0);
    q.select(2);
    let last = *q.current().unwrap();
    assert_eq!(q.candidate(|_| false), None);
    assert_eq!(q.navigate(Next, |_| 0), Action::Load(0));
    assert_ne!(q.current(), Some(&last));
}

#[test]
fn empty_single_and_out_of_range_actions() {
    let mut q = Queue::new(Vec::new(), 0);
    assert_eq!(q.navigate(Next, |_| 0), Action::Stay);
    assert_eq!(q.current(), None);
    q.insert(99, vec!["A", "B"]);
    q.select(1);
    q.move_item(1, 10);
    assert_eq!(q.select(4), Action::Stay);
    assert_eq!(q.remove(1), Some("B"));
    assert_eq!(q.current_index(), Some(0));
    assert_eq!(q.candidate(|_| false), None);
    assert_eq!(q.navigate(Ended, |_| 0), Action::Load(0));
    q.remove(0);
    assert!(q.is_empty());
    assert_eq!(q.current_index(), None);
    assert_eq!(q.remove(0), None);
}

#[test]
fn update_and_remove_duplicate_by_occurrence() {
    let mut q = Queue::new(vec![("low", "A"), ("high", "B"), ("low", "C")], 2);
    q.shuffle(|_| 0);
    q.get_mut(0).unwrap().1 = "album";
    assert!(q.get_mut(8).is_none());
    assert_eq!(q.remove(2), Some(("low", "A")));
    q.unshuffle();
    assert_eq!(q.current_index(), Some(1));
    assert_eq!(q.current(), Some(&("low", "album")));
}

#[test]
fn offline_search_wraps_and_excludes_the_failed_item() {
    let mut q = Queue::new(vec!["A", "B", "C", "D"], 1);
    assert_eq!(q.nearest_cached(|v| *v == "B"), None);
    assert_eq!(q.nearest_cached(|v| matches!(*v, "A" | "D")), Some(3));
    q.select(3);
    assert_eq!(q.nearest_cached(|v| *v == "B"), Some(1));
}

#[test]
fn every_shuffle_round_visits_each_occurrence_once() {
    let mut q = Queue::new(vec!["A", "B", "A", "C"], 2);
    q.shuffle(|n| n - 1);
    assert_eq!(q.current_slot(), Some(2));
    let mut last = None;
    for _ in 0..4 {
        let mut seen = Vec::new();
        for _ in 0..q.len() {
            let slot = q.current_slot().unwrap();
            assert_ne!(Some(slot), last);
            seen.push(slot);
            last = Some(slot);
            q.navigate(Ended, |n| n / 2);
        }
        seen.sort();
        assert_eq!(seen, [0, 1, 2, 3]);
    }
    let slot = q.current_slot();
    q.unshuffle();
    assert_eq!(q.current_index(), slot);
}
