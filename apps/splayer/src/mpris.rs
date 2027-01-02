//! Linux MPRIS 2 媒体服务（`org.mpris.MediaPlayer2` 与 `.Player`）。
//! 后台线程独占会话总线连接，通过共享快照响应属性查询并投递播放控制指令，
//! 主线程在轮询中执行指令后同步最新状态，保证后台轻量模式下也能被系统媒体组件识别。

use super::Session;
use rune::{PlayerState, Tx, Waker};
use rune_dbus::{
    CallContext, Connection, DbusDecode, Decoder, EncodedBody, Interface, MethodError, ObjectPath,
    PollSource, Signature, TryRecv, Value, VarDict, WakeReceiver, WakeSender, Wakeup,
    dbus_properties, fdo, poll_until, wake_channel,
};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const BUS_NAME: &str = "org.mpris.MediaPlayer2.rplayer";
const ROOT_PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT_IFACE: &str = "org.mpris.MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";
const RPC_TIMEOUT: Duration = Duration::from_secs(5);
const SHUTDOWN_JOIN_TIMEOUT: Duration = Duration::from_millis(250);

const MIN_RATE: f64 = 0.5;
const MAX_RATE: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

impl PlaybackStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Playing => "Playing",
            Self::Paused => "Paused",
            Self::Stopped => "Stopped",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LoopStatus {
    Track,
    Playlist,
}

impl LoopStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Track => "Track",
            Self::Playlist => "Playlist",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MprisSnapshot {
    track_path: String,
    title: String,
    artists: Vec<String>,
    album: String,
    art_url: Option<String>,
    length_us: i64,
    status: PlaybackStatus,
    loop_status: LoopStatus,
    shuffle: bool,
    volume: f64,
    rate: f64,
    position_us: i64,
    can_play: bool,
    can_pause: bool,
    can_seek: bool,
    can_go_next: bool,
    can_go_previous: bool,
}

impl MprisSnapshot {
    /// 除播放进度外的 D-Bus 属性完全一致时无需广播 `PropertiesChanged`。
    fn has_same_properties(&self, other: &Self) -> bool {
        self.track_path == other.track_path
            && self.title == other.title
            && self.artists == other.artists
            && self.album == other.album
            && self.art_url == other.art_url
            && self.length_us == other.length_us
            && self.status == other.status
            && self.loop_status == other.loop_status
            && self.shuffle == other.shuffle
            && self.volume == other.volume
            && self.rate == other.rate
            && self.can_play == other.can_play
            && self.can_pause == other.can_pause
            && self.can_seek == other.can_seek
            && self.can_go_next == other.can_go_next
            && self.can_go_previous == other.can_go_previous
    }
}

#[derive(Debug, Clone)]
pub(crate) enum MprisCommand {
    Play,
    Pause,
    PlayPause,
    Stop,
    Next,
    Previous,
    SeekRelative(i64),
    SetPosition { track_id: String, position_us: i64 },
    SetVolume(f64),
    SetRate(f64),
    SetRepeatOne(bool),
    SetShuffle(bool),
    Raise,
    Quit,
}

/// 生成稳定的 MPRIS 曲目对象路径，避免原始曲目 ID 含非法字符。
fn track_path(track_id: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in track_id.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("/org/rplayer/track/{hash:016x}")
}

struct SharedState {
    snapshot: MprisSnapshot,
    sampled_at: Instant,
}

fn lock_state(shared: &Mutex<SharedState>) -> MutexGuard<'_, SharedState> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

fn current_position_us(snapshot: &MprisSnapshot, sampled_at: Instant, now: Instant) -> i64 {
    let base = snapshot.position_us.max(0);
    let position = if snapshot.status == PlaybackStatus::Playing {
        let elapsed = now.saturating_duration_since(sampled_at).as_secs_f64();
        let delta = elapsed * snapshot.rate.max(0.0) * 1_000_000.0;
        if delta.is_finite() {
            base.saturating_add(delta as i64)
        } else {
            base
        }
    } else {
        base
    }
    .max(0);
    if snapshot.length_us > 0 {
        position.min(snapshot.length_us)
    } else {
        position
    }
}

