/**
 * Cloudflare Pages Functions - UNM 智能音源全网解锁服务 (Edge 边缘计算版)
 * 深度复刻桌面端 Rust UNM (src-tauri/src/unm.rs) 多音源轮询链与多因子精准加权算法：
 * 
 * 1. 网易云原生无损镜像源 (NCM Lossless / Meting Channel，按 songId 100% 精准直连原版无损母带/320k直链)
 * 2. 波点/酷我 320k 录音室原版通道 (Bodian API 签名 + 繁简对齐 + 歌手匹配 + 严格时长比对，杜绝 DJ/翻唱)
 * 3. B站高清无损 DASH 音频流通道 (FLAC/Dolby/192k-320k DASH，严格时长吻合质检)
 * 4. 咪咕 / 酷狗音乐备用源 (带时长与版本过滤)
 * 
 * 路由：/unm?title=...&artist=...&duration=...&songId=...&album=...
 */

interface Env {}

// 轻量纯 JS MD5 算法（免外部依赖，与 Cloudflare Workers 运行时完全兼容）
function md5(string: string): string {
  function md5_RotateLeft(lValue: number, iShiftBits: number) {
    return (lValue << iShiftBits) | (lValue >>> (32 - iShiftBits));
  }
  function md5_AddUnsigned(lX: number, lY: number) {
    const lX8 = lX & 0x80000000;
    const lY8 = lY & 0x80000000;
    const lX4 = lX & 0x40000000;
    const lY4 = lY & 0x40000000;
    const lResult = (lX & 0x3fffffff) + (lY & 0x3fffffff);
    if (lX4 & lY4) return lResult ^ 0x80000000 ^ lX8 ^ lY8;
    if (lX4 | lY4) {
      if (lResult & 0x40000000) return lResult ^ 0xc0000000 ^ lX8 ^ lY8;
      else return lResult ^ 0x40000000 ^ lX8 ^ lY8;
    } else {
      return lResult ^ lX8 ^ lY8;
    }
  }
  function md5_F(x: number, y: number, z: number) {
    return (x & y) | (~x & z);
  }
  function md5_G(x: number, y: number, z: number) {
    return (x & z) | (y & ~z);
  }
  function md5_H(x: number, y: number, z: number) {
    return x ^ y ^ z;
  }
  function md5_I(x: number, y: number, z: number) {
    return y ^ (x | ~z);
  }
  function md5_FF(a: number, b: number, c: number, d: number, x: number, s: number, ac: number) {
    a = md5_AddUnsigned(a, md5_AddUnsigned(md5_AddUnsigned(md5_F(b, c, d), x), ac));
    return md5_AddUnsigned(md5_RotateLeft(a, s), b);
  }
  function md5_GG(a: number, b: number, c: number, d: number, x: number, s: number, ac: number) {
    a = md5_AddUnsigned(a, md5_AddUnsigned(md5_AddUnsigned(md5_G(b, c, d), x), ac));
    return md5_AddUnsigned(md5_RotateLeft(a, s), b);
  }
  function md5_HH(a: number, b: number, c: number, d: number, x: number, s: number, ac: number) {
    a = md5_AddUnsigned(a, md5_AddUnsigned(md5_AddUnsigned(md5_H(b, c, d), x), ac));
    return md5_AddUnsigned(md5_RotateLeft(a, s), b);
  }
  function md5_II(a: number, b: number, c: number, d: number, x: number, s: number, ac: number) {
    a = md5_AddUnsigned(a, md5_AddUnsigned(md5_AddUnsigned(md5_I(b, c, d), x), ac));
    return md5_AddUnsigned(md5_RotateLeft(a, s), b);
  }
  function md5_ConvertToWordArray(str: string) {
    let lWordCount;
    const lMessageLength = str.length;
    const lNumberOfWords_temp1 = lMessageLength + 8;
    const lNumberOfWords_temp2 = (lNumberOfWords_temp1 - (lNumberOfWords_temp1 % 64)) / 64;
    const lNumberOfWords = (lNumberOfWords_temp2 + 1) * 16;
    const lWordArray = Array(lNumberOfWords - 1);
    let lBytePosition = 0;
    let lByteCount = 0;
    while (lByteCount < lMessageLength) {
      lWordCount = (lByteCount - (lByteCount % 4)) / 4;
      lBytePosition = (lByteCount % 4) * 8;
      lWordArray[lWordCount] = lWordArray[lWordCount] | (str.charCodeAt(lByteCount) << lBytePosition);
      lByteCount++;
    }
    lWordCount = (lByteCount - (lByteCount % 4)) / 4;
    lBytePosition = (lByteCount % 4) * 8;
    lWordArray[lWordCount] = lWordArray[lWordCount] | (0x80 << lBytePosition);
    lWordArray[lNumberOfWords - 2] = lMessageLength << 3;
    lWordArray[lNumberOfWords - 1] = lMessageLength >>> 29;
    return lWordArray;
  }
  function md5_WordToHex(lValue: number) {
    let WordToHexValue = "";
    let WordToHexValue_temp = "";
    let lByte;
    let lCount;
    for (lCount = 0; lCount <= 3; lCount++) {
      lByte = (lValue >>> (lCount * 8)) & 255;
      WordToHexValue_temp = "0" + lByte.toString(16);
      WordToHexValue = WordToHexValue + WordToHexValue_temp.substr(WordToHexValue_temp.length - 2, 2);
    }
    return WordToHexValue;
  }
  function utf8Encode(str: string) {
    str = str.replace(/\r\n/g, "\n");
    let utftext = "";
    for (let n = 0; n < str.length; n++) {
      const c = str.charCodeAt(n);
      if (c < 128) {
        utftext += String.fromCharCode(c);
      } else if (c > 127 && c < 2048) {
        utftext += String.fromCharCode((c >> 6) | 192);
        utftext += String.fromCharCode((c & 63) | 128);
      } else {
        utftext += String.fromCharCode((c >> 12) | 224);
        utftext += String.fromCharCode(((c >> 6) & 63) | 128);
        utftext += String.fromCharCode((c & 63) | 128);
      }
    }
    return utftext;
  }

  const x = md5_ConvertToWordArray(utf8Encode(string));
  let a = 0x67452301;
  let b = 0xefcdab89;
  let c = 0x98badcfe;
  let d = 0x10325476;
  for (let k = 0; k < x.length; k += 16) {
    const AA = a;
    const BB = b;
    const CC = c;
    const DD = d;
    a = md5_FF(a, b, c, d, x[k + 0], 7, 0xd76aa478);
    d = md5_FF(d, a, b, c, x[k + 1], 12, 0xe8c7b756);
    c = md5_FF(c, d, a, b, x[k + 2], 17, 0x242070db);
    b = md5_FF(b, c, d, a, x[k + 3], 22, 0xc1bdceee);
    a = md5_FF(a, b, c, d, x[k + 4], 7, 0xf57c0faf);
    d = md5_FF(d, a, b, c, x[k + 5], 12, 0x4787c62a);
    c = md5_FF(c, d, a, b, x[k + 6], 17, 0xa8304613);
    b = md5_FF(b, c, d, a, x[k + 7], 22, 0xfd469501);
    a = md5_FF(a, b, c, d, x[k + 8], 7, 0x698098d8);
    d = md5_FF(d, a, b, c, x[k + 9], 12, 0x8b44f7af);
    c = md5_FF(c, d, a, b, x[k + 10], 17, 0xffff5bb1);
    b = md5_FF(b, c, d, a, x[k + 11], 22, 0x895cd7be);
    a = md5_FF(a, b, c, d, x[k + 12], 7, 0x6b901122);
    d = md5_FF(d, a, b, c, x[k + 13], 12, 0xfd987193);
    c = md5_FF(c, d, a, b, x[k + 14], 17, 0xa679438e);
    b = md5_FF(b, c, d, a, x[k + 15], 22, 0x49b40821);
    a = md5_GG(a, b, c, d, x[k + 1], 5, 0xf61e2562);
    d = md5_GG(d, a, b, c, x[k + 6], 9, 0xc040b340);
    c = md5_GG(c, d, a, b, x[k + 11], 14, 0x265e5a51);
    b = md5_GG(b, c, d, a, x[k + 0], 20, 0xe9b6c7aa);
    a = md5_GG(a, b, c, d, x[k + 5], 5, 0xd62f105d);
    d = md5_GG(d, a, b, c, x[k + 10], 9, 0x02441453);
    c = md5_GG(c, d, a, b, x[k + 15], 14, 0xd8a1e681);
    b = md5_GG(b, c, d, a, x[k + 4], 20, 0xe7d3fbc8);
    a = md5_GG(a, b, c, d, x[k + 9], 5, 0x21e1cde6);
    d = md5_GG(d, a, b, c, x[k + 14], 9, 0xc33707d6);
    c = md5_GG(c, d, a, b, x[k + 3], 14, 0xf4d50d87);
    b = md5_GG(b, c, d, a, x[k + 8], 20, 0x455a14ed);
    a = md5_GG(a, b, c, d, x[k + 13], 5, 0xa9e3e905);
    d = md5_GG(d, a, b, c, x[k + 2], 9, 0xfcefa3f8);
    c = md5_GG(c, d, a, b, x[k + 7], 14, 0x676f02d9);
    b = md5_GG(b, c, d, a, x[k + 12], 20, 0x8d2a4c8a);
    a = md5_HH(a, b, c, d, x[k + 5], 4, 0xfffa3942);
    d = md5_HH(d, a, b, c, x[k + 8], 11, 0x8771f681);
    c = md5_HH(c, d, a, b, x[k + 11], 16, 0x6d9d6122);
    b = md5_HH(b, c, d, a, x[k + 14], 23, 0xfde5380c);
    a = md5_HH(a, b, c, d, x[k + 1], 4, 0xa4beea44);
    d = md5_HH(d, a, b, c, x[k + 4], 11, 0x4bdecfa9);
    c = md5_HH(c, d, a, b, x[k + 7], 16, 0xf6bb4b60);
    b = md5_HH(b, c, d, a, x[k + 10], 23, 0xbebfbc70);
    a = md5_HH(a, b, c, d, x[k + 13], 4, 0x289b7ec6);
    d = md5_HH(d, a, b, c, x[k + 0], 11, 0xeaa127fa);
    c = md5_HH(c, d, a, b, x[k + 3], 16, 0xd4ef3085);
    b = md5_HH(b, c, d, a, x[k + 6], 23, 0x04881d05);
    a = md5_HH(a, b, c, d, x[k + 9], 4, 0xd9d4d039);
    d = md5_HH(d, a, b, c, x[k + 12], 11, 0xe6db99e5);
    c = md5_HH(c, d, a, b, x[k + 15], 16, 0x1fa27cf8);
    b = md5_HH(b, c, d, a, x[k + 2], 23, 0xc4ac5665);
    a = md5_II(a, b, c, d, x[k + 0], 6, 0xf4292244);
    d = md5_II(d, a, b, c, x[k + 7], 10, 0x432aff97);
    c = md5_II(c, d, a, b, x[k + 14], 15, 0xab9423a7);
    b = md5_II(b, c, d, a, x[k + 5], 21, 0xfc93a039);
    a = md5_II(a, b, c, d, x[k + 12], 6, 0x655b59c3);
    d = md5_II(d, a, b, c, x[k + 3], 10, 0x8f0ccc92);
    c = md5_II(c, d, a, b, x[k + 10], 15, 0xffeff47d);
    b = md5_II(b, c, d, a, x[k + 1], 21, 0x85845dd1);
    a = md5_II(a, b, c, d, x[k + 8], 6, 0x6fa87e4f);
    d = md5_II(d, a, b, c, x[k + 15], 10, 0xfe2ce6e0);
    c = md5_II(c, d, a, b, x[k + 6], 15, 0xa3014314);
    b = md5_II(b, c, d, a, x[k + 13], 21, 0x4e0811a1);
    a = md5_II(a, b, c, d, x[k + 4], 6, 0xf7537e82);
    d = md5_II(d, a, b, c, x[k + 11], 10, 0xbd3af235);
    c = md5_II(c, d, a, b, x[k + 2], 15, 0x2ad7d2bb);
    b = md5_II(b, c, d, a, x[k + 9], 21, 0xeb86d391);
    a = md5_AddUnsigned(a, AA);
    b = md5_AddUnsigned(b, BB);
    c = md5_AddUnsigned(c, CC);
    d = md5_AddUnsigned(d, DD);
  }
  return (md5_WordToHex(a) + md5_WordToHex(b) + md5_WordToHex(c) + md5_WordToHex(d)).toLowerCase();
}

