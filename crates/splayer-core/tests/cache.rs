use splayer_core::{
    cache::{Source::*, take_due},
    requests::{Failure, Recovery, Requests},
};

#[test]
fn four_part_exact_then_same_source_fallback() {
    let request = Netease {
        id: "42",
        quality: "lossless",
    };
    let keys = request.candidates();
    assert_eq!(keys[0], "o:netease:42:lossless");
    let records = [
        "netease:42:standard",
        "s:server:42:",
        "o:qqmusic:42:",
        "o:kugou:42:",
        "o:netease:43:standard",
        "o:netease:42:standard",
    ];
    let lookup = |limit| {
        keys.iter()
            .find(|key| records[..limit].contains(&key.as_str()))
    };
    assert_eq!(lookup(5), None);
    assert_eq!(lookup(6).unwrap(), "o:netease:42:standard");
    assert_eq!(QqMusic("42").candidates(), ["o:qqmusic:42:"]);
    assert_eq!(Kugou("42").candidates(), ["o:kugou:42:"]);
    assert_eq!(
        Streaming {
            server: "server",
            original_id: "42"
        }
        .candidates(),
        ["s:server:42:"]
    );
    assert!(
        Streaming {
            server: "server:b",
            original_id: "42"
        }
        .candidates()
        .is_empty()
    );
    assert!(QqMusic("").candidates().is_empty());
}

#[test]
fn only_first_matching_position_can_start_a_download() {
    let mut requests = Requests::default();
    let id = requests.select();
    let mut pending = Some(id);
    assert_eq!(take_due(&mut pending, &id, 14999), None);
    assert_eq!(take_due(&mut pending, &id, 15000), Some(id));
    assert_eq!(take_due(&mut pending, &id, 15001), None);
    assert_eq!(take_due(&mut pending, &id, 15000), None);
}

#[test]
fn replacement_source_and_new_selection_cancel_the_old_job() {
    let mut requests = Requests::default();
    let a = requests.select();
    let mut pending = Some(a);
    let Recovery::Load(b) = requests.failed(a, Failure::Alternative, 3, 0) else {
        panic!()
    };
    assert_eq!(take_due(&mut pending, &b, 10), None);
    assert_eq!(take_due(&mut pending, &a, 16000), None);
    let mut pending = Some(b);
    assert_eq!(take_due(&mut pending, &requests.select(), 15000), None);
    assert_eq!(take_due(&mut pending, &b, 16000), None);
}
