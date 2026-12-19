use splayer_core::lyrics::{current, pair, parse};

#[test]
fn lrc_expands_sorts_and_keeps_silence() {
    let lines = parse("[ar:歌手]\n[00:02.00]第二行\n[00:01.00][00:03.00]重复行");
    assert_eq!(
        lines.iter().map(|l| l.start_time).collect::<Vec<_>>(),
        [1000, 2000, 3000]
    );
    assert_eq!(
        lines.iter().map(|l| l.text()).collect::<Vec<_>>(),
        ["重复行", "第二行", "重复行"]
    );
    let lines = parse("[00:00.00]A\n[00:01.00]\n[00:02.00]B");
    assert_eq!(lines[0].end_time, 1000);
    assert_eq!(lines[1].end_time, 2000);
    assert!(lines[1].words.is_empty());
    assert_eq!(current(&lines, 0, -1), None);
    assert_eq!(current(&lines, 1999, 1), Some(2));
    assert_eq!(current(&lines, 2100, -101), Some(1));
}

#[test]
fn translation_romanization_and_placeholders() {
    let mut lines = parse("[00:01.00]Hello\n[00:02.00]World");
    pair(
        &mut lines,
        &parse("[00:01.00]//\n[00:02.00]作品的著作权由原作者所有"),
        &[],
    );
    assert!(lines.iter().all(|l| l.translated_lyric.is_empty()));
    pair(
        &mut lines,
        &parse("[00:01.20]你好\n[00:02.40]世界"),
        &parse("[00:01.10]Harō\n[00:02.10]Wārudo"),
    );
    assert_eq!(lines[0].translated_lyric, "你好");
    assert_eq!(lines[1].translated_lyric, "");
    assert_eq!(lines[0].roman_lyric, "Harō");
    assert_eq!(lines[1].roman_lyric, "Wārudo");
    let lines = parse("[00:01.00]日\n[00:01.00]太阳\n[00:01.00]hi");
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].translated_lyric, "太阳");
    assert_eq!(lines[0].roman_lyric, "hi");
}

#[test]
fn eslrc_respects_final_tag() {
    let lines = parse("[00:00.00]<00:00.00>A<00:01.00>B<00:02.00>");
    assert_eq!(lines[0].text(), "AB");
    assert_eq!(lines[0].words[0].end_time, 1000);
    assert_eq!(lines[0].words[1].start_time, 1000);
    assert_eq!(lines[0].words[1].end_time, 2000);
    assert_eq!(lines[0].end_time, 2000);
}

#[test]
fn yrc_and_qrc_agree_on_absolute_word_times() {
    for text in [
        "[1000,500](1000,200,0)歌(1200,300,0)词",
        "[1000,500]歌(1000,200)词(1200,300)",
        r#"<Lyric LyricContent="[1000,500]歌(1000,200)词(1200,300)"/>"#,
        "<Lyric><![CDATA[[1000,500]歌(1000,200)词(1200,300)]]></Lyric>",
    ] {
        let lines = parse(text);
        assert_eq!(lines[0].text(), "歌词");
        assert_eq!(lines[0].start_time, 1000);
        assert_eq!(lines[0].end_time, 1500);
        assert_eq!(lines[0].words[1].start_time, 1200);
        assert_eq!(lines[0].words[1].end_time, 1500);
    }
}

#[test]
fn ttml_keeps_background_and_translation_separate() {
    let lines = parse(
        r#"<tt xmlns="http://www.w3.org/ns/ttml" xmlns:ttm="http://www.w3.org/ns/ttml#metadata">
    <body><div><p begin="00:00:01.000" end="00:02.0"><span begin="1s" end="1.5s">你</span><span begin="1500ms" end="2s">好</span><span ttm:role="x-translation">Hi &amp; hello</span><span ttm:role="x-roman">ni hao</span><span ttm:role="x-bg"><span begin="1.25s" end="2s">（呀）</span></span></p></div></body></tt>"#,
    );
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0].text(), "你好");
    assert_eq!(lines[0].words[1].start_time, 1500);
    assert_eq!(lines[0].translated_lyric, "Hi & hello");
    assert_eq!(lines[0].roman_lyric, "ni hao");
    assert!(lines[1].is_bg);
    assert_eq!(lines[1].text(), "呀");
    assert_eq!(lines[1].start_time, 1250);
    assert_eq!(current(&lines, 1350, 0), Some(0));
    assert!(parse("[00:01.00]（和声）")[0].is_bg);
}

#[test]
fn broken_timing_falls_back_to_line_or_text() {
    for input in ["<tt><body>", "[18446744073709551615,50]溢出", "没有时间轴"] {
        let lines = parse(input);
        assert_eq!(lines[0].text(), input);
        assert_eq!(lines[0].start_time, 0);
    }
    let lines = parse(
        r#"<tt><body><p begin="1s" end="2s"><span begin="坏">保留</span>原文</p></body></tt>"#,
    );
    assert_eq!(lines[0].text(), "保留原文");
    assert_eq!(lines[0].start_time, 1000);
    assert_eq!(lines[0].words[0].end_time, 2000);
    assert!(parse("").is_empty());
}
