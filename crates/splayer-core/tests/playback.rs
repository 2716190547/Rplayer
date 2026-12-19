use splayer_core::playback::PlaybackClock;

#[test]
fn p0_02_pause_and_resume() {
    let mut clock = PlaybackClock::new(20_000);
    clock.set_playing(true, 40);
    assert_eq!(clock.position_ms(60), 20);
    clock.sync_position(1_000, 70);
    assert_eq!(clock.position_ms(820), 1_750);

    clock.set_playing(false, 820);
    assert_eq!(clock.position_ms(1_820), 1_750);
    clock.set_playing(true, 1_820);
    assert_eq!(clock.position_ms(1_900), 1_830);
}

#[test]
fn p0_02_only_latest_seek_can_resume_interpolation() {
    let mut clock = PlaybackClock::new(20_000);
    clock.set_playing(true, 1_820);
    clock.begin_seek(1, 6_000);
    assert_eq!(clock.position_ms(2_000), 6_000);
    clock.sync_position(1_900, 2_010);
    assert_eq!(clock.position_ms(2_020), 6_000);

    clock.begin_seek(2, 15_000);
    assert!(!clock.finish_seek(1, 6_000, 2_040));
    assert_eq!(clock.position_ms(2_050), 15_000);
    assert!(clock.finish_seek(2, 15_000, 2_050));
    clock.sync_position(1_900, 2_010);
    assert!(!clock.finish_seek(2, 15_000, 2_100));
    assert_eq!(clock.position_ms(3_050), 16_000);
}

#[test]
fn seek_uses_actual_position_and_preserves_pause_and_speed() {
    let mut clock = PlaybackClock::new(20_000);
    clock.set_playing(true, 0);
    clock.begin_seek(1, 6_000);
    clock.set_speed(2.0, 100);
    clock.set_playing(false, 200);
    assert_eq!(clock.position_ms(300), 6_000);
    assert!(clock.finish_seek(1, 5_980, 300));
    assert_eq!(clock.position_ms(800), 5_980);
    clock.set_playing(true, 800);
    assert_eq!(clock.position_ms(900), 6_180);
}

#[test]
fn first_sample_reanchors_then_small_drift_converges() {
    let mut clock = PlaybackClock::new(10_000);
    clock.set_playing(true, 0);
    clock.sync_position(1_000, 200);
    assert_eq!(clock.position_ms(200), 1_000);
    clock.set_playing(true, 300);
    clock.sync_position(1_400, 700);
    assert_eq!(clock.position_ms(700), 1_480);
    clock.sync_position(2_580, 800);
    assert_eq!(clock.position_ms(800), 2_580);
    clock.set_playing(false, 900);
    clock.set_playing(true, 1_000);
    clock.sync_position(2_700, 1_100);
    assert_eq!(clock.position_ms(1_100), 2_700);
}

#[test]
fn speed_changes_preserve_fractional_milliseconds() {
    let mut clock = PlaybackClock::new(10_000);
    clock.sync_position(1_000, 0);
    clock.set_playing(true, 0);
    clock.set_speed(2.0, 1_000);
    assert_eq!(clock.position_ms(1_000), 2_000);
    assert_eq!(clock.position_ms(1_500), 3_000);
    clock.set_speed(0.5, 1_500);
    clock.set_playing(false, 1_501);
    assert_eq!(clock.position_ms(1_800), 3_000);
    clock.set_playing(true, 1_800);
    assert_eq!(clock.position_ms(1_801), 3_001);
}

#[test]
fn speed_matches_client_limits() {
    let mut clock = PlaybackClock::new(10_000);
    clock.set_playing(true, 0);
    clock.set_speed(-1.0, 0);
    assert_eq!(clock.position_ms(100), 50);
    clock.set_speed(3.0, 100);
    assert_eq!(clock.position_ms(200), 250);
    clock.set_speed(f64::NAN, 200);
    assert_eq!(clock.position_ms(300), 350);
}

#[test]
fn position_stays_within_track_bounds() {
    let mut clock = PlaybackClock::new(5_000);
    assert_eq!(clock.position_ms(100), 0);
    clock.sync_position(5_100, 100);
    assert_eq!(clock.position_ms(100), 5_000);
    clock.begin_seek(1, 6_000);
    assert_eq!(clock.position_ms(150), 5_000);
    clock.finish_seek(1, 1_000, 200);
    clock.set_playing(true, 200);
    assert_eq!(clock.position_ms(199), 1_000);
    assert_eq!(clock.position_ms(10_000), 5_000);
    assert_eq!(clock.position_ms(u64::MAX), 5_000);
}
