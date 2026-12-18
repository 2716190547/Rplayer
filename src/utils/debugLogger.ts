/**
 * 前端轻量本地播放调试日志通道 (PlayDebugLogger)
 * 实时记录换源各环节（官方、UNM、B站、落雪等）耗时、状态与异常，方便现场追踪与诊断。
 */

export interface PlayDebugLog {
  id: number;
  time: string;
  timestamp: number;
  trackId?: string;
  title?: string;
  artist?: string;
  stage: string;
  status: "info" | "success" | "warn" | "error";
  durationMs?: number;
  message: string;
  details?: unknown;
}

const MAX_LOGS = 200;
let logSeq = 0;
const logsRingBuffer: PlayDebugLog[] = [];

function formatTime(d: Date): string {
  const pad = (n: number, z = 2) => String(n).padStart(z, "0");
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}.${pad(d.getMilliseconds(), 3)}`;
}

class PlayDebugLogger {
  private activeTimers = new Map<string, number>();

  log(entry: Omit<PlayDebugLog, "id" | "time" | "timestamp">): PlayDebugLog {
    const now = new Date();
    const item: PlayDebugLog = {
      id: ++logSeq,
      time: formatTime(now),
      timestamp: now.getTime(),
      ...entry,
    };

    logsRingBuffer.push(item);
    if (logsRingBuffer.length > MAX_LOGS) {
      logsRingBuffer.shift();
    }

    // 控制台高亮输出
    const badge = `[PlayDebug] [${item.stage}]`;
    const cost = item.durationMs != null ? ` (${item.durationMs}ms)` : "";
    const meta = item.title ? ` <${item.title} - ${item.artist || "未知"}>` : "";
    const line = `${badge}${meta} ${item.message}${cost}`;

    switch (item.status) {
      case "error":
        console.error(line, item.details ?? "");
        break;
      case "warn":
        console.warn(line, item.details ?? "");
        break;
      case "success":
        console.info(line, item.details ?? "");
        break;
      default:
        console.log(line, item.details ?? "");
        break;
    }

    return item;
  }

  startTimer(key: string): void {
    this.activeTimers.set(key, performance.now());
  }

  endTimer(key: string): number {
    const start = this.activeTimers.get(key);
    this.activeTimers.delete(key);
    return start ? Math.round(performance.now() - start) : 0;
  }

  getLogs(): readonly PlayDebugLog[] {
    return [...logsRingBuffer];
  }

  clear(): void {
    logsRingBuffer.length = 0;
    this.activeTimers.clear();
  }

  print(): void {
    console.table(
      logsRingBuffer.map((l) => ({
        time: l.time,
        stage: l.stage,
        status: l.status,
        costMs: l.durationMs ?? "-",
        song: l.title ? `${l.title} - ${l.artist}` : "-",
        message: l.message,
      })),
    );
  }
}

export const playDebugLogger = new PlayDebugLogger();

// 挂载到全局 window 以便于开发者工具直接调试查看
if (typeof window !== "undefined") {
  (window as any).playDebugLogger = playDebugLogger;
  (window as any).__PLAY_DEBUG_LOGGER__ = playDebugLogger;
  (window as any).__PLAY_DEBUG__ = playDebugLogger;
}