fn metadata_from(snapshot: &MprisSnapshot) -> VarDict {
    let mut metadata = VarDict::new();
    if let Ok(path) = ObjectPath::try_from(snapshot.track_path.as_str()) {
        metadata.insert("mpris:trackid".to_owned(), Value::ObjectPath(path));
    }
    metadata.insert(
        "mpris:length".to_owned(),
        Value::I64(snapshot.length_us.max(0)),
    );
    metadata.insert("xesam:title".to_owned(), Value::Str(snapshot.title.clone()));
    metadata.insert(
        "xesam:artist".to_owned(),
        Value::Array(
            Signature::from_static("s"),
            snapshot
                .artists
                .iter()
                .cloned()
                .map(Value::Str)
                .collect(),
        ),
    );
    if !snapshot.album.is_empty() {
        metadata.insert("xesam:album".to_owned(), Value::Str(snapshot.album.clone()));
    }
    if let Some(art) = &snapshot.art_url {
        metadata.insert("mpris:artUrl".to_owned(), Value::Str(art.clone()));
    }
    metadata
}

/// 除 `Position` 外的全部播放器属性，用于查询与差异广播。
fn static_player_properties(snapshot: &MprisSnapshot) -> VarDict {
    let mut props = VarDict::new();
    props.insert(
        "PlaybackStatus".to_owned(),
        Value::Str(snapshot.status.as_str().to_owned()),
    );
    props.insert(
        "LoopStatus".to_owned(),
        Value::Str(snapshot.loop_status.as_str().to_owned()),
    );
    props.insert("Rate".to_owned(), Value::F64(snapshot.rate));
    props.insert("Shuffle".to_owned(), Value::Bool(snapshot.shuffle));
    props.insert(
        "Metadata".to_owned(),
        Value::from(metadata_from(snapshot)),
    );
    props.insert("Volume".to_owned(), Value::F64(snapshot.volume));
    props.insert("MinimumRate".to_owned(), Value::F64(MIN_RATE));
    props.insert("MaximumRate".to_owned(), Value::F64(MAX_RATE));
    props.insert("CanGoNext".to_owned(), Value::Bool(snapshot.can_go_next));
    props.insert(
        "CanGoPrevious".to_owned(),
        Value::Bool(snapshot.can_go_previous),
    );
    props.insert("CanPlay".to_owned(), Value::Bool(snapshot.can_play));
    props.insert("CanPause".to_owned(), Value::Bool(snapshot.can_pause));
    props.insert("CanSeek".to_owned(), Value::Bool(snapshot.can_seek));
    props.insert("CanControl".to_owned(), Value::Bool(true));
    props
}

#[derive(Clone)]
struct CommandSink {
    commands: Arc<Mutex<Sender<MprisCommand>>>,
    wake: Waker,
}

impl CommandSink {
    fn send(&self, command: MprisCommand) -> Result<(), MethodError> {
        self.commands
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(command)
            .map_err(|_| MethodError::failed("MPRIS 控制通道已关闭"))?;
        (self.wake)();
        Ok(())
    }
}

struct Root {
    sink: CommandSink,
}

impl Root {
    fn send(&self, command: MprisCommand) -> Result<(), MethodError> {
        self.sink.send(command)
    }
}

