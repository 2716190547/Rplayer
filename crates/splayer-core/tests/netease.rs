use splayer_core::netease::{
    QrStatus, SessionState, ensure_ok_code, has_music_u, is_explicit_auth_failure,
    parse_likelist, parse_login_status, parse_playlist_detail, parse_qr_check, parse_search_songs,
    parse_user_playlists, redact_cookie, with_pic_size,
};

#[test]
fn qr_login_status_expiry_and_logout_flow_are_redacted() {
    let qr_wait = parse_qr_check(r#"{"code":801,"message":"等待扫码"}"#).unwrap();
    assert_eq!(qr_wait.status, QrStatus::Waiting);
    assert!(!qr_wait.has_music_u);

    let qr_ok = parse_qr_check(
        r#"{"code":803,"cookie":"MUSIC_U=FAKE_TOKEN_FOR_TEST; __csrf=FAKE_CSRF","nickname":"测试用户"}"#,
    )
    .unwrap();
    assert_eq!(qr_ok.status, QrStatus::Confirmed);
    assert!(qr_ok.has_music_u);
    let debug_str = format!("{qr_ok:?}");
    assert!(!debug_str.contains("FAKE_TOKEN_FOR_TEST"));
    assert!(!debug_str.contains("FAKE_CSRF"));

    assert_eq!(
        redact_cookie("MUSIC_U=FAKE_TOKEN_FOR_TEST; __csrf=FAKE_CSRF; os=pc"),
        "MUSIC_U=[REDACTED]; __csrf=[REDACTED]; os=[REDACTED]"
    );
    assert!(has_music_u("os=pc; MUSIC_U=DUMMY"));
    assert!(!has_music_u("os=pc; MUSIC_U="));

    let profile = parse_login_status(
        r#"{"code":200,"data":{"account":{"id":999},"profile":{"userId":999,"nickname":"听众","vipType":11}}}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(profile.user_id, 999);
    assert_eq!(profile.nickname, "听众");

    let mut session = SessionState::Active { profile };
    // 普通网络错误不应注销会话
    assert!(!session.handle_failure(Some(500), Some(500), None, Some("network timeout"), None));
    assert!(matches!(session, SessionState::Active { .. }));

    // 明确 301 或登录失效文案才会进入 Expired
    assert!(is_explicit_auth_failure(Some(200), Some(301), Some("需要登录"), None, None));
    assert!(is_explicit_auth_failure(None, Some(401), None, Some("Session expired"), None));
    assert!(session.handle_failure(Some(200), Some(301), Some("需要登录"), None, None));
    assert!(matches!(session, SessionState::Expired { .. }));

    session.logout();
    assert_eq!(session, SessionState::Anonymous);
    assert!(parse_login_status(r#"{"code":301,"data":{}}"#).unwrap().is_none());
}

#[test]
fn search_favorite_and_playlist_parse_redacted_fixtures() {
    assert!(ensure_ok_code(Some(200), None, None).is_ok());
    assert!(ensure_ok_code(Some(400), Some("bad request"), None).is_err());
    assert_eq!(
        with_pic_size(Some("http://p1.music.126.net/cover.jpg"), 180).as_deref(),
        Some("https://p1.music.126.net/cover.jpg?param=180y180")
    );
    assert_eq!(with_pic_size(Some("invalid"), 180), None);

    let search = parse_search_songs(
        r#"{
            "code": 200,
            "result": {
                "songCount": 3,
                "songs": [
                    {
                        "id": 42,
                        "name": "样本一",
                        "ar": [{"id": 1, "name": "歌手甲"}],
                        "al": {"id": 10, "name": "专辑一", "picUrl": "http://p1.music.126.net/a.jpg"},
                        "dt": 20000,
                        "sq": {"sr": 44100, "br": 900000},
                        "fee": 8
                    }
                ]
            }
        }"#,
        0,
    )
    .unwrap();
    assert_eq!(search.total, 3);
    assert!(search.has_more);
    assert_eq!(search.items[0].id, "42");
    assert_eq!(search.items[0].quality.as_ref().unwrap().codec, "flac");
    assert_eq!(
        search.items[0].cover.as_deref(),
        Some("https://p1.music.126.net/a.jpg?param=180y180")
    );

    let likes = parse_likelist(r#"{"code":200,"ids":[42,108]}"#).unwrap();
    assert_eq!(likes, vec!["42", "108"]);

    let lists = parse_user_playlists(
        r#"{"code":200,"playlist":[{"id":7,"name":"红心","coverImgUrl":"http://p1.music.126.net/p.jpg","trackCount":2,"tracks":null,"trackIds":null,"creator":{"nickname":"听众","userId":999},"subscribed":false}]}"#,
    )
    .unwrap();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].id, "7");
    assert_eq!(lists[0].owner.as_deref(), Some("听众"));

    let detail = parse_playlist_detail(
        r#"{
            "code": 200,
            "playlist": {
                "id": 7,
                "name": "红心",
                "trackCount": 2,
                "tracks": [{"id": 42, "name": "样本一", "ar": [], "dt": 20000}],
                "trackIds": [{"id": 42}, {"id": 108}]
            }
        }"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(detail.tracks.len(), 1);
    assert_eq!(detail.missing_track_ids, vec!["108"]);
}

#[test]
fn comments_page_by_raw_rows_and_deduplicate_across_pages() {
    use splayer_core::netease::parse_song_comments;
    let mut page = parse_song_comments(r#"{"code":200,"more":true,"total":5,
        "hotComments":[{"commentId":"9","content":"热评","likedCount":13,"time":1712345678000,
            "user":{"nickname":"听众","avatarUrl":"http://example.org/avatar"}}],
        "comments":[{"commentId":1,"content":"新评论"},{"commentId":1,"content":"重复"},{"commentId":2}]}"#, 0).unwrap();
    assert_eq!(page.hot[0].author, "听众");
    assert_eq!(page.hot[0].likes, 13);
    assert_eq!(page.hot[0].time_ms, Some(1712345678000));
    assert_eq!(
        page.hot[0].avatar.as_deref(),
        Some("https://example.org/avatar?param=64y64")
    );
    assert_eq!(page.latest.len(), 1);
    assert_eq!(page.next_offset, Some(3));
    page.append(
        parse_song_comments(
            r#"{"code":200,"more":false,"comments":[
        {"commentId":1,"content":"重复"},{"commentId":3,"content":"下一页"}]}"#,
            3,
        )
        .unwrap(),
    );
    assert_eq!(page.latest.len(), 2);
    assert_eq!(page.latest[1].likes, 0);
    assert_eq!(page.hot.len(), 1);
    assert_eq!(page.next_offset, None);
    assert_eq!(page.total, Some(5));
    assert_eq!(
        parse_song_comments(r#"{"code":200,"more":true,"comments":[]}"#, 0)
            .unwrap()
            .next_offset,
        None
    );
    for body in ["", r#"{"code":200}"#, r#"{"code":403,"comments":[]}"#] {
        assert!(parse_song_comments(body, 0).is_err());
    }
}

#[test]
fn playlist_with_removed_track_names_still_parses_all_rows() {
    let detail = parse_playlist_detail(
        r#"{
            "code": 200,
            "playlist": {
                "id": 7,
                "name": "红心",
                "trackCount": 2,
                "tracks": [
                    {"id": 42, "name": "样本一", "ar": [{"id": 1, "name": null}], "al": {"id": 10, "name": null}},
                    {"id": 43, "name": null, "ar": null, "al": null}
                ],
                "trackIds": [{"id": 42}, {"id": 43}]
            }
        }"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(detail.tracks.len(), 2);
    assert!(detail.missing_track_ids.is_empty());
    assert_eq!(detail.tracks[0].artists[0].name, "");
    assert_eq!(detail.tracks[0].album.as_ref().unwrap().name, "");
    assert_eq!(detail.tracks[1].title, "");
}

#[test]
fn restore_playlist_order_after_601_missing_details_and_duplicate_ids() {
    let mut ids: Vec<_> = (1..=603).map(|id| serde_json::json!({"id":id})).collect();
    ids.push(serde_json::json!({"id":1}));
    let raw = serde_json::json!({"code":200,"playlist":{"id":1,"name":"测试","trackIds":ids,
        "tracks":[{"id":3,"name":"C"},{"id":1,"name":"A"}]}});
    let mut detail = parse_playlist_detail(&raw.to_string()).unwrap().unwrap();
    assert_eq!(detail.missing_track_ids.len(), 601);
    assert_eq!(detail.track_ids.len(), 604);
    let sample = detail.tracks[0].clone();
    for page in detail.missing_track_ids.chunks(200) {
        detail.tracks.extend(
            page.iter()
                .rev()
                .map(|id| splayer_core::netease::OnlineTrack {
                    id: id.clone(),
                    ..sample.clone()
                }),
        );
    }
    detail.order_tracks();
    assert!(detail.missing_track_ids.is_empty());
    assert!(
        detail
            .tracks
            .iter()
            .map(|row| &row.id)
            .eq(&detail.track_ids)
    );
}
