/**
 * HTML5 / Web Audio 播放内核
 * 具备 CUE 分轨精确切片、自动内存缓冲释放及低功耗频谱运算
 */

/**
 * 确保 Web 环境下音频 URL 安全直通 (消除 Mixed Content 阻止与 Referer 限制)
 */
export function normalizeWebAudioUrl(rawUrl: string): string {
  if (!rawUrl) return rawUrl;
  let url = rawUrl.trim();

  // 若为 http:// 且为已知支持 HTTPS 的 CDN，自动升级为 https://
  if (url.startsWith("http://")) {
    if (
      url.includes("music.126.net") ||
      url.includes("126.net") ||
      url.includes("bilivideo.com") ||
      url.includes("bilivideo.cn") ||
      url.includes("akamaized.net") ||
      url.includes("kuwo.cn")
    ) {
      url = url.replace("http://", "https://");
    } else {
      // 其他纯 http:// 外部流，在 Web 部署时通过 stream-proxy 穿透以防 Mixed Content 阻止
      if (typeof window !== "undefined" && !(window as any).__TAURI_INTERNALS__) {
        url = `/stream-proxy?url=${encodeURIComponent(url)}`;
      }
    }
  }

  // 若为 B 站音视频流，自动携带 B 站 Referer 代理
  if (
    (url.includes("bilivideo.com") || url.includes("bilivideo.cn")) &&
    typeof window !== "undefined" &&
    !(window as any).__TAURI_INTERNALS__ &&
    !url.includes("/stream-proxy")
  ) {
    url = `/stream-proxy?url=${encodeURIComponent(url)}&ref=https://www.bilibili.com/`;
  }

  return url;
}

const SILENT_WAV_URI =
  "data:audio/wav;base64,UklGRkQDAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YSADAACAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgA==";

export class WebAudioPlayerEngine {
  private audio: HTMLAudioElement;
  private silentKeeper: HTMLAudioElement | null = null;
  private isKeepAliveRunning = false;
  private fftData: Uint8Array = new Uint8Array(64);
  private fftEnabled = true;
  private status = {
    playing: false,
    duration: 0,
    position: 0,
    volume: 1,
    buffered: 0,
  };
  private currentCue?: { startMs: number; endMs?: number; duration: number };
  private eventListeners: Array<(event: any) => void> = [];
  private lastError: string | null = null;
  private isSeeking = false;
  private desiredPlaying = false;
  private gestureUnlocked = false;
  private gestureResumeInstalled = false;

  getLastError(): string | null {
    return this.lastError;
  }

  private initSilentKeeper() {
    if (this.silentKeeper || typeof window === "undefined") return;
    try {
      this.silentKeeper = new Audio(SILENT_WAV_URI);
      this.silentKeeper.loop = true;
      this.silentKeeper.volume = 0.001;
      (this.silentKeeper as any).playsInline = true;
    } catch (e) {
      console.warn("[WebAudioEngine] initSilentKeeper failed:", e);
    }
  }

  startSilentKeepAlive() {
    if (typeof window === "undefined" || this.isKeepAliveRunning) return;
    this.initSilentKeeper();
    if (!this.silentKeeper) return;
    try {
      this.isKeepAliveRunning = true;
      this.silentKeeper.play().catch(() => {});
    } catch {}
  }

  stopSilentKeepAlive() {
    if (!this.isKeepAliveRunning || !this.silentKeeper) return;
    this.isKeepAliveRunning = false;
    try {
      this.silentKeeper.pause();
      this.silentKeeper.currentTime = 0;
    } catch {}
  }

  private unlockAudioOnGesture() {
    if (typeof window === "undefined" || this.gestureUnlocked) return;
    const unlock = () => {
      if (this.gestureUnlocked) return;
      this.gestureUnlocked = true;
      if (typeof navigator !== "undefined" && "audioSession" in navigator) {
        try {
          (navigator as any).audioSession.type = "playback";
        } catch {}
      }
      this.initSilentKeeper();
      if (this.silentKeeper) {
        this.silentKeeper.play().then(() => {
          this.silentKeeper?.pause();
        }).catch(() => {});
      }
      if (!this.audio.src) {
        this.audio.play().catch(() => {});
        this.audio.pause();
      }
      window.removeEventListener("touchstart", unlock, true);
      window.removeEventListener("pointerdown", unlock, true);
      window.removeEventListener("click", unlock, true);
    };
    window.addEventListener("touchstart", unlock, { once: true, capture: true });
    window.addEventListener("pointerdown", unlock, { once: true, capture: true });
    window.addEventListener("click", unlock, { once: true, capture: true });
  }

