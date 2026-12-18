#[tokio::main]
async fn main() {
    println!("Starting local audio proxy...");
    let port = splayer_tauri_lib::proxy::start_audio_proxy().await.expect("Failed to start proxy");
    println!("Proxy running on port: {}", port);
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;

    // --- 单元测试：关键词清洗、成对书名号/引号解包、复合歌手别名提取 ---
    println!("\n[Unit Tests] 验证 clean_song_title, parse_artists 与 parse_song_query");
    let t1 = splayer_tauri_lib::unm::clean_song_title("《晴天》 (Live)");
    assert_eq!(t1, "晴天", "clean_song_title failed on 《晴天》 (Live)");

    let t2 = splayer_tauri_lib::unm::clean_song_title("【独家】《说好不哭》 (Live)");
    assert_eq!(t2, "说好不哭", "clean_song_title failed on 【独家】《说好不哭》 (Live)");

    let t3 = splayer_tauri_lib::unm::clean_song_title("「千里之外」");
    assert_eq!(t3, "千里之外", "clean_song_title failed on 「千里之外」");

    let t4 = splayer_tauri_lib::unm::clean_song_title("【晴天】");
    assert_eq!(t4, "晴天", "clean_song_title failed on 【晴天】");

    let sub1 = splayer_tauri_lib::unm::strip_subtitles("Someone Like You (Live from the Royal Albert Hall) - Remastered");
    assert_eq!(sub1, "Someone Like You", "strip_subtitles failed on Adele long-tail");

    let (main_a, all_a, spaced_a) = splayer_tauri_lib::unm::parse_artists("周杰倫 (Jay Chou)/阿信");
    assert_eq!(main_a, "周杰倫", "parse_artists main_artist failed");
    assert_eq!(spaced_a, "周杰倫 阿信", "parse_artists spaced search keyword must not contain duplicate alias");
    assert!(all_a.contains(&"周杰倫".to_string()));
    assert!(all_a.contains(&"阿信".to_string()));
    assert!(all_a.contains(&"Jay Chou".to_string()));

    let pq = splayer_tauri_lib::unm::parse_song_query("《晴天》 (Live)", "周杰伦");
    assert_eq!(pq.main_title, "晴天");
    assert_eq!(pq.simp_main_title, "晴天");
    assert!(pq.is_live, "is_live must be detected as true");
    println!("✅ 单元测试全部通过！");

    // --- 集成测试：端到端 VIP 音频源解析与流式 Seek 验证 ---
    println!("\n[Test 1] 周杰伦《說好不哭》（书名号嵌套《說好不哭》+ 别名复合歌手 周杰倫 (Jay Chou)/阿信 + 真实Song ID 1389816790）");
    let res1 = splayer_tauri_lib::unm::resolve_source("《說好不哭》", "周杰倫 (Jay Chou)/阿信", Some(232), None, Some("1389816790")).await;
    println!("Res 1: ok={}, source={:?}", res1.ok, res1.source);
    if let Some(ref u) = res1.url {
        println!("URL 1: {}", u);
        test_stream(u).await;
        // 验证高保真音质（绝不能匹配到 30216 最低码率 64k）
        if res1.source.as_deref() == Some("bilibili") {
            assert!(!u.contains("30216.m4s"), "Quality defect: extracted 30216 (64kbps) instead of high fidelity 30280 (192kbps)!");
        }
    }
    assert!(res1.ok, "Test 1 failed: 《說好不哭》 could not be resolved");

    println!("\n[Test 2] 周杰伦《晴天》 (Live)（书名号加现场版 Live 复杂后缀 + 真实Song ID 186016）");
    let res2 = splayer_tauri_lib::unm::resolve_source("《晴天》 (Live)", "周杰伦", Some(265), None, Some("186016")).await;
    println!("Res 2: ok={}, source={:?}", res2.ok, res2.source);
    if let Some(ref u) = res2.url {
        println!("URL 2: {}", u);
        test_stream(u).await;
        if res2.source.as_deref() == Some("bilibili") {
            assert!(!u.contains("30216.m4s"), "Quality defect: extracted 30216 (64kbps) instead of high fidelity 30280 (192kbps)!");
        }
    }
    assert!(res2.ok, "Test 2 failed: 《晴天》 (Live) could not be resolved");

    println!("\n[Test 3] 薛之谦《演员》（热门 VIP 曲目无损直链）");
    let res3 = splayer_tauri_lib::unm::resolve_source("演员", "薛之谦", Some(261), None, Some("32507038")).await;
    println!("Res 3: ok={}, source={:?}", res3.ok, res3.source);
    if let Some(ref u) = res3.url {
        println!("URL 3: {}", u);
        test_stream(u).await;
    }
    assert!(res3.ok, "Test 3 failed: 演员 could not be resolved");

    println!("\n[Test 4] 周杰伦/费玉清「千里之外」 (Live)（台版引号 + 繁体复合歌手 周杰倫 / 費玉清 + 真实Song ID 186001）");
    let res4 = splayer_tauri_lib::unm::resolve_source("「千里之外」 (Live)", "周杰倫 / 費玉清", Some(255), None, Some("186001")).await;
    println!("Res 4: ok={}, source={:?}", res4.ok, res4.source);
    if let Some(ref u) = res4.url {
        println!("URL 4: {}", u);
        test_stream(u).await;
        if res4.source.as_deref() == Some("bilibili") {
            assert!(!u.contains("30216.m4s"), "Quality defect: extracted 30216 (64kbps) instead of high fidelity 30280 (192kbps)!");
        }
    }
    assert!(res4.ok, "Test 4 failed: 千里之外 could not be resolved");

    println!("\n[Test 5] Adele《Someone Like You (Live from the Royal Albert Hall) - Remastered》（长尾副标题剥离）");
    let res5 = splayer_tauri_lib::unm::resolve_source("Someone Like You (Live from the Royal Albert Hall) - Remastered", "Adele", Some(285), None, None).await;
    println!("Res 5: ok={}, source={:?}", res5.ok, res5.source);
    if let Some(ref u) = res5.url {
        println!("URL 5: {}", u);
        test_stream(u).await;
        if res5.source.as_deref() == Some("bilibili") {
            assert!(!u.contains("30216.m4s"), "Quality defect: extracted 30216 (64kbps) instead of high fidelity 30280 (192kbps)!");
        }
    }
    assert!(res5.ok, "Test 5 failed: Someone Like You could not be resolved");

    println!("\n[Test 6] Кино《Группа крови》（西里尔字母小众外文曲目）");
    let res6 = splayer_tauri_lib::unm::resolve_source("Группа крови", "Кино", Some(285), None, None).await;
    println!("Res 6: ok={}, source={:?}", res6.ok, res6.source);
    if let Some(ref u) = res6.url {
        println!("URL 6: {}", u);
        test_stream(u).await;
        if res6.source.as_deref() == Some("bilibili") {
            assert!(!u.contains("30216.m4s"), "Quality defect: extracted 30216 (64kbps) instead of high fidelity 30280 (192kbps)!");
        }
    }
    assert!(res6.ok, "Test 6 failed: Группа крови could not be resolved");

    println!("\n[Test 7] 曲肖冰《天亮以前说再见》（Gitee Issue IKE0XB: VIP受限曲目，Song ID 1336789644）");
    let res7 = splayer_tauri_lib::unm::resolve_source("天亮以前说再见", "曲肖冰", Some(226), None, Some("1336789644")).await;
    println!("Res 7: ok={}, source={:?}", res7.ok, res7.source);
    if let Some(ref u) = res7.url {
        println!("URL 7: {}", u);
        test_stream(u).await;
    }
    assert!(res7.ok, "Test 7 failed: 《天亮以前说再见》 could not be resolved");

    println!("\n[Test 8] 徐化文（四熹丸子）《天亮以前说再见》真实参数测试");
    let res8 = splayer_tauri_lib::unm::resolve_source("天亮以前说再见", "徐化文（四熹丸子）", Some(233), None, Some("2659565914")).await;
    println!("Res 8: ok={}, source={:?}", res8.ok, res8.source);
    if let Some(ref u) = res8.url {
        println!("URL 8: {}", u);
        test_stream(u).await;
    }
    assert!(res8.ok, "Test 8 failed");

    println!("\nAll VIP and edge case tests passed successfully!");
}