impl Interface for Root {
    fn name(&self) -> &'static str {
        ROOT_IFACE
    }

    dbus_properties!(
        self,
        get: {
            "CanQuit": "b" => Ok::<_, MethodError>(true),
            "CanRaise": "b" => Ok::<_, MethodError>(true),
            "HasTrackList": "b" => Ok::<_, MethodError>(false),
            "Identity": "s" => Ok::<_, MethodError>("Rplayer"),
            "DesktopEntry": "s" => Ok::<_, MethodError>("rplayer"),
            "SupportedUriSchemes": "as" => Ok::<_, MethodError>(vec![
                "file".to_owned(),
                "http".to_owned(),
                "https".to_owned(),
            ]),
            "SupportedMimeTypes": "as" => Ok::<_, MethodError>(vec![
                "audio/mpeg".to_owned(),
                "audio/flac".to_owned(),
                "audio/wav".to_owned(),
                "audio/x-wav".to_owned(),
                "audio/mp4".to_owned(),
                "audio/ogg".to_owned(),
                "audio/opus".to_owned(),
            ]),
        }
    );

    fn introspect_methods(&self, out: &mut String) {
        out.push_str("    <method name=\"Raise\"/>\n    <method name=\"Quit\"/>\n");
    }

    fn expected_method_signature(&self, member: &str) -> Option<&'static str> {
        match member {
            "Raise" | "Quit" => Some(""),
            _ => None,
        }
    }

    fn call(
        &self,
        _ctx: &CallContext<'_>,
        member: &str,
        _args: &mut Decoder<'_>,
    ) -> Result<EncodedBody, MethodError> {
        match member {
            "Raise" => {
                self.send(MprisCommand::Raise)?;
                Ok(EncodedBody::empty())
            }
            "Quit" => {
                self.send(MprisCommand::Quit)?;
                Ok(EncodedBody::empty())
            }
            _ => Err(MethodError::unknown_method(member)),
        }
    }
}

struct Player {
    shared: Arc<Mutex<SharedState>>,
    sink: CommandSink,
}

impl Player {
    fn snapshot(&self) -> MprisSnapshot {
        lock_state(&self.shared).snapshot.clone()
    }

    fn position_us(&self) -> i64 {
        let state = lock_state(&self.shared);
        current_position_us(&state.snapshot, state.sampled_at, Instant::now())
    }

    fn send(&self, command: MprisCommand) -> Result<(), MethodError> {
        self.sink.send(command)
    }

    fn metadata(&self) -> VarDict {
        metadata_from(&self.snapshot())
    }

    fn playback_status(&self) -> String {
        self.snapshot().status.as_str().to_owned()
    }

    fn loop_status(&self) -> String {
        self.snapshot().loop_status.as_str().to_owned()
    }

    fn rate(&self) -> f64 {
        self.snapshot().rate
    }

    fn shuffle(&self) -> bool {
        self.snapshot().shuffle
    }

    fn volume(&self) -> f64 {
        self.snapshot().volume
    }

    fn set_loop_status(&self, value: String) -> Result<(), MethodError> {
        match value.as_str() {
            "Track" => self.send(MprisCommand::SetRepeatOne(true)),
            "Playlist" => self.send(MprisCommand::SetRepeatOne(false)),
            "None" => Err(MethodError::not_supported(
                "Rplayer 不支持关闭循环播放",
            )),
            other => Err(MethodError::invalid_args(format!(
                "未知的 LoopStatus: {other}"
            ))),
        }
    }

    fn set_volume(&self, value: f64) -> Result<(), MethodError> {
        if !value.is_finite() || value < 0.0 {
            return Err(MethodError::invalid_args("音量必须是非负有限数值"));
        }
        self.send(MprisCommand::SetVolume(value.min(1.0)))
    }

    fn set_rate(&self, value: f64) -> Result<(), MethodError> {
        if !value.is_finite() || !(MIN_RATE..=MAX_RATE).contains(&value) {
            return Err(MethodError::invalid_args("播放速率超出支持范围"));
        }
        self.send(MprisCommand::SetRate(value))
    }

    fn seek_target_us(&self, offset_us: i64) -> i64 {
        let state = lock_state(&self.shared);
        let base = current_position_us(&state.snapshot, state.sampled_at, Instant::now());
        let target = base.saturating_add(offset_us).max(0);
        if state.snapshot.length_us > 0 {
            target.min(state.snapshot.length_us)
        } else {
            target
        }
    }
}