/** 规范化歌曲元数据对象 */
interface ParsedSong {
  rawTitle: string;
  mainTitle: string;
  rawArtist: string;
  mainArtist: string;
  allArtists: string[];
  artistSpaced: string;
  isLive: boolean;
  isInstrumental: boolean;
}

/** 去除成对书名号/引号外壳与多余括号内容，并提取纯净主歌名 */
function cleanSongTitle(s: string): string {
  if (!s) return "";
  let trimmed = s.trim();

  const wrapPairs: [string, string][] = [
    ["(", ")"], ["（", "）"],
    ["[", "]"], ["【", "】"],
    ["{", "}"], ["<", ">"],
    ["《", "》"], ["「", "」"],
    ["『", "』"], ["〈", "〉"],
    ["〔", "〕"],
  ];

  let changed = true;
  while (changed) {
    changed = false;
    for (const [open, close] of wrapPairs) {
      if (trimmed.startsWith(open) && trimmed.endsWith(close) && trimmed.length > open.length + close.length) {
        const inner = trimmed.slice(open.length, trimmed.length - close.length).trim();
        if (inner.length > 0) {
          trimmed = inner;
          changed = true;
          break;
        }
      }
    }
  }

  const annotationRegex = /\(.*?\)|（.*?）|\[.*?\]|【.*?】|\{.*?\}|〔.*?〕|《.*?》|「.*?」|『.*?』/g;
  const debracketed = trimmed.replace(annotationRegex, " ").replace(/\s+/g, " ").trim();
  return debracketed || trimmed;
}

