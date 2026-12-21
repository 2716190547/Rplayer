use rune_update::win_install::resources::{Resources, embed};
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var_os("CARGO_CFG_WINDOWS").is_some() {
        let resources = Resources::new(
            Path::new("../../packaging/windows/rplayer.ico"),
            Path::new("rplayer.exe.manifest"),
            "Rplayer.exe",
            env!("CARGO_PKG_VERSION"),
        )
        .names("Rplayer", "Rplayer", "");
        embed(&resources).expect("嵌入 Windows 应用资源失败");
    }
}