impl Interface for Player {
    fn name(&self) -> &'static str {
        PLAYER_IFACE
    }

    dbus_properties!(
        self,
        get: {
            "PlaybackStatus": "s" => Ok::<_, MethodError>(self.playback_status()),
            "LoopStatus": "s" => Ok::<_, MethodError>(self.loop_status()),
            "Rate": "d" => Ok::<_, MethodError>(self.rate()),
            "Shuffle": "b" => Ok::<_, MethodError>(self.shuffle()),
            "Metadata": "a{sv}" => Ok::<_, MethodError>(self.metadata()),
            "Volume": "d" => Ok::<_, MethodError>(self.volume()),
            "Position": "x" => Ok::<_, MethodError>(self.position_us()),
            "MinimumRate": "d" => Ok::<_, MethodError>(MIN_RATE),
            "MaximumRate": "d" => Ok::<_, MethodError>(MAX_RATE),
            "CanGoNext": "b" => Ok::<_, MethodError>(self.snapshot().can_go_next),
            "CanGoPrevious": "b" => Ok::<_, MethodError>(self.snapshot().can_go_previous),
            "CanPlay": "b" => Ok::<_, MethodError>(self.snapshot().can_play),
            "CanPause": "b" => Ok::<_, MethodError>(self.snapshot().can_pause),
            "CanSeek": "b" => Ok::<_, MethodError>(self.snapshot().can_seek),
            "CanControl": "b" => Ok::<_, MethodError>(true),
        },
        set: {
            "LoopStatus": Value::Str(value) => self.set_loop_status(value),
            "Shuffle": Value::Bool(value) => self.send(MprisCommand::SetShuffle(value)),
            "Volume": Value::F64(value) => self.set_volume(value),
            "Rate": Value::F64(value) => self.set_rate(value),
        }
    );

    fn introspect_methods(&self, out: &mut String) {
        out.push_str(
            "    <method name=\"Next\"/>\n\
             \x20   <method name=\"Previous\"/>\n\
             \x20   <method name=\"Pause\"/>\n\
             \x20   <method name=\"PlayPause\"/>\n\
             \x20   <method name=\"Stop\"/>\n\
             \x20   <method name=\"Play\"/>\n\
             \x20   <method name=\"Seek\"><arg name=\"Offset\" type=\"x\" direction=\"in\"/></method>\n\
             \x20   <method name=\"SetPosition\"><arg name=\"TrackId\" type=\"o\" direction=\"in\"/><arg name=\"Position\" type=\"x\" direction=\"in\"/></method>\n\
             \x20   <method name=\"OpenUri\"><arg name=\"Uri\" type=\"s\" direction=\"in\"/></method>\n\
             \x20   <signal name=\"Seeked\"><arg name=\"Position\" type=\"x\"/></signal>\n",
        );
    }

    fn expected_method_signature(&self, member: &str) -> Option<&'static str> {
        match member {
            "Next" | "Previous" | "Pause" | "PlayPause" | "Stop" | "Play" => Some(""),
            "Seek" => Some("x"),
            "SetPosition" => Some("ox"),
            "OpenUri" => Some("s"),
            _ => None,
        }
    }

    fn call(
        &self,
        ctx: &CallContext<'_>,
        member: &str,
        args: &mut Decoder<'_>,
    ) -> Result<EncodedBody, MethodError> {
        match member {
            "Next" => {
                self.send(MprisCommand::Next)?;
                Ok(EncodedBody::empty())
            }
            "Previous" => {
                self.send(MprisCommand::Previous)?;
                Ok(EncodedBody::empty())
            }
            "Pause" => {
                self.send(MprisCommand::Pause)?;
                Ok(EncodedBody::empty())
            }
            "PlayPause" => {
                self.send(MprisCommand::PlayPause)?;
                Ok(EncodedBody::empty())
            }
            "Stop" => {
                self.send(MprisCommand::Stop)?;
                Ok(EncodedBody::empty())
            }
            "Play" => {
                self.send(MprisCommand::Play)?;
                Ok(EncodedBody::empty())
            }
            "Seek" => {
                let offset_us = i64::decode(args)?;
                let position = self.seek_target_us(offset_us);
                self.send(MprisCommand::SeekRelative(offset_us))?;
                ctx.conn
                    .emit_signal(None, ROOT_PATH, PLAYER_IFACE, "Seeked", &(position,))
                    .ok();
                Ok(EncodedBody::empty())
            }
            "SetPosition" => {
                let track = ObjectPath::decode(args)?;
                let position_us = i64::decode(args)?.max(0);
                let snapshot = self.snapshot();
                if track.as_str() == snapshot.track_path.as_str() {
                    let position = if snapshot.length_us > 0 {
                        position_us.min(snapshot.length_us)
                    } else {
                        position_us
                    };
                    self.send(MprisCommand::SetPosition {
                        track_id: track.into_inner(),
                        position_us: position,
                    })?;
                    ctx.conn
                        .emit_signal(None, ROOT_PATH, PLAYER_IFACE, "Seeked", &(position,))
                        .ok();
                }
                Ok(EncodedBody::empty())
            }
            "OpenUri" => {
                let _uri = String::decode(args)?;
                Err(MethodError::not_supported("暂不支持从 MPRIS 打开 URI"))
            }
            _ => Err(MethodError::unknown_method(member)),
        }
    }
}