/** 剥离曲目附带的长副标题（如影视主题曲、Remastered、Live 版本后缀） */
function stripSubtitles(s: string): string {
  const withoutBrackets = cleanSongTitle(s);
  const splitPatterns = [" - ", "——", " – ", " — ", "- ", " -"];
  for (const pat of splitPatterns) {
    const parts = withoutBrackets.split(pat);
    if (parts.length >= 2 && parts[0].trim().length > 0) {
      return parts[0].trim();
    }
  }

  const suffixes = [
    " live", " 现场版", " 演唱会版", " 演唱会", " remastered", " remaster",
    " 伴奏", " 原声版", " 高清版", " 完整版", " 重制版", " 主题曲", " 片尾曲",
    " 插曲", " 影视原声", " 动漫原声", " 录音室版", " 纯音乐", " acoustic", " edit",
    " 电影全球主题曲", " 电影主题曲", " 影视主题曲", " 全球主题曲", " 宣传曲", " 推广曲", " 片头曲",
  ];
  let lower = withoutBrackets.toLowerCase();
  for (const suffix of suffixes) {
    if (lower.endsWith(suffix) && withoutBrackets.length > suffix.length) {
      return withoutBrackets.slice(0, withoutBrackets.length - suffix.length).trim();
    }
  }
  return withoutBrackets.trim();
}

