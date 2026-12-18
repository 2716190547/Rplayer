import { useSettingsStore } from "@/stores/settings";
import { useStatusStore } from "@/stores/status";
import { formatTime } from "@/utils/time";
import type { TimeFormat } from "@/types/settings";

/** 歌曲播放时间显示类型 */
type TimeDisplayType = "current" | "total" | "remaining";

// 歌曲播放时间显示格式所对应的两个时间的显示类型
// 保证进度条前（左侧）始终为当前已播放时间，右侧可显示总时长或倒计时剩余时间
const timeFormatConfig: Record<TimeFormat, [TimeDisplayType, TimeDisplayType]> = {
  "current-total": ["current", "total"],
  "remaining-total": ["current", "remaining"],
  "current-remaining": ["current", "remaining"],
};

// 所有的歌曲播放时间显示格式（在当前/总时长与当前/剩余时间之间切换）
const timeFormats: TimeFormat[] = ["current-total", "current-remaining"];

/**
 * 歌曲播放时间格式化
 * 支持点击切换时间显示格式（已播放/总时长、已播放/剩余时间）
 */
export const useTimeFormat = () => {
  const statusStore = useStatusStore();
  const settingsStore = useSettingsStore();

  /**
   * 获取时间显示字符串
   * @param index - 值在 timeFormatConfig 的数组中的 index（0 为进度条前，1 为进度条后）
   */
  const useTimeDisplay = (index: 0 | 1) =>
    computed(() => {
      const format = settingsStore.player.timeFormat;
      const config = timeFormatConfig[format] ?? timeFormatConfig["current-total"];
      const display = config[index];
      switch (display) {
        case "current":
          return formatTime(statusStore.position);
        case "total":
          return formatTime(statusStore.duration);
        case "remaining": {
          const remainingMs = Math.max(0, statusStore.duration - statusStore.position);
          return "-" + formatTime(remainingMs);
        }
        default:
          return "";
      }
    });

  /** 切换时间格式 */
  const toggleTimeFormat = () => {
    settingsStore.player.timeFormat =
      settingsStore.player.timeFormat === "current-remaining"
        ? "current-total"
        : "current-remaining";
  };

  return {
    timeDisplay: [useTimeDisplay(0), useTimeDisplay(1)] as const,
    toggleTimeFormat,
  };
};