struct StopSignal {
    stopped: AtomicBool,
    wakeup: Wakeup,
    conn: Mutex<Option<Connection>>,
}

impl StopSignal {
    fn new() -> std::io::Result<Self> {
        Ok(Self {
            stopped: AtomicBool::new(false),
            wakeup: Wakeup::new()?,
            conn: Mutex::new(None),
        })
    }

    fn attach_conn(&self, conn: &Connection) {
        let mut slot = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        if self.is_stopped() {
            drop(slot);
            conn.close();
            return;
        }
        *slot = Some(conn.clone());
    }

    fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        self.wakeup.wake();
        let conn = self
            .conn
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take();
        if let Some(conn) = conn {
            conn.close();
        }
    }

    fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

pub(crate) struct MprisController {
    shared: Arc<Mutex<SharedState>>,
    events: WakeSender<()>,
    commands: Receiver<MprisCommand>,
    last: MprisSnapshot,
    stop: Arc<StopSignal>,
    done: Option<Receiver<()>>,
    worker: Option<JoinHandle<()>>,
}

impl MprisController {
    pub(crate) fn start(initial: MprisSnapshot, wake: Waker) -> Option<Self> {
        let shared = Arc::new(Mutex::new(SharedState {
            snapshot: initial.clone(),
            sampled_at: Instant::now(),
        }));
        let (events, receiver) = wake_channel::<()>()
            .map_err(|err| eprintln!("创建 MPRIS 唤醒通道失败: {err}"))
            .ok()?;
        let (commands_tx, commands) = mpsc::channel();
        let stop = Arc::new(
            StopSignal::new()
                .map_err(|err| eprintln!("创建 MPRIS 停止信号失败: {err}"))
                .ok()?,
        );
        let (done_tx, done) = mpsc::channel();
        let worker_shared = Arc::clone(&shared);
        let worker_stop = Arc::clone(&stop);
        let worker_wake = wake.clone();
        let worker = std::thread::Builder::new()
            .name("rplayer-mpris".into())
            .spawn(move || {
                worker_loop(
                    worker_shared,
                    receiver,
                    commands_tx,
                    worker_wake,
                    worker_stop,
                    done_tx,
                );
            })
            .map_err(|err| eprintln!("启动 MPRIS 服务线程失败: {err}"))
            .ok()?;
        Some(Self {
            shared,
            events,
            commands,
            last: initial,
            stop,
            done: Some(done),
            worker: Some(worker),
        })
    }

    pub(crate) fn drain(&self) -> Vec<MprisCommand> {
        self.commands.try_iter().collect()
    }

    pub(crate) fn sync(&mut self, snapshot: MprisSnapshot) {
        {
            let mut state = lock_state(&self.shared);
            state.snapshot = snapshot.clone();
            state.sampled_at = Instant::now();
        }
        if !self.last.has_same_properties(&snapshot) {
            self.last = snapshot;
            let _ = self.events.send(());
        }
    }
}