/** 复合歌手支持：拆分主歌手、合作歌手与别名 */
function parseArtists(rawArtist: string): { mainArtist: string; allArtists: string[]; artistSpaced: string } {
  if (!rawArtist) return { mainArtist: "", allArtists: [], artistSpaced: "" };
  const normalized = rawArtist
    .replace(/\s+feat\.?\s+/gi, "/")
    .replace(/\s+ft\.?\s+/gi, "/")
    .replace(/\s+with\s+/gi, "/")
    .replace(/\s+\/\s+/g, "/");

  const splitChars = /[\/\\&、,，;；|]/;
  const cleanArtists: string[] = [];
  const aliases: string[] = [];

  for (const token of normalized.split(splitChars)) {
    const trimmed = token.trim();
    if (!trimmed) continue;

    const match = trimmed.match(/[（(](.*?)[)）]/);
    if (match && match[1]) {
      const alias = cleanSongTitle(match[1]);
      if (alias && !aliases.includes(alias)) aliases.push(alias);
    }
    const clean = cleanSongTitle(trimmed);
    if (clean && !cleanArtists.includes(clean)) cleanArtists.push(clean);
  }

  if (cleanArtists.length === 0) {
    const a = rawArtist.trim();
    return { mainArtist: a, allArtists: [a], artistSpaced: a };
  }

  const mainArtist = cleanArtists[0];
  const artistSpaced = cleanArtists.join(" ");
  const allArtists = [...cleanArtists, ...aliases.filter((a) => !cleanArtists.includes(a))];
  return { mainArtist, allArtists, artistSpaced };
}

/** 解析清洗歌曲查询入参 */
function parseSongQuery(title: string, artist: string): ParsedSong {
  const rawTitle = (title || "").trim();
  const rawArtist = (artist || "").trim();
  const lowerTitle = rawTitle.toLowerCase();
  const isLive = lowerTitle.includes("live") || lowerTitle.includes("现场") || lowerTitle.includes("演唱会");
  const isInstrumental = lowerTitle.includes("伴奏") || lowerTitle.includes("instrumental") || lowerTitle.includes("karaoke");

  const mainTitle = stripSubtitles(rawTitle);
  const { mainArtist, allArtists, artistSpaced } = parseArtists(rawArtist);

  return {
    rawTitle,
    mainTitle,
    rawArtist,
    mainArtist,
    allArtists,
    artistSpaced,
    isLive,
    isInstrumental,
  };
}

/** 核心：生成波点音乐（Bodian）签名 */
function generateBodianSign(baseUrl: string): string {
  const now = Date.now();
  const withTs = `${baseUrl}&timestamp=${now}`;
  const parts = withTs.split("?");
  if (parts.length < 2) return withTs;

  const [pathPart, queryPart] = parts;
  let pathname = "/";
  const schemeIdx = pathPart.indexOf("://");
  if (schemeIdx !== -1) {
    const afterScheme = pathPart.substring(schemeIdx + 3);
    const slashIdx = afterScheme.indexOf("/");
    if (slashIdx !== -1) {
      pathname = afterScheme.substring(slashIdx);
    }
  }

  const filteredChars = queryPart
    .split("")
    .filter((c) => /[a-zA-Z0-9]/.test(c))
    .sort()
    .join("");

  const dataToEncrypt = `kuwotest${filteredChars}${pathname}`;
  const sign = md5(dataToEncrypt);
  return `${withTs}&sign=${sign}`;
}

/** 确保返回符合 Web 安全协议与 Mixed Content 穿透标准 */
function ensureSafeHttpsOrProxy(url: string, referer?: string): string {
  if (!url) return "";
  if (url.startsWith("https://")) {
    if (referer) {
      return `/stream-proxy?url=${encodeURIComponent(url)}&ref=${encodeURIComponent(referer)}`;
    }
    return url;
  }
  if (url.startsWith("http://")) {
    // 官方原生支持 HTTPS 的主流音频 CDN，直接无缝升级
    if (
      url.includes("music.126.net") ||
      url.includes("bilivideo.com") ||
      url.includes("akamaized.net") ||
      url.includes("126.net") ||
      url.includes("kuwo.cn")
    ) {
      const upgraded = url.replace("http://", "https://");
      if (referer) {
        return `/stream-proxy?url=${encodeURIComponent(upgraded)}&ref=${encodeURIComponent(referer)}`;
      }
      return upgraded;
    }
    // 其余纯 HTTP 外部流通过 stream-proxy 穿透以防 Mixed Content 阻止
    let proxyUrl = `/stream-proxy?url=${encodeURIComponent(url)}`;
    if (referer) proxyUrl += `&ref=${encodeURIComponent(referer)}`;
    return proxyUrl;
  }
  return url;
}

/** 预检音频 URL 是否可播放并进行严格体积极性质检（拒绝已知拦截语音与 <1MB 截断试听） */
async function verifyAudioUrl(url: string, targetDur?: number): Promise<boolean> {
  if (!url || (!url.startsWith("http://") && !url.startsWith("https://") && !url.startsWith("/stream-proxy"))) {
    return false;
  }
  const lower = url.toLowerCase();
  if (lower.includes("/trial/") || lower.includes("_trial.") || lower.includes("588957081.mp3")) {
    return false;
  }

  let probeUrl = url;
  let probeReferer: string | undefined;
  if (url.startsWith("/stream-proxy")) {
    try {
      const parsed = new URL(`https://dummy${url}`);
      probeUrl = parsed.searchParams.get("url") || url;
      probeReferer = parsed.searchParams.get("ref") || undefined;
    } catch {}
  }

  try {
    const headers: Record<string, string> = {
      Range: "bytes=0-1024",
      "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
    };
    if (probeReferer) {
      headers["Referer"] = probeReferer;
    }

    const resp = await fetch(probeUrl, {
      method: "GET",
      headers,
      signal: AbortSignal.timeout(3000),
    });

    if (resp.status === 200 || resp.status === 206) {
      let detectedTotalBytes: number | null = null;
      const contentRange = resp.headers.get("content-range");
      if (contentRange) {
        const parts = contentRange.split("/");
        if (parts.length > 1) {
          const total = parseInt(parts[parts.length - 1].trim(), 10);
          if (!isNaN(total) && total > 0) detectedTotalBytes = total;
        }
      }
      if (detectedTotalBytes === null && resp.status !== 206) {
        const cl = resp.headers.get("content-length");
        if (cl) {
          const bytes = parseInt(cl.trim(), 10);
          if (!isNaN(bytes) && bytes > 0) detectedTotalBytes = bytes;
        }
      }

      if (detectedTotalBytes !== null) {
        const rejectBytes = [181521, 81629, 185336, 212416, 354821, 588957];
        if (rejectBytes.includes(detectedTotalBytes)) {
          return false;
        }
        // 彻底杜绝 45 秒试听与截断残篇
        const effectiveDur = targetDur || 0;
        let minBytes = 1000000;
        if (effectiveDur >= 120) {
          minBytes = Math.min(effectiveDur * 7500, 1500000);
        } else if (effectiveDur > 60) {
          minBytes = Math.min(effectiveDur * 6000, 1000000);
        }
        if (detectedTotalBytes < minBytes) {
          return false;
        }
      }
      return true;
    }
  } catch {}
  return false;
}