async fn test_stream(url: &str) {
    assert!(
        url.starts_with("https://") || url.starts_with("http://127.0.0.1:"),
        "Security defect: Insecure http URL was exposed directly without HTTPS or loopback proxy: {}",
        url
    );
    let client = reqwest::Client::new();
    // Test initial range
    match client.get(url).header("Range", "bytes=0-1024").send().await {
        Ok(resp) => {
            println!("  Stream probe status: {}", resp.status());
            println!("  Content-Range: {:?}", resp.headers().get("content-range"));
            println!("  Content-Type: {:?}", resp.headers().get("content-type"));
            println!("  Connection: {:?}", resp.headers().get("connection"));

            // 严格断言：作为音频播放器的代理，响应 MIME 类型绝不允许是 video/*
            if let Some(ct) = resp.headers().get("content-type").and_then(|h| h.to_str().ok()) {
                assert!(!ct.contains("video/"), "Defect: Audio proxy returned video MIME type ({})!", ct);
            }
        }
        Err(e) => println!("  Stream probe error: {}", e),
    }

    // Test Seek range simulation
    match client.get(url).header("Range", "bytes=500000-600000").send().await {
        Ok(resp) => {
            println!("  Seek probe status: {} (Range: 500000-600000)", resp.status());
            assert_eq!(resp.status().as_u16(), 206, "Seek range did not return 206");
        }
        Err(e) => panic!("  Seek probe error: {}", e),
    }
}
