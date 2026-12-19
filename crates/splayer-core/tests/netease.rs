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