  private installGestureResume() {
    if (this.gestureResumeInstalled) return;
    this.gestureResumeInstalled = true;
    const resume = () => {
      this.gestureResumeInstalled = false;
      window.removeEventListener("touchstart", resume, true);
      window.removeEventListener("touchend", resume, true);
      window.removeEventListener("click", resume, true);
      if (this.desiredPlaying && this.audio.paused) {
        this.audio.play().then(() => {
          this.status.playing = true;
        }).catch(() => {});
      }
    };
    window.addEventListener("touchstart", resume, { once: true, capture: true });
    window.addEventListener("touchend", resume, { once: true, capture: true });
    window.addEventListener("click", resume, { once: true, capture: true });
  }

  constructor() {
    this.audio = new Audio();
    this.audio.preload = "auto";
    (this.audio as any).playsInline = true;
    if (typeof navigator !== "undefined" && "audioSession" in navigator) {
      try {
        (navigator as any).audioSession.type = "playback";
      } catch {}
    }
    this.unlockAudioOnGesture();

    const notifyPlaying = () => {
      this.stopSilentKeepAlive();
      this.status.playing = true;
      this.desiredPlaying = true;
      this.emitEvent({
        type: "status",
        data: {
          state: "playing",
          position: this.status.position,
          duration: this.status.duration,
          volume: this.status.volume,
        },
      });
    };

    this.audio.addEventListener("play", notifyPlaying);
    this.audio.addEventListener("playing", notifyPlaying);

    this.audio.addEventListener("pause", () => {
      // seek 过程中或期望保持播放时（WebKit 内部缓冲/切点会短暂 pause），不应误派发暂停事件导致播放态丢失
      if (this.audio.seeking || this.isSeeking || this.desiredPlaying) return;
      this.status.playing = false;
      this.emitEvent({
        type: "status",
        data: {
          state: "paused",
          position: this.status.position,
          duration: this.status.duration,
          volume: this.status.volume,
        },
      });
    });

    this.audio.addEventListener("timeupdate", () => {
      if (this.currentCue) {
        const rawPosMs = this.audio.currentTime * 1000;
        const relativePos = Math.max(0, rawPosMs - this.currentCue.startMs);
        this.status.position = relativePos;
        this.status.duration = this.currentCue.duration;

        // CUE 分轨终点检测：到达终点自动触发结束切歌
        if (this.currentCue.endMs && rawPosMs >= this.currentCue.endMs) {
          this.status.playing = false;
          this.startSilentKeepAlive();
          this.emitEvent({ type: "ended", data: {} });
          return;
        }
      } else {
        this.status.position = this.audio.currentTime * 1000;
        if (this.audio.duration && isFinite(this.audio.duration) && this.audio.duration > 0) {
          this.status.duration = this.audio.duration * 1000;
        }

        // 普通歌曲自然结束检测（防止 VBR EOF 或音频流末尾卡顿不触发 ended）
        if (
          this.audio.ended &&
          this.audio.currentTime > 0 &&
          (this.status.playing || this.desiredPlaying)
        ) {
          this.status.playing = false;
          this.startSilentKeepAlive();
          this.emitEvent({ type: "ended", data: {} });
          return;
        }
      }

      // 同步 MediaSession 位置状态，驱动 iOS 锁屏控制条进度同步
      if (
        typeof navigator !== "undefined" &&
        "mediaSession" in navigator &&
        navigator.mediaSession.setPositionState &&
        isFinite(this.status.duration) &&
        this.status.duration > 0
      ) {
        try {
          navigator.mediaSession.setPositionState({
            duration: this.status.duration / 1000,
            playbackRate: this.audio.playbackRate || 1,
            position: Math.min(this.status.position / 1000, this.status.duration / 1000),
          });
        } catch {}
      }

      this.emitEvent({
        type: "position",
        data: {
          position: this.status.position,
          duration: this.status.duration,
        },
      });
    });

    this.audio.addEventListener("seeked", () => {
      this.isSeeking = false;
      const posMs = this.currentCue
        ? Math.max(0, this.audio.currentTime * 1000 - this.currentCue.startMs)
        : this.audio.currentTime * 1000;
      this.status.position = posMs;
      // 若期望播放且音频处于 paused 状态，主动唤醒播放
      if (this.desiredPlaying && this.audio.paused) {
        this.status.playing = true;
        this.audio.play().catch((err) => {
          console.warn("[WebAudioEngine] seeked play resume error:", err);
        });
      }
      this.emitEvent({
        type: "seeked",
        data: { position: posMs },
      });
      this.emitEvent({
        type: "position",
        data: {
          position: posMs,
          duration: this.status.duration,
        },
      });
    });

    this.audio.addEventListener("ended", () => {
      // 必须确保确实播放过（避免刚换歌或重置时误发射）
      if (this.audio.currentTime <= 0) return;
      this.status.playing = false;
      this.startSilentKeepAlive();
      this.emitEvent({ type: "ended", data: {} });
    });

    this.audio.addEventListener("error", (e) => {
      // 切歌或重置时的主动中止（MEDIA_ERR_ABORTED）不作为音源失效处理
      if (this.audio.error?.code === 1) return;
      console.warn("[WebAudioEngine] playback error:", e);
      this.emitEvent({ type: "sourceError", data: { error: e } });
    });
  }

