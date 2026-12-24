package dev.rune

import android.content.Context
import android.content.Intent
import android.media.MediaDataSource
import android.media.MediaPlayer
import android.os.Handler
import android.os.Looper
import android.os.PowerManager

class RplayerActivity : RuneActivity() {
    override fun nativeLibraryName(): String {
        val library = super.nativeLibraryName()
        // RuneView 构造期间即可预载第一首歌，需先绑定应用级媒体桥。
        System.loadLibrary(library)
        RplayerPlayback.attach(applicationContext)
        return library
    }

    override fun onStart() {
        super.onStart()
        RplayerPlayback.hidden = false
    }

    override fun onStop() {
        super.onStop()
        RplayerPlayback.hidden = true
        // 补收 onPause 到 onStop 之间没有前台帧可处理的媒体事件。
        RplayerPlayback.event(RplayerPlayback.TICK)
    }

    override fun onDestroy() {
        super.onDestroy()
        if (!isChangingConfigurations) RplayerPlayback.detach()
    }
}

object RplayerPlayback {
    const val TICK = 0
    const val PREVIOUS = 1
    const val NEXT = 2
    const val STOP = 3
    const val PLAY = 4
    const val PAUSE = 5
    private external fun nativeAttach()
    private external fun nativeDetach()
    private external fun nativeEvent(command: Int)

    private lateinit var app: Context
    private val main = Handler(Looper.getMainLooper())
    private var attached = false
    private var starting = false
    var hidden = false
    var service: PlaybackService? = null
    var song: Song? = null
        private set
    var title = "Rplayer"
        private set
    var artist = ""
        private set
    var resolving = false
        private set
    val active get() = resolving || song?.requested() == 1

    fun attach(context: Context) {
        app = context
        nativeAttach()
        attached = true
    }

    fun detach() {
        attached = false
        main.removeCallbacksAndMessages(null)
        nativeDetach()
        song?.release()
        song = null
        resolving = false
        service?.finishPlayback()
    }

    fun event(command: Int) {
        if (attached) nativeEvent(command)
    }

    fun open(source: Any): Song {
        song?.release()
        return Song(app, source).also { song = it }
    }

    fun update(name: String, by: String, mode: Int) {
        title = name
        artist = by
        resolving = mode == 1
        if (mode != 2) song = null
        refresh()
    }

    fun refresh() {
        val running = service
        if (running != null) {
            running.sync()
        } else if (active && !starting && attached) {
            try {
                starting = true
                app.startForegroundService(Intent(app, PlaybackService::class.java))
            } catch (_: RuntimeException) {
                starting = false
                main.post { event(STOP) }
            }
        }
    }

    fun started(instance: PlaybackService) {
        starting = false
        service = instance
    }

    fun changed(track: Song) {
        // 原生 play/pause 也会导致状态变化，等当前 JNI 调用退出再回到 Rust。
        main.post {
            if (attached && track === song) {
                event(TICK)
                refresh()
            }
        }
    }
}

private class Sample(private val bytes: ByteArray) : MediaDataSource() {
    override fun getSize() = bytes.size.toLong()
    override fun close() {}
    override fun readAt(position: Long, buffer: ByteArray, offset: Int, size: Int): Int {
        if (position < 0 || position >= bytes.size) return -1
        val start = position.toInt()
        val count = minOf(size, bytes.size - start)
        bytes.copyInto(buffer, offset, start, start + count)
        return count
    }
}

class Song(context: Context, source: Any) {
    private val player = MediaPlayer()
    private var status = 0 // 预载、就绪、播放、结束、失败，对应 Rust Player::state。
    private var released = false
    private var wanted = false
    private var seekPending = false
    private var rate = 1f
    private var gain = 0.25f
    private var length = 0

    init {
        try {
            player.setAudioAttributes(PlaybackService.attributes)
            player.setWakeMode(context, PowerManager.PARTIAL_WAKE_LOCK)
            player.setOnPreparedListener {
                if (!released) {
                    length = it.duration.coerceAtLeast(0)
                    status = 1
                    volume(gain)
                    RplayerPlayback.changed(this)
                }
            }
            player.setOnCompletionListener {
                if (!released && status == 2) {
                    status = 3
                    wanted = false
                    RplayerPlayback.changed(this)
                }
            }
            player.setOnSeekCompleteListener {
                seekPending = false
                if (!released) RplayerPlayback.changed(this)
            }
            player.setOnErrorListener { _, _, _ ->
                fail()
                true
            }
            if (source is ByteArray) player.setDataSource(Sample(source))
            else player.setDataSource(source as String)
            player.prepareAsync()
        } catch (_: Exception) {
            fail()
        }
    }

    private fun fail() {
        if (released) return
        status = 4
        wanted = false
        seekPending = false
        RplayerPlayback.changed(this)
    }

    fun state() = status
    fun duration() = length
    fun position() = if (!released && status in 1..3) player.currentPosition.coerceAtLeast(0) else 0
    fun requested() = if (wanted) 1 else 0
    fun seeking() = if (seekPending) 1 else 0
    fun playingSpeed() = if (status == 2) rate else 0f

    fun play() {
        if (released || status == 4) return
        wanted = true
        RplayerPlayback.refresh()
    }

    // 服务进入前台并获得音频焦点后才能启动，覆盖切歌期间异步准备的情况。
    fun startPrepared() {
        if (!wanted || released || (status != 1 && status != 3)) return
        try {
            player.start()
            status = 2
            speed(rate)
        } catch (_: IllegalStateException) {
            fail()
        }
    }

    fun pause() {
        if (released || !wanted) return
        wanted = false
        if (status == 2) {
            player.pause()
            status = 1
        }
        RplayerPlayback.changed(this)
    }

    fun seek(ms: Int) {
        if (released || status !in 1..3) return
        seekPending = true
        player.seekTo(ms.toLong(), MediaPlayer.SEEK_CLOSEST)
    }

    fun volume(value: Float) {
        gain = value
        if (!released && status in 1..3) player.setVolume(value, value)
    }

    fun speed(value: Float) {
        rate = value
        // 暂停时设置非零 PlaybackParams 会自动开始播放。
        if (!released && status == 2) {
            try {
                player.playbackParams = player.playbackParams.setSpeed(value)
            } catch (_: IllegalArgumentException) {
                rate = 1f
                player.playbackParams = player.playbackParams.setSpeed(1f)
            }
            RplayerPlayback.changed(this)
        }
    }

    fun release() {
        if (released) return
        released = true
        wanted = false
        player.release()
    }
}
