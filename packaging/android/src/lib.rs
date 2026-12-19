#![cfg(target_os = "android")]

fn start() {
    rune::App::new(splayer::app()).run();
}

rune::android_main!(start);