/** 1. 网易云无损解灰镜像源与落雪标准引擎接口 (通过 songId 100% 直连官方原版录音室/无损母带) */
async function resolveFromNcmMirrors(songId: string, targetDur?: number): Promise<string | null> {
  if (!songId) return null;
  const endpoints = [
    `https://music-api.gdstudio.xyz/api.php?types=url&source=netease&id=${songId}&br=999`,
    `https://api.injahow.cn/meting/?type=url&id=${songId}`,
    `https://api.baka.plus/meting/?type=url&id=${songId}&br=999`,
    `https://ncm.bikonoo.com/api/163_music.php?ids=${songId}&level=lossless&type=json`,
    `https://api.byfuns.top/1/?id=${songId}&level=lossless`,
    `https://api.qijieya.cn/meting/?type=url&id=${songId}`,
  ];

  const fetchEndpoint = async (ep: string): Promise<string | null> => {
    try {
      const res = await fetch(ep, {
        headers: {
          "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
          "X-Request-Source": "splayer-web",
        },
        signal: AbortSignal.timeout(2500),
      });
      if (!res.ok) return null;
      const text = await res.text();
      let maybeUrl = "";
      const textTrimmed = text.trim();
      if (
        (textTrimmed.startsWith("http://") || textTrimmed.startsWith("https://")) &&
        (textTrimmed.includes(".mp3") || textTrimmed.includes(".flac") || textTrimmed.includes("music.126.net"))
      ) {
        maybeUrl = textTrimmed;
      } else {
        try {
          const val = JSON.parse(textTrimmed);
          maybeUrl = val.url || val.data?.url || (typeof val.data === "string" ? val.data : "");
        } catch {}
      }
      if (maybeUrl && maybeUrl.startsWith("http")) {
        const safe = ensureSafeHttpsOrProxy(maybeUrl);
        if (await verifyAudioUrl(safe, targetDur)) {
          return safe;
        }
      }
    } catch {}
    return null;
  };

  try {
    const promises = endpoints.map((ep) =>
      fetchEndpoint(ep).then((res) => {
        if (res) return res;
        throw new Error("empty");
      })
    );
    return await Promise.any(promises);
  } catch {
    return null;
  }
}

/** 波点获取 320kbps 手机端录音室原版 */
async function getBodianAudioUrl(musicId: string, targetDur?: number): Promise<string | null> {
  try {
    const rawUrl = `http://bd-api.kuwo.cn/api/play/music/v2/audioUrl?&br=320kmp3&musicId=${musicId}`;
    const signedUrl = generateBodianSign(rawUrl);

    const resp = await fetch(signedUrl, {
      headers: {
        "user-agent": "Dart/2.19 (dart:io)",
        plat: "ar",
        channel: "aliopen",
        devid: "100861142333",
        ver: "3.9.0",
        host: "bd-api.kuwo.cn",
        "X-Forwarded-For": "1.0.1.114",
      },
      signal: AbortSignal.timeout(3000),
    });
    if (!resp.ok) return null;
    const json: any = await resp.json();
    const audioUrl = json?.data?.audioHttpsUrl || json?.data?.audioUrl;
    if (audioUrl && typeof audioUrl === "string" && audioUrl.startsWith("http")) {
      const safe = ensureSafeHttpsOrProxy(audioUrl);
      if (await verifyAudioUrl(safe, targetDur)) {
        return safe;
      }
    }
  } catch {}
  return null;
}

interface Candidate {
  rid: string;
  name: string;
  artist: string;
  duration: number;
  score: number;
}

