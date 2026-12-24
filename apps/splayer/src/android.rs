//! Android 的音乐会话独立于 Rune 的窗口播放器，后者在 Activity.onStop 时统一暂停。
//! Activity、Service 和 Rune 回调都在主线程上，切换可见性时移交唯一的 Session。
use super::{Session, State, poll};
use jni::{
    JNIEnv, JavaVM,
    errors::Result,
    objects::{GlobalRef, JObject, JValue},
};
use rune::{PlayerState, Tx, Waker};
use splayer_core::requests::Request;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    sync::OnceLock,
    time::Instant,
};

static BRIDGE: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

thread_local! {
    static HIDDEN: RefCell<State> = const { RefCell::new(None) };
    static WAKE: RefCell<Option<Waker>> = const { RefCell::new(None) };
    static COMMANDS: RefCell<VecDeque<i32>> = const { RefCell::new(VecDeque::new()) };
    static PUBLISHED: Cell<Option<(Request, i32)>> = const { Cell::new(None) };
}

// Rune 的帧时钟可随窗口暂停，后台切歌重试和定时关闭需要连续的时间轴。
pub(super) fn elapsed() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

pub fn visibility(state: &mut State, visible: bool, tx: &mut Tx) {
    HIDDEN.with_borrow_mut(|hidden| {
        if visible {
            if let Some(s) = hidden.take() {
                // 首次前台 poll 通过 visible 的变化重建歌词时钟。
                *state = Some(s);
            }
        } else if state.is_some() {
            super::on_visibility(state, false, tx);
            *hidden = state.take();
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rune_RplayerPlayback_nativeAttach(env: JNIEnv, this: JObject) {
    if let (Ok(vm), Ok(object)) = (env.get_java_vm(), env.new_global_ref(this)) {
        let _ = BRIDGE.set((vm, object));
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rune_RplayerPlayback_nativeDetach(_: JNIEnv, _: JObject) {
    drop(HIDDEN.take());
    drop(WAKE.take());
    COMMANDS.with_borrow_mut(VecDeque::clear);
    PUBLISHED.set(None);
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_rune_RplayerPlayback_nativeEvent(
    _: JNIEnv,
    _: JObject,
    command: i32,
) {
    if command != 0 {
        COMMANDS.with_borrow_mut(|queue| queue.push_back(command));
    }
    HIDDEN.with_borrow_mut(|state| {
        if state.is_some() {
            let mut tx = Tx::default();
            tx.window_hidden = true;
            poll(state, elapsed(), &mut tx);
        } else {
            WAKE.with_borrow(|wake| {
                if let Some(wake) = wake {
                    wake();
                }
            });
        }
    });
}

pub(super) fn drain_commands(s: &mut Session) {
    for command in COMMANDS.take() {
        match command {
            1 => s.prev_track(),
            2 => s.next_track(),
            3 => s.stop_playback(),
            4 if !s.audio.player.as_ref().is_some_and(Player::is_playing) => s.press(),
            5 if s.playback.resolving || s.playback.skip_at.is_some() => s.stop_playback(),
            5 if s.audio.player.as_ref().is_some_and(Player::is_playing) => s.press(),
            _ => {}
        }
    }
}

pub(super) fn publish(s: &Session) {
    let mode = if s.playback.resolving || s.playback.skip_at.is_some() {
        1
    } else if s.audio.player.is_some() {
        2
    } else {
        0
    };
    let key = (s.playback.request, mode);
    if PUBLISHED.get() == Some(key) {
        return;
    }
    if bridge(|env, host| {
        let title = env.new_string(s.current_title())?;
        let artist = env.new_string(s.current_artist())?;
        env.call_method(
            host,
            "update",
            "(Ljava/lang/String;Ljava/lang/String;I)V",
            &[(&title).into(), (&artist).into(), mode.into()],
        )?;
        Ok(())
    })
    .is_some()
    {
        PUBLISHED.set(Some(key));
    }
}

fn bridge<T>(call: impl FnOnce(&mut JNIEnv, &JObject) -> Result<T>) -> Option<T> {
    let (vm, host) = BRIDGE.get()?;
    let mut env = vm.get_env().ok()?;
    match env.with_local_frame(8, |env| call(env, host.as_obj())) {
        Ok(value) => Some(value),
        Err(_) => {
            // 不将可能含有音频地址的 Java 异常写入日志或留给下一次 JNI 调用。
            let _ = env.exception_clear();
            None
        }
    }
}

pub(super) fn install_update(
    path: &std::path::Path,
    version: &str,
) -> std::result::Result<(), String> {
    let result = bridge(|env, _| {
        let file = env.new_string(path.to_string_lossy())?;
        let version = env.new_string(version)?;
        env.call_static_method(
            "dev/rune/UpdateProvider",
            "install",
            "(Ljava/lang/String;Ljava/lang/String;)I",
            &[(&file).into(), (&version).into()],
        )?
        .i()
    });
    match result {
        Some(0) => Ok(()),
        Some(1) => Err("安装包已失效或包名不匹配，请重新检查更新".into()),
        Some(2) => {
            Err("APK 签名与已安装版本不同，无法覆盖安装。请保留现有数据并核对下载来源".into())
        }
        Some(3) => Err("APK 版本不符或版本号未递增，请检查发布版本".into()),
        _ => Err("无法打开系统安装器，请检查安装权限或前往发布页手动下载".into()),
    }
}

pub enum Source<'a> {
    Url(&'a str),
    Sample(&'a [u8]),
}

pub(super) struct Player(Option<GlobalRef>);

impl Player {
    pub fn open(source: Source<'_>, wake: Waker) -> Self {
        WAKE.set(Some(wake));
        let song = bridge(|env, host| {
            let source = match source {
                Source::Url(url) => JObject::from(env.new_string(url)?),
                Source::Sample(bytes) => JObject::from(env.byte_array_from_slice(bytes)?),
            };
            let song = env
                .call_method(
                    host,
                    "open",
                    "(Ljava/lang/Object;)Ldev/rune/Song;",
                    &[(&source).into()],
                )?
                .l()?;
            env.new_global_ref(song)
        });
        Self(song)
    }

    fn command(&self, name: &str, signature: &str, args: &[JValue]) {
        if let Some(song) = &self.0 {
            bridge(|env, _| env.call_method(song, name, signature, args)?.v());
        }
    }

    fn read(&self, name: &str) -> Option<i32> {
        let song = self.0.as_ref()?;
        bridge(|env, _| env.call_method(song, name, "()I", &[])?.i())
    }

    pub fn state(&self) -> PlayerState {
        match self.read("state") {
            Some(0) => PlayerState::Loading,
            Some(1) => PlayerState::Ready,
            Some(2) => PlayerState::Playing,
            Some(3) => PlayerState::Ended,
            _ => PlayerState::Failed("Android 媒体播放失败".into()),
        }
    }

    pub fn is_playing(&self) -> bool {
        self.read("requested") == Some(1)
    }

    pub fn is_seeking(&self) -> bool {
        self.read("seeking") == Some(1)
    }

    pub fn duration(&self) -> Option<f64> {
        self.read("duration").map(|ms| ms.max(0) as f64 / 1000.0)
    }

    pub fn time(&self) -> f64 {
        self.read("position").unwrap_or(0) as f64 / 1000.0
    }

    pub fn play(&self) {
        self.command("play", "()V", &[]);
    }

    pub fn pause(&self) {
        self.command("pause", "()V", &[]);
    }

    pub fn seek(&self, seconds: f64) {
        self.command(
            "seek",
            "(I)V",
            &[((seconds * 1000.0).round() as i32).into()],
        );
    }

    pub fn set_volume(&self, value: f32) {
        self.command("volume", "(F)V", &[value.into()]);
    }

    pub fn set_rate(&self, value: f32) {
        self.command("speed", "(F)V", &[value.into()]);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.command("release", "()V", &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn hidden_session_handles_media_keys_and_restores_once() {
        let mut state = Some(Session::open("low.wav".into(), Arc::new(|| {})));
        let mut tx = Tx::default();
        visibility(&mut state, false, &mut tx);
        visibility(&mut state, false, &mut tx);
        assert!(state.is_none());
        HIDDEN.with_borrow_mut(|hidden| {
            let s = hidden.as_mut().unwrap();
            assert!(!s.visible);
            COMMANDS.with_borrow_mut(|q| q.extend([2, 3]));
            drain_commands(s);
            assert_eq!(s.hub.queue.current_index(), Some(1));
            assert!(s.audio.player.is_none());
        });
        visibility(&mut state, true, &mut tx);
        visibility(&mut state, true, &mut tx);
        assert!(HIDDEN.with_borrow(Option::is_none));
        let s = state.as_ref().unwrap();
        assert_eq!(s.hub.queue.current_index(), Some(1));
        assert!(!s.visible);
        poll(&mut state, elapsed(), &mut tx);
        assert!(state.unwrap().visible);
    }
}