impl Drop for MprisController {
    fn drop(&mut self) {
        self.stop.stop();
        let exited = self
            .done
            .take()
            .is_some_and(|rx| rx.recv_timeout(SHUTDOWN_JOIN_TIMEOUT).is_ok());
        if exited && let Some(worker) = self.worker.take() {
            worker.join().ok();
        }
    }
}

fn worker_loop(
    shared: Arc<Mutex<SharedState>>,
    receiver: WakeReceiver<()>,
    commands: Sender<MprisCommand>,
    wake: Waker,
    stop: Arc<StopSignal>,
    done: Sender<()>,
) {
    if let Err(err) = run_worker(&shared, &receiver, &commands, &wake, &stop) {
        eprintln!("MPRIS 服务不可用: {err}");
    }
    done.send(()).ok();
}

fn run_worker(
    shared: &Arc<Mutex<SharedState>>,
    receiver: &WakeReceiver<()>,
    commands: &Sender<MprisCommand>,
    wake: &Waker,
    stop: &Arc<StopSignal>,
) -> rune_dbus::Result<()> {
    let conn = Connection::session_timeout(RPC_TIMEOUT)?;
    stop.attach_conn(&conn);
    if stop.is_stopped() {
        conn.close();
        return Ok(());
    }
    let sink = CommandSink {
        commands: Arc::new(Mutex::new(commands.clone())),
        wake: wake.clone(),
    };
    conn.serve_at(
        ROOT_PATH,
        Root {
            sink: sink.clone(),
        },
    );
    conn.serve_at(
        ROOT_PATH,
        Player {
            shared: Arc::clone(shared),
            sink,
        },
    );
    let initial_snapshot = lock_state(shared).snapshot.clone();
    let mut last_props = static_player_properties(&initial_snapshot);
    let reply = conn.request_name(BUS_NAME, fdo::REQUEST_NAME_DO_NOT_QUEUE, RPC_TIMEOUT)?;
    if reply != fdo::REQUEST_NAME_REPLY_PRIMARY_OWNER
        && reply != fdo::REQUEST_NAME_REPLY_ALREADY_OWNER
    {
        eprintln!("MPRIS 总线名称 {BUS_NAME} 已被占用");
        conn.close();
        return Ok(());
    }
    'worker: while !stop.is_stopped() {
        receiver.clear_wakeup();
        loop {
            match receiver.try_recv() {
                TryRecv::Item(()) => {
                    let snapshot = lock_state(shared).snapshot.clone();
                    let next = static_player_properties(&snapshot);
                    let mut changed = VarDict::new();
                    for (key, value) in &next {
                        if last_props.get(key) != Some(value) {
                            changed.insert(key.clone(), value.clone());
                        }
                    }
                    last_props = next;
                    if !changed.is_empty() {
                        conn.emit_properties_changed(ROOT_PATH, PLAYER_IFACE, changed, &[])
                            .ok();
                    }
                }
                TryRecv::Empty => break,
                TryRecv::Closed => break 'worker,
            }
        }
        if stop.is_stopped() {
            break;
        }
        let mut sources = [
            PollSource::read(conn.as_fd()),
            PollSource::read(receiver.as_fd()),
            PollSource::read(stop.wakeup.as_fd()),
        ];
        if poll_until(&mut sources, None).is_err() || stop.is_stopped() {
            break;
        }
        if sources[0].is_readable() && conn.pump_incoming().is_err() {
            break;
        }
    }
    conn.close();
    Ok(())
}

fn file_url(path: &Path) -> Option<String> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    let text = absolute.to_string_lossy();
    let encoded = text
        .split('/')
        .map(|part| urlencoding::encode(part).into_owned())
        .collect::<Vec<_>>()
        .join("/");
    Some(format!("file://{encoded}"))
}

impl Session {
    pub(crate) fn start_mpris(&mut self) {
        if self.mpris.is_some() {
            return;
        }
        let snapshot = self.mpris_snapshot();
        self.mpris = MprisController::start(snapshot, self.wake.clone());
    }

