package dev.rune

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.PowerManager

class PlaybackService : Service() {
    companion object {
        private const val CHANNEL = "playback"
        private const val ID = 1
        val attributes: AudioAttributes = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
            .build()
    }

    private val playback = RplayerPlayback
    private val main = Handler(Looper.getMainLooper())
    private lateinit var session: MediaSession
    private lateinit var audio: AudioManager
    private lateinit var notifications: NotificationManager
    private lateinit var resolvingLock: PowerManager.WakeLock
    private var focused = false
    private var foreground = false
    private val focus = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
        .setAudioAttributes(attributes)
        .setWillPauseWhenDucked(true)
        .setOnAudioFocusChangeListener({ change ->
            if (change < 0 && focused) interruptPlayback()
        }, main)
        .build()
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY) interruptPlayback()
        }
    }
    private val tick = object : Runnable {
        override fun run() {
            // 锁屏后 Rune 不再出帧，只低频收取在线解析结果、重试与定时关闭。
            if (playback.active) main.postDelayed(this, 500L)
            if (playback.hidden && playback.active) playback.event(RplayerPlayback.TICK)
        }
    }
    private val expire = Runnable { finishPlayback() }

    override fun onCreate() {
        super.onCreate()
        audio = getSystemService(AudioManager::class.java)!!
        notifications = getSystemService(NotificationManager::class.java)!!
        notifications.createNotificationChannel(
            NotificationChannel(CHANNEL, "Rplayer", NotificationManager.IMPORTANCE_LOW)
        )
        resolvingLock = getSystemService(PowerManager::class.java)!!
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Rplayer:resolve")
            .apply { setReferenceCounted(false) }
        session = MediaSession(this, "Rplayer").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = playback.event(RplayerPlayback.PLAY)
                override fun onPause() = playback.event(RplayerPlayback.PAUSE)
                override fun onSkipToPrevious() = playback.event(RplayerPlayback.PREVIOUS)
                override fun onSkipToNext() = playback.event(RplayerPlayback.NEXT)
                override fun onStop() = playback.event(RplayerPlayback.STOP)
            }, main)
            isActive = true
        }
        val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
        if (Build.VERSION.SDK_INT >= 33) registerReceiver(noisy, filter, RECEIVER_NOT_EXPORTED)
        else registerReceiver(noisy, filter)
        playback.started(this)
    }

    override fun onBind(intent: Intent?) = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (playback.song == null && !playback.resolving) {
            finishPlayback()
            return START_NOT_STICKY
        }
        // 启动请求发出后，用户可能在服务创建前又按了暂停。
        if (intent?.action == null && !promote()) return START_NOT_STICKY
        intent?.action?.toIntOrNull()?.let { playback.event(it) }
        sync()
        return START_NOT_STICKY
    }

    private fun interruptPlayback() {
        playback.song?.pause()
        if (playback.resolving) playback.event(RplayerPlayback.PAUSE)
        abandonFocus()
    }

    private fun abandonFocus() {
        if (!focused) return
        focused = false
        audio.abandonAudioFocusRequest(focus)
    }

    private fun promote(): Boolean {
        if (foreground) return true
        return try {
            startForeground(ID, notification())
            foreground = true
            true
        } catch (_: RuntimeException) {
            // 窗口已退到后台时系统可能拒绝提升，不能继续无通知播放。
            main.post {
                playback.event(RplayerPlayback.STOP)
                finishPlayback()
            }
            false
        }
    }

    fun sync() {
        val song = playback.song
        if (song == null && !playback.resolving) {
            finishPlayback()
            return
        }
        main.removeCallbacks(expire)
        main.removeCallbacks(tick)
        if (playback.active) {
            // Android 15 后台请求焦点前必须已成为媒体前台服务。
            if (!promote()) return
            if (!focused) {
                focused = audio.requestAudioFocus(focus) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
                if (!focused) {
                    main.post { interruptPlayback() }
                    return
                }
            }
            song?.startPrepared()
            main.postDelayed(tick, 500L)
        } else {
            abandonFocus()
            if (foreground) {
                stopForeground(STOP_FOREGROUND_DETACH)
                foreground = false
            }
            main.postDelayed(expire, 300_000L)
        }
        // 播放中由 MediaPlayer 自行持锁，仅为在线解析和准备阶段补一段有限的唤醒时间。
        val buffering = playback.resolving || (playback.active && song?.state() == 0)
        if (buffering && !resolvingLock.isHeld) resolvingLock.acquire(60_000L)
        if (!buffering && resolvingLock.isHeld) resolvingLock.release()
        val state = when {
            buffering -> PlaybackState.STATE_BUFFERING
            song?.state() == 2 -> PlaybackState.STATE_PLAYING
            else -> PlaybackState.STATE_PAUSED
        }
        session.setMetadata(MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, playback.title)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, playback.artist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, song?.duration()?.toLong() ?: 0L)
            .build())
        session.setPlaybackState(PlaybackState.Builder()
            .setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
                PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_SKIP_TO_NEXT or
                PlaybackState.ACTION_SKIP_TO_PREVIOUS or PlaybackState.ACTION_STOP)
            .setState(state, song?.position()?.toLong() ?: 0L, song?.playingSpeed() ?: 0f)
            .build())
        notifications.notify(ID, notification())
    }

    private fun notification(): Notification {
        val open = PendingIntent.getActivity(this, 0,
            Intent(this, RplayerActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP),
            PendingIntent.FLAG_IMMUTABLE)
        fun control(command: Int) = PendingIntent.getService(this, command,
            Intent(this, PlaybackService::class.java).setAction(command.toString()),
            PendingIntent.FLAG_IMMUTABLE)
        session.setSessionActivity(open)
        return Notification.Builder(this, CHANNEL)
            .setContentTitle(playback.title)
            .setContentText(playback.artist)
            .setContentIntent(open)
            .setSmallIcon(android.R.drawable.ic_media_play)
            .setOnlyAlertOnce(true)
            .setOngoing(playback.active)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken)
                .setShowActionsInCompactView(0, 1, 2))
            .addAction(android.R.drawable.ic_media_previous, "上一首", control(RplayerPlayback.PREVIOUS))
            .apply {
                if (playback.active) addAction(android.R.drawable.ic_media_pause, "暂停", control(RplayerPlayback.PAUSE))
                else addAction(android.R.drawable.ic_media_play, "播放", control(RplayerPlayback.PLAY))
            }
            .addAction(android.R.drawable.ic_media_next, "下一首", control(RplayerPlayback.NEXT))
            .build()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        playback.song?.pause()
        playback.event(RplayerPlayback.STOP)
        finishPlayback()
    }

    fun finishPlayback() {
        main.removeCallbacksAndMessages(null)
        abandonFocus()
        if (resolvingLock.isHeld) resolvingLock.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        foreground = false
        notifications.cancel(ID)
        stopSelf()
    }

    override fun onDestroy() {
        playback.service = null
        main.removeCallbacksAndMessages(null)
        playback.song?.pause()
        abandonFocus()
        if (resolvingLock.isHeld) resolvingLock.release()
        unregisterReceiver(noisy)
        session.release()
        notifications.cancel(ID)
        super.onDestroy()
    }
}