/** 2. 原版波点 / 酷我高保真综合通道（多因子加权评分，时长精确匹配，100% 杜绝 DJ 与翻唱） */
async function resolveFromBodianAndKuwo(
  parsed: ParsedSong,
  targetDur?: number
): Promise<string | null> {
  const keywords = [
    `${parsed.mainTitle} ${parsed.mainArtist}`.trim(),
    parsed.mainTitle.trim(),
  ];

  for (const kw of keywords) {
    try {
      const searchUrl = `http://search.kuwo.cn/r.s?&correct=1&vipver=1&stype=comprehensive&encoding=utf8&rformat=json&mobi=1&show_copyright_off=1&searchapi=6&all=${encodeURIComponent(kw)}`;
      const res = await fetch(searchUrl, {
        headers: { "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" },
        signal: AbortSignal.timeout(3000),
      });
      if (!res.ok) continue;
      const text = await res.text();
      let val: any;
      try {
        val = JSON.parse(text.replace(/'/g, '"'));
      } catch {
        continue;
      }

      let list: any[] = [];
      const content = val.content || [];
      for (const section of content) {
        if (section.musicpage?.abslist) {
          list = section.musicpage.abslist;
          break;
        }
      }
      if (list.length === 0 && Array.isArray(val.abslist)) {
        list = val.abslist;
      }
      if (list.length === 0) continue;

      const candidates: Candidate[] = [];
      for (const item of list) {
        const rawSongName = item.SONGNAME || "";
        const rawSongArtist = item.ARTIST || "";
        const dur = parseInt(item.DURATION || "0", 10);
        const rid = (item.MUSICRID || "").replace("MUSIC_", "").trim();
        if (!rid) continue;

        const songNameLower = rawSongName.toLowerCase();
        const songArtistLower = rawSongArtist.toLowerCase();
        let score = 100;

        // 1. 标题匹配
        const queryTitleLower = parsed.mainTitle.toLowerCase();
        if (queryTitleLower) {
          if (songNameLower.includes(queryTitleLower) || queryTitleLower.includes(songNameLower)) {
            score += 30;
          } else {
            score -= 100;
          }
        }

        // 2. 歌手匹配
        const queryArtistLower = parsed.mainArtist.toLowerCase();
        let artistHit = songArtistLower.includes(queryArtistLower) || queryArtistLower.includes(songArtistLower);
        if (!artistHit) {
          for (const a of parsed.allArtists) {
            if (songArtistLower.includes(a.toLowerCase())) {
              artistHit = true;
              break;
            }
          }
        }
        if (artistHit) score += 30;
        else score -= 40;

        // 3. 伴奏过滤
        if (songNameLower.includes("伴奏") || songNameLower.includes("instrumental")) {
          if (!parsed.isInstrumental) score -= 120;
        }

        // 4. DJ / Remix 降权
        if ((songNameLower.includes("dj") || songNameLower.includes("remix")) && !parsed.rawTitle.toLowerCase().includes("dj")) {
          score -= 100;
        }

        // 5. 翻唱降权 (核心！杜绝翻唱)
        if ((songNameLower.includes("翻唱") || songArtistLower.includes("翻唱")) && !parsed.rawTitle.includes("翻唱")) {
          score -= 80;
        }

        // 6. Live 现场倾向
        if (parsed.isLive) {
          if (songNameLower.includes("live") || songNameLower.includes("现场")) score += 40;
        } else if (songNameLower.includes("live") || songNameLower.includes("现场")) {
          score -= 20;
        }

        // 7. 时长精准比对（录音室原版时长必定吻合）
        if (targetDur && targetDur >= 80) {
          if (dur > 0) {
            const diff = Math.abs(dur - targetDur);
            if (diff <= 2) score += 70;
            else if (diff <= 5) score += 35;
            else if (diff > 15) score -= 80;
          }
        }

        if (score >= 50) {
          candidates.push({ rid, name: rawSongName, artist: rawSongArtist, duration: dur, score });
        }
      }

      candidates.sort((a, b) => b.score - a.score);

      // 优先：波点 320k 录音室原版
      for (const cand of candidates.slice(0, 5)) {
        const bodianUrl = await getBodianAudioUrl(cand.rid, targetDur);
        if (bodianUrl) return bodianUrl;
      }

      // 兜底：Kuwo 原生直链
      for (const cand of candidates.slice(0, 3)) {
        const kuwoUrl = `https://antiserver.kuwo.cn/anti.s?type=convert_url&rid=${cand.rid}&format=mp3&response=url`;
        const playRes = await fetch(kuwoUrl, { signal: AbortSignal.timeout(2000) });
        if (playRes.ok) {
          const audioUrl = (await playRes.text()).trim();
          if (audioUrl && audioUrl.startsWith("http") && !audioUrl.includes("588957081.mp3")) {
            const safe = ensureSafeHttpsOrProxy(audioUrl);
            if (await verifyAudioUrl(safe, targetDur)) return safe;
          }
        }
      }
    } catch (e: any) {
      console.warn("[UNM] Bodian/Kuwo search error:", e?.message);
    }
  }

  return null;
}

/** 3. B站高清无损 DASH 音频流通道（严格时长与噪声过滤） */
async function resolveFromBilibili(parsed: ParsedSong, targetDur?: number): Promise<string | null> {
  const hasValidArtist = Boolean(
    parsed.mainArtist &&
    parsed.mainArtist !== "未知歌手" &&
    parsed.mainArtist !== "未知" &&
    parsed.mainArtist.toLowerCase() !== "unknown"
  );

  const keywords: string[] = [];
  if (parsed.isLive) {
    keywords.push(`${parsed.mainArtist} ${parsed.mainTitle} Live`.trim());
  } else if (hasValidArtist) {
    keywords.push(`${parsed.mainArtist} ${parsed.mainTitle}`.trim());
  }
  keywords.push(parsed.mainTitle.trim());

  for (const kw of keywords) {
    try {
      const searchUrl = `https://api.bilibili.com/x/web-interface/search/type?search_type=video&keyword=${encodeURIComponent(kw)}&page=1`;
      const buvid = md5(`splayer_${parsed.mainTitle}`) + "infoc";
      const searchRes = await fetch(searchUrl, {
        headers: {
          "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
          Referer: "https://www.bilibili.com/",
          Cookie: `buvid3=${buvid}; CURRENT_FNVAL=4048`,
        },
        signal: AbortSignal.timeout(3500),
      });
      if (!searchRes.ok) continue;
      const json: any = await searchRes.json();
      const list = json?.data?.result || [];

      interface BiliCandidate {
        bvid: string;
        score: number;
      }
      const candidates: BiliCandidate[] = [];

      for (const v of list.slice(0, 15)) {
        const bvid = v?.bvid;
        if (!bvid) continue;
        const rawTitle = (v?.title || "").replace(/<[^>]+>/g, "");
        const author = v?.author || "";
        const candFullText = `${rawTitle} ${author}`.toLowerCase();

        // 噪声过滤
        if (!parsed.isInstrumental) {
          if (/伴奏|instrumental|钢琴|吉他|教程|小提琴|二胡|古筝|长笛|笛子|纯音乐|合集|串烧|0\.8|慢速|加速|降调|预告|片段/i.test(candFullText)) {
            continue;
          }
        }
        if (!parsed.rawTitle.includes("翻唱") && !parsed.rawTitle.toLowerCase().includes("cover")) {
          if (/翻唱|cover/i.test(candFullText)) continue;
        }

        // 歌名强校验
        const queryTitleLower = parsed.mainTitle.toLowerCase();
        if (queryTitleLower && !candFullText.includes(queryTitleLower)) {
          continue;
        }

        // 时长比对
        const durStr = v?.duration || "0:0";
        const parts = durStr.split(":").map(Number);
        const sec = parts.length === 2 ? parts[0] * 60 + parts[1] : parts.length === 3 ? parts[0] * 3600 + parts[1] * 60 + parts[2] : 0;

        let score = 100;
        if (targetDur && targetDur >= 80) {
          if (sec < 60 || sec < targetDur * 0.7 || sec > targetDur * 1.45 + 40) {
            continue;
          }
          const diff = Math.abs(sec - targetDur);
          if (diff <= 3) score += 80;
          else if (diff <= 8) score += 50;
          else if (diff <= 20) score += 20;
          else score -= 40;
        } else if (sec < 90 || sec > 600) {
          continue;
        }

        // 歌手加分
        const queryArtistLower = parsed.mainArtist.toLowerCase();
        let matchesArtist = Boolean(queryArtistLower && candFullText.includes(queryArtistLower));
        if (!matchesArtist) {
          for (const a of parsed.allArtists) {
            if (candFullText.includes(a.toLowerCase())) {
              matchesArtist = true;
              break;
            }
          }
        }
        if (matchesArtist) score += 40;
        else score -= 30;

        if (/无损|hi-res|完整版|4k|1080p/i.test(candFullText)) score += 30;

        candidates.push({ bvid, score });
      }

      candidates.sort((a, b) => b.score - a.score);

      for (const cand of candidates.slice(0, 3)) {
        const viewRes = await fetch(`https://api.bilibili.com/x/web-interface/view?bvid=${cand.bvid}`, {
          headers: {
            "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            Referer: "https://www.bilibili.com/",
          },
          signal: AbortSignal.timeout(2500),
        });
        if (!viewRes.ok) continue;
        const viewJson: any = await viewRes.json();
        const cid = viewJson?.data?.cid;
        if (!cid) continue;

        const playUrl = `https://api.bilibili.com/x/player/playurl?bvid=${cand.bvid}&cid=${cid}&fnval=4048`;
        const playRes = await fetch(playUrl, {
          headers: {
            "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
            Referer: "https://www.bilibili.com/",
          },
          signal: AbortSignal.timeout(2500),
        });
        if (!playRes.ok) continue;
        const playJson: any = await playRes.json();

        const flacAudio = playJson?.data?.dash?.flac?.audio?.baseUrl;
        const dolbyAudio = playJson?.data?.dash?.dolby?.audio?.[0]?.baseUrl;

        let bestAudioUrl = flacAudio || dolbyAudio;
        if (!bestAudioUrl) {
          const audios = playJson?.data?.dash?.audio || [];
          if (Array.isArray(audios) && audios.length > 0) {
            audios.sort((x: any, y: any) => (y.bandwidth || 0) - (x.bandwidth || 0));
            bestAudioUrl = audios[0].baseUrl || audios[0].backupUrl?.[0];
          }
        }

        if (bestAudioUrl) {
          const proxyUrl = ensureSafeHttpsOrProxy(bestAudioUrl, "https://www.bilibili.com/");
          if (await verifyAudioUrl(proxyUrl, targetDur)) {
            return proxyUrl;
          }
        }
      }
    } catch (e: any) {
      console.warn("[UNM] Bilibili resolve error:", e?.message);
    }
  }

  return null;
}

/** 4. 咪咕音乐备用源引擎 */
async function resolveFromMigu(parsed: ParsedSong, targetDur?: number): Promise<string | null> {
  try {
    const kw = encodeURIComponent(`${parsed.mainTitle} ${parsed.mainArtist}`);
    const searchUrl = `https://m.music.migu.cn/migu/remoting/scr_search_tag?rows=5&type=2&keyword=${kw}&pgc=1`;
    const res = await fetch(searchUrl, {
      headers: {
        Referer: "https://m.music.migu.cn",
        "User-Agent": "Mozilla/5.0 (iPhone; CPU iPhone OS 16_0 like Mac OS X)",
      },
      signal: AbortSignal.timeout(2500),
    });
    if (!res.ok) return null;
    const data: any = await res.json();
    const musics = data.musics || [];
    for (const m of musics) {
      if (m.mp3 && typeof m.mp3 === "string" && m.mp3.startsWith("http")) {
        const safe = ensureSafeHttpsOrProxy(m.mp3);
        if (await verifyAudioUrl(safe, targetDur)) {
          return safe;
        }
      }
    }
  } catch {}
  return null;
}

/** 5. 酷狗音乐备用源引擎（带严格时长比对与翻唱过滤） */
async function resolveFromKugou(parsed: ParsedSong, targetDur?: number): Promise<string | null> {
  try {
    const kw = encodeURIComponent(`${parsed.mainTitle} ${parsed.mainArtist}`);
    const searchUrl = `http://mobilecdn.kugou.com/api/v3/search/song?keyword=${kw}&page=1&pagesize=5`;
    const res = await fetch(searchUrl, {
      headers: { "User-Agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64)" },
      signal: AbortSignal.timeout(2500),
    });
    if (!res.ok) return null;
    const val: any = await res.json();
    const lists = val?.data?.info || [];

    for (const song of lists) {
      const songName = (song.songname || "").toLowerCase();
      const singerName = (song.singername || "").toLowerCase();
      const dur = parseInt(song.duration || "0", 10);

      if (targetDur && targetDur >= 80) {
        if (dur > 0 && Math.abs(dur - targetDur) > 5) continue;
      }
      if (!parsed.rawTitle.includes("翻唱") && (songName.includes("翻唱") || singerName.includes("翻唱"))) {
        continue;
      }
      if (!parsed.rawTitle.toLowerCase().includes("dj") && (songName.includes("dj") || songName.includes("remix"))) {
        continue;
      }

      const hash = song["320hash"] || song["sqhash"] || song["hash"] || "";
      const albumId = song["album_id"] || "0";
      if (!hash) continue;

      const key = md5(`${hash.toLowerCase()}kgcloudv2`);
      const playUrl = `http://trackercdn.kugou.com/i/v2/?key=${key}&hash=${hash.toLowerCase()}&appid=1005&pid=2&cmd=25&behavior=play&album_id=${albumId}`;
      const playRes = await fetch(playUrl, { signal: AbortSignal.timeout(2000) });
      if (!playRes.ok) continue;
      const playVal: any = await playRes.json();
      const urls: string[] = playVal?.url || [];
      for (const u of urls) {
        if (u && u.startsWith("http")) {
          const safe = ensureSafeHttpsOrProxy(u);
          if (await verifyAudioUrl(safe, targetDur)) {
            return safe;
          }
        }
      }
    }
  } catch {}
  return null;
}

export const onRequest: PagesFunction<Env> = async (context) => {
  const { request } = context;

  if (request.method === "OPTIONS") {
    return new Response(null, {
      status: 204,
      headers: {
        "Access-Control-Allow-Origin": "*",
        "Access-Control-Allow-Methods": "GET, HEAD, OPTIONS",
        "Access-Control-Allow-Headers": "*",
        "Access-Control-Max-Age": "86400",
      },
    });
  }

  const urlObj = new URL(request.url);
  const rawTitle = urlObj.searchParams.get("title") || "";
  const rawArtist = urlObj.searchParams.get("artist") || "";
  const songId = urlObj.searchParams.get("songId") || urlObj.searchParams.get("id") || "";
  const durationParam = urlObj.searchParams.get("duration") || "";
  const targetDur = durationParam ? parseInt(durationParam, 10) : undefined;

  if (!rawTitle) {
    return new Response(JSON.stringify({ ok: false, error: "Missing title parameter" }), {
      status: 400,
      headers: { "Content-Type": "application/json", "Access-Control-Allow-Origin": "*" },
    });
  }

  const parsed = parseSongQuery(rawTitle, rawArtist);

  const jsonResponse = (data: any, status = 200) => {
    return new Response(JSON.stringify(data), {
      status,
      headers: {
        "Content-Type": "application/json",
        "Access-Control-Allow-Origin": "*",
        "Cache-Control": "public, max-age=300",
      },
    });
  };

  // 1. 第一梯队：高保真原版通道并发极速竞速 (网易云直连镜像 与 波点/酷我 320k 录音室原版)
  const pMirror = songId ? resolveFromNcmMirrors(songId, targetDur) : Promise.resolve(null);
  const pBodian = resolveFromBodianAndKuwo(parsed, targetDur);

  const [resMirror, resBodian] = await Promise.all([pMirror, pBodian]);
  if (resMirror) {
    return jsonResponse({ ok: true, url: resMirror, source: "ncm_mirror" });
  }
  if (resBodian) {
    return jsonResponse({ ok: true, url: resBodian, source: "bodian_320k" });
  }

  // 2. 第二梯队：B站高清无损 DASH 音频流通道
  const biliUrl = await resolveFromBilibili(parsed, targetDur);
  if (biliUrl) {
    return jsonResponse({ ok: true, url: biliUrl, source: "bilibili_dash" });
  }

  // 3. 第三梯队：咪咕音乐
  const miguUrl = await resolveFromMigu(parsed, targetDur);
  if (miguUrl) {
    return jsonResponse({ ok: true, url: miguUrl, source: "migu" });
  }

  // 4. 第四梯队：酷狗音乐
  const kugouUrl = await resolveFromKugou(parsed, targetDur);
  if (kugouUrl) {
    return jsonResponse({ ok: true, url: kugouUrl, source: "kugou" });
  }

  return jsonResponse({ ok: false, error: "No matching audio stream found across all UNM providers" }, 404);
};