    pub(crate) fn sync_mpris(&mut self) {
        if self.mpris.is_none() {
            return;
        }
        let snapshot = self.mpris_snapshot();
        if let Some(controller) = &mut self.mpris {
            controller.sync(snapshot);
        }
    }

    pub(crate) fn handle_mpris_command(&mut self, command: MprisCommand, tx: &mut Tx) {
        match command {
            MprisCommand::Play => {
                if self.audio.state != PlayerState::Playing {
                    self.press();
                }
            }
            MprisCommand::Pause => {
                if self.audio.state == PlayerState::Playing {
                    self.press();
                }
            }
            MprisCommand::PlayPause => self.press(),
            MprisCommand::Stop => self.stop_playback(),
            MprisCommand::Next => self.next_track(),
            MprisCommand::Previous => self.prev_track(),
            MprisCommand::SeekRelative(offset_us) => {
                let duration_ms = self.audio.duration_ms;
                if duration_ms == 0 {
                    return;
                }
                let target = (self.audio.media_ms() as i64)
                    .saturating_add(offset_us / 1000)
                    .clamp(0, duration_ms as i64);
                self.audio.seek(target as u64);
            }
            MprisCommand::SetPosition {
                track_id,
                position_us,
            } => {
                if track_id != track_path(self.current_track_id()) {
                    return;
                }
                let duration_ms = self.audio.duration_ms;
                if duration_ms == 0 {
                    return;
                }
                let target = (position_us.max(0) / 1000).clamp(0, duration_ms as i64) as u64;
                self.audio.seek(target);
            }
            MprisCommand::SetVolume(volume) => self.set_volume(volume as f32),
            MprisCommand::SetRate(rate) => self.set_playback_rate(rate as f32),
            MprisCommand::SetRepeatOne(on) => {
                if self.hub.queue.repeat_one != on {
                    self.toggle_repeat();
                }
            }
            MprisCommand::SetShuffle(on) => {
                if self.hub.queue.is_shuffled() != on {
                    self.toggle_shuffle();
                }
            }
            MprisCommand::Raise => {
                self.exit_background_mode();
                crate::tray::request_open_main();
            }
            MprisCommand::Quit => self.quit_app(tx),
        }
    }

    fn mpris_snapshot(&self) -> MprisSnapshot {
        let track_id = self.current_track_id();
        let duration_ms = if self.audio.duration_ms > 0 {
            self.audio.duration_ms
        } else {
            self.active_online_track
                .as_ref()
                .map(|track| track.duration_ms)
                .or_else(|| self.hub.queue.current().map(|row| row.duration_ms))
                .unwrap_or(0)
        };
        let length_us = duration_ms
            .saturating_mul(1000)
            .min(i64::MAX as u64) as i64;
        let position_ms = if duration_ms > 0 {
            self.audio.position(self.playback.now).min(duration_ms)
        } else {
            0
        };
        let position_us = position_ms
            .saturating_mul(1000)
            .min(i64::MAX as u64) as i64;
        let playing = self.audio.state == PlayerState::Playing;
        let has_track = !self.hub.queue.is_empty() || self.active_online_track.is_some();
        let status = if playing {
            PlaybackStatus::Playing
        } else if !has_track || self.playback_is_stopped() {
            PlaybackStatus::Stopped
        } else {
            PlaybackStatus::Paused
        };
        let artists = self
            .current_artist()
            .split(" / ")
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect();
        MprisSnapshot {
            track_path: track_path(track_id),
            title: self.current_title().to_owned(),
            artists,
            album: self.current_album().to_owned(),
            art_url: self.mpris_art_url(),
            length_us,
            status,
            loop_status: if self.hub.queue.repeat_one {
                LoopStatus::Track
            } else {
                LoopStatus::Playlist
            },
            shuffle: self.hub.queue.is_shuffled(),
            volume: if self.muted {
                0.0
            } else {
                f64::from(self.volume.clamp(0.0, 1.0))
            },
            rate: f64::from(self.playback_rate),
            position_us,
            can_play: has_track,
            can_pause: has_track,
            can_seek: has_track && length_us > 0,
            can_go_next: has_track,
            can_go_previous: has_track,
        }
    }