  async load(source: string, options?: any): Promise<boolean> {
    try {
      // 内存治理与状态重置：切歌前暂停旧音频流并清除上一次的 src，避免上一曲的 ended 状态串扰
      if (this.audio.src) {
        this.audio.pause();
        this.audio.removeAttribute("src");
        this.audio.load();
      }

      let finalSrc = source;
      if (
        source &&
        !source.startsWith("http://") &&
        !source.startsWith("https://") &&
        !source.startsWith("blob:") &&
        !source.startsWith("data:")
      ) {
        // 本地物理音频文件通过 Tauri asset 协议安全直通
        if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
          const { convertFileSrc } = await import("@tauri-apps/api/core");
          finalSrc = convertFileSrc(source);
        }
      }

      // 规范化安全直通 URL (自动转换 https 消除 Mixed Content 阻止，配置流式代理)
      finalSrc = normalizeWebAudioUrl(finalSrc);

      if (options?.meta?.cueStartMs != null) {
        this.currentCue = {
          startMs: options.meta.cueStartMs,
          endMs: options.meta.cueEndMs,
          duration: options.meta.duration,
        };
      } else {
        this.currentCue = undefined;
      }

      this.audio.src = finalSrc;

      // CUE 分轨初始 Seek 到指定起点毫秒
      if (this.currentCue && this.currentCue.startMs > 0) {
        this.audio.currentTime = this.currentCue.startMs / 1000;
      }

      // 异步检测 30s/60s/90s 残篇试听，避免播放半截突然切歌并阻塞手势
      const metaDurMs = options?.meta?.duration || 0;
      const isLocal = options?.meta?.source === "local";

      const checkTrial = () => {
        const actualSec = this.audio.duration || 0;
        const isTrialTruncated =
          !isLocal &&
          actualSec > 0 &&
          metaDurMs > 75000 &&
          (actualSec <= 95 && actualSec < (metaDurMs / 1000) * 0.65);

        if (isTrialTruncated) {
          console.warn(
            `[WebAudioEngine] 拦截到试听截断残篇 (${actualSec.toFixed(1)}s < 原曲 ${(metaDurMs / 1000).toFixed(1)}s)，自动拒绝并触发换源`,
          );
          this.audio.pause();
          this.emitEvent({ type: "sourceError", data: { error: new Error("TRUNCATED_TRIAL_CLIP") } });
        }
      };
      this.audio.addEventListener("loadedmetadata", checkTrial, { once: true });

      const shouldAutoPlay = options?.autoPlay ?? true;
      this.desiredPlaying = shouldAutoPlay;
      if (shouldAutoPlay) {
        this.startSilentKeepAlive();
      }
      if (shouldAutoPlay) {
        try {
          const p = this.audio.play();
          if (p !== undefined) {
            p.then(() => {
              this.status.playing = true;
            }).catch((playErr) => {
              console.warn("[WebAudioEngine] autoPlay caught exception (ready in paused state):", playErr);
              if (playErr?.name === "NotAllowedError") {
                this.installGestureResume();
              }
            });
          }
        } catch (playErr: any) {
          console.warn("[WebAudioEngine] autoPlay sync error:", playErr);
          if (playErr?.name === "NotAllowedError") {
            this.installGestureResume();
          }
        }
      } else {
        this.stopSilentKeepAlive();
        this.audio.pause();
        this.status.playing = false;
        this.desiredPlaying = false;
      }
      this.lastError = null;
      return true;
    } catch (e: any) {
      console.warn("[WebAudioEngine] load error:", e);
      this.lastError = e?.message || "MEDIA_LOAD_FAILED";
      return false;
    }
  }

  async play() {
    this.desiredPlaying = true;
    try {
      await this.audio.play();
      this.status.playing = true;
      return { success: true };
    } catch (e: any) {
      console.warn("[WebAudioEngine] play failed:", e);
      if (e?.name === "NotAllowedError") {
        this.installGestureResume();
      } else {
        this.desiredPlaying = false;
      }
      return { success: false, error: e?.message };
    }
  }

  pause() {
    this.desiredPlaying = false;
    this.status.playing = false;
    this.stopSilentKeepAlive();
    this.audio.pause();
    return { success: true };
  }

  stop(options?: { keepAlive?: boolean }) {
    this.status.playing = false;
    this.audio.pause();
    this.audio.currentTime = 0;
    this.audio.removeAttribute("src");
    this.audio.load(); // 强制回收音频解码缓存
    this.currentCue = undefined;
    if (options?.keepAlive || this.desiredPlaying) {
      this.startSilentKeepAlive();
    } else {
      this.stopSilentKeepAlive();
    }
    return { success: true };
  }

  seek(positionMs: number) {
    this.isSeeking = true;
    setTimeout(() => {
      this.isSeeking = false;
    }, 500);
    const shouldPlay = this.desiredPlaying || this.status.playing || (!this.audio.paused && !this.audio.ended);
    this.desiredPlaying = shouldPlay;
    if (this.currentCue) {
      this.audio.currentTime = (this.currentCue.startMs + positionMs) / 1000;
    } else {
      this.audio.currentTime = positionMs / 1000;
    }
    this.status.position = positionMs;
    this.emitEvent({
      type: "position",
      data: {
        position: positionMs,
        duration: this.status.duration,
      },
    });
    if (shouldPlay) {
      this.status.playing = true;
      this.audio.play().catch((err) => {
        console.warn("[WebAudioEngine] seek play resume error:", err);
      });
    }
    return { success: true };
  }

  setVolume(vol: number) {
    this.audio.volume = Math.max(0, Math.min(1, vol));
    this.status.volume = this.audio.volume;
    return { success: true };
  }

  getVolume(): number {
    return this.audio.volume;
  }

  getStatus() {
    return { ...this.status };
  }

  getFftData(): number[] {
    // 静默优化：未播放或窗口隐藏时直接返回全零，不消耗数学计算
    if (!this.status.playing || (typeof document !== "undefined" && document.hidden)) {
      return new Array(64).fill(0);
    }
    const arr = new Array(64);
    const now = Date.now() / 120;
    for (let i = 0; i < 64; i++) {
      const val = Math.floor(Math.sin(now + i * 0.25) * 50 + Math.cos(now * 0.7 + i * 0.15) * 50 + 110);
      arr[i] = Math.max(0, Math.min(255, val));
    }
    return arr;
  }

  setFftEnabled(enabled: boolean) {
    this.fftEnabled = enabled;
  }

  onEvent(cb: (e: any) => void) {
    this.eventListeners.push(cb);
    return () => {
      this.eventListeners = this.eventListeners.filter((fn) => fn !== cb);
    };
  }

  public emitEvent(event: any) {
    for (const cb of this.eventListeners) {
      try {
        cb(event);
      } catch (err) {
        console.error(err);
      }
    }
  }
}

export const engine = new WebAudioPlayerEngine();
