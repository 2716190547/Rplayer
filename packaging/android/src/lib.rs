#![cfg(target_os = "android")]

fn start() {
    rune::App::new(splayer::app())
        .on_visibility(splayer::android::visibility)
        .run();
}

rune::android_main!(start);