    fn mpris_art_url(&self) -> Option<String> {
        let current_id = self.current_track_id();
        let row = self.active_online_track.as_ref().or_else(|| {
            self.hub
                .queue
                .current()
                .filter(|row| row.id == current_id)
        });
        if let Some(url) = row
            .and_then(|row| row.cover_url.as_deref())
            .map(str::trim)
            .filter(|url| !url.is_empty())
        {
            if url.starts_with("http://")
                || url.starts_with("https://")
                || url.starts_with("file://")
            {
                return Some(url.to_owned());
            }
            let path = Path::new(url);
            if path.is_file() {
                return file_url(path);
            }
        }
        let audio_path = row
            .and_then(|row| row.path.as_deref())
            .unwrap_or(self.path.as_path());
        for ext in ["png", "jpg", "jpeg"] {
            let cover = audio_path.with_extension(ext);
            if cover.is_file() {
                return file_url(&cover);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn track_path_is_stable_and_valid_for_arbitrary_ids() {
        let first = track_path("local/曲目 1");
        assert_eq!(first, track_path("local/曲目 1"));
        assert!(ObjectPath::try_from(first.as_str()).is_ok());
        assert_ne!(track_path("a"), track_path("b"));
    }

    #[test]
    fn playing_position_extrapolates_and_pauses_freeze() {
        let now = Instant::now();
        let mut snapshot = MprisSnapshot {
            track_path: track_path("x"),
            title: "t".into(),
            artists: vec!["a".into()],
            album: "b".into(),
            art_url: None,
            length_us: 5_000_000,
            status: PlaybackStatus::Playing,
            loop_status: LoopStatus::Playlist,
            shuffle: false,
            volume: 1.0,
            rate: 2.0,
            position_us: 1_000_000,
            can_play: true,
            can_pause: true,
            can_seek: true,
            can_go_next: true,
            can_go_previous: true,
        };
        let later = now + Duration::from_millis(500);
        assert_eq!(current_position_us(&snapshot, now, later), 2_000_000);
        snapshot.status = PlaybackStatus::Paused;
        assert_eq!(current_position_us(&snapshot, now, later), 1_000_000);
        snapshot.status = PlaybackStatus::Playing;
        snapshot.rate = 2.0;
        let very_late = now + Duration::from_secs(10);
        assert_eq!(current_position_us(&snapshot, now, very_late), 5_000_000);
    }

    #[test]
    fn metadata_exposes_mpris_fields_in_expected_types() {
        let snapshot = MprisSnapshot {
            track_path: track_path("song"),
            title: "标题".into(),
            artists: vec!["歌手".into()],
            album: "专辑".into(),
            art_url: Some("file:///tmp/cover.png".into()),
            length_us: 20_000_000,
            status: PlaybackStatus::Paused,
            loop_status: LoopStatus::Track,
            shuffle: true,
            volume: 0.5,
            rate: 1.0,
            position_us: 0,
            can_play: true,
            can_pause: true,
            can_seek: true,
            can_go_next: true,
            can_go_previous: true,
        };
        let metadata = metadata_from(&snapshot);
        assert!(matches!(
            metadata.get("mpris:trackid"),
            Some(Value::ObjectPath(_))
        ));
        assert!(matches!(
            metadata.get("mpris:length"),
            Some(Value::I64(length)) if *length == 20_000_000
        ));
        assert!(matches!(
            metadata.get("xesam:title"),
            Some(Value::Str(title)) if title.as_str() == "标题"
        ));
        assert!(matches!(
            metadata.get("xesam:artist"),
            Some(Value::Array(sig, items)) if sig.as_str() == "s" && items.len() == 1
        ));
        assert!(matches!(
            metadata.get("mpris:artUrl"),
            Some(Value::Str(url)) if url.as_str() == "file:///tmp/cover.png"
        ));
    }
}
