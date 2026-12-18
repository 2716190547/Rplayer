import { eapi, weapi } from "./neteaseCrypto";

const COOKIE_STORAGE_KEY = "netease_cookie";
const PROFILE_STORAGE_KEY = "netease_user_profile";

export function getStoredCookie(): string {
  try {
    return localStorage.getItem(COOKIE_STORAGE_KEY) || "";
  } catch {
    return "";
  }
}

export function saveStoredCookie(cookie: string): void {
  try {
    const existing = getStoredCookie();
    const existingObj = parseCookieString(existing);
    const incomingObj = parseCookieString(cookie);
    const merged = { ...existingObj, ...incomingObj };
    const mergedStr = cookieObjectToString(merged);
    localStorage.setItem(COOKIE_STORAGE_KEY, mergedStr);
  } catch (e) {
    console.warn("Save netease cookie failed:", e);
  }
}

export function clearStoredCookie(): void {
  try {
    localStorage.removeItem(COOKIE_STORAGE_KEY);
    localStorage.removeItem(PROFILE_STORAGE_KEY);
  } catch (e) {
    console.warn("Clear netease cookie failed:", e);
  }
}

export function getStoredProfile(): any {
  try {
    const raw = localStorage.getItem(PROFILE_STORAGE_KEY);
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

export function saveStoredProfile(profile: any): void {
  try {
    localStorage.setItem(PROFILE_STORAGE_KEY, JSON.stringify(profile));
  } catch (e) {
    console.warn("Save netease profile failed:", e);
  }
}

function parseCookieString(cookieStr: string): Record<string, string> {
  const result: Record<string, string> = {};
  if (!cookieStr) return result;
  cookieStr.split(/[;,]/).forEach((part) => {
    const trimmed = part.trim();
    if (!trimmed) return;
    const eqIdx = trimmed.indexOf("=");
    if (eqIdx > 0) {
      const k = trimmed.slice(0, eqIdx).trim();
      const v = trimmed.slice(eqIdx + 1).trim();
      const lowerKey = k.toLowerCase();
      if (
        !["path", "expires", "domain", "samesite", "httponly", "max-age"].includes(lowerKey)
      ) {
        result[k] = v;
      }
    }
  });
  return result;
}

function cookieObjectToString(obj: Record<string, string>): string {
  return Object.entries(obj)
    .map(([k, v]) => `${k}=${v}`)
    .join("; ");
}

/**
 * 统一网络请求转发
 */
async function sendRequest(
  url: string,
  bodyParams: Record<string, string>,
  headers: Record<string, string> = {},
): Promise<{ status: number; body: any; cookie: string[] }> {
  // 1. 在 Tauri 原生桌面环境中，直接走 Rust 后端穿透 CORS
  if (typeof window !== "undefined" && (window as any).__TAURI_INTERNALS__) {
    try {
      const { invoke } = await import("@tauri-apps/api/core");
      const resp: any = await invoke("fetch_netease_api", {
        url,
        bodyParams,
        headers,
      });

      if (resp && resp.cookie && Array.isArray(resp.cookie)) {
        for (const c of resp.cookie) {
          saveStoredCookie(c);
        }
      }

      let parsedBody: any = {};
      try {
        parsedBody = typeof resp.body === "string" ? JSON.parse(resp.body) : resp.body;
      } catch {
        parsedBody = resp.body;
      }

      return {
        status: resp.status,
        body: parsedBody,
        cookie: resp.cookie || [],
      };
    } catch (e: any) {
      console.warn("[neteaseApi] Rust fetch failed, falling back to web fetch:", e);
    }
  }

  // 2. 在浏览器 Web 预览开发环境中，走 Vite Proxy 绕过跨域限制
  let targetUrl = url;
  if (url.startsWith("https://interface.music.163.com")) {
    targetUrl = url.replace("https://interface.music.163.com", "/netease-interface");
  } else if (url.startsWith("https://music.163.com")) {
    targetUrl = url.replace("https://music.163.com", "/netease-web");
  }

  try {
    const form = new URLSearchParams(bodyParams);
    const res = await fetch(targetUrl, {
      method: "POST",
      headers: {
        "Content-Type": "application/x-www-form-urlencoded",
        ...headers,
      },
      body: form.toString(),
    });

    const cookieHeader = res.headers.get("x-set-cookie") || res.headers.get("set-cookie") || "";
    if (cookieHeader) {
      saveStoredCookie(cookieHeader);
    }
    const cookies = cookieHeader ? [cookieHeader] : [];

    let json: any = {};
    try {
      json = await res.json();
    } catch {
      json = {};
    }

    return {
      status: res.status,
      body: json,
      cookie: cookies,
    };
  } catch (err: any) {
    console.warn("[neteaseApi] fetch failed:", err);
    return {
      status: 500,
      body: { code: 500, message: err?.message || "Network Error" },
      cookie: [],
    };
  }
}

/**
 * 执行 EAPI 请求 (网易云官方客户端协议)
 */
async function requestEapi(uri: string, data: Record<string, any> = {}): Promise<any> {
  const storedCookie = getStoredCookie();
  const cookieObj = parseCookieString(storedCookie);

  const header = {
    osver: cookieObj.osver || "Windows 10",
    deviceId: cookieObj.deviceId || "0000000000000000",
    os: cookieObj.os || "pc",
    appver: cookieObj.appver || "2.9.7",
    versioncode: "140",
    __csrf: cookieObj.__csrf || "",
    channel: "netease",
    requestId: `${Date.now()}_0001`,
    ...(cookieObj.MUSIC_U ? { MUSIC_U: cookieObj.MUSIC_U } : {}),
  };

  data.header = header;
  const encrypted = eapi(uri, data);
  const cookieStr = cookieObjectToString({
    ...cookieObj,
    ...header,
  });

  const url = `https://interface.music.163.com/eapi${uri.slice(4)}`;
  const res = await sendRequest(
    url,
    { params: encrypted.params },
    {
      "x-cookie": cookieStr,
    },
  );

  const body = res.body || {};
  if (res.cookie && res.cookie.length > 0 && !body.cookie) {
    body.cookie = res.cookie.join("; ");
  }
  return body;
}

/**
 * 网易云 API 路由分发器
 */
export async function callNeteaseApi(name: string, params: Record<string, any> = {}): Promise<any> {
  switch (name) {
    // 扫码登录：获取二维码 unikey
    case "login_qr_key": {
      const res = await requestEapi("/api/login/qrcode/unikey", { type: 1 });
      return {
        code: 200,
        data: {
          code: 200,
          unikey: res.unikey || res.data?.unikey,
        },
      };
    }

    // 扫码登录：轮询扫码状态
    case "login_qr_check": {
      const key = params.key;
      const res = await requestEapi("/api/login/qrcode/client/login", { key, type: 1 });
      const code = res.code !== undefined ? Number(res.code) : 801;

      // 若扫码已确认 (803)，自动保存下发的 Cookie 与个人信息
      if (code === 803 && (res.cookie || res.body?.cookie)) {
        const rawCookie = res.cookie || res.body?.cookie;
        saveStoredCookie(rawCookie);
        if (res.nickname || res.avatarUrl) {
          saveStoredProfile({
            userId: res.userId || 10001,
            nickname: res.nickname || "网易云用户",
            avatarUrl: res.avatarUrl,
          });
        }
      }
      return {
        code,
        cookie: res.cookie,
        nickname: res.nickname,
        avatarUrl: res.avatarUrl,
        message: res.message,
      };
    }

    // 登录状态与 Profile 获取 (EAPI 官方客户端方式)
    case "login_status": {
      const storedCookie = getStoredCookie();
      const hasMusicU = storedCookie.includes("MUSIC_U");
      let cachedProfile = getStoredProfile();

      // 清除历史脏数据：避免无有效 MUSIC_U 时残留 10001 游客账号
      if (cachedProfile && cachedProfile.userId === 10001 && !hasMusicU) {
        cachedProfile = null;
        clearStoredCookie();
      }

      let profileData: any = null;
      let accountData: any = null;

      if (hasMusicU || cachedProfile) {
        try {
          const res = await requestEapi("/api/w/nuser/account/get", {});
          if (res && (res.profile || res.data?.profile || res.account || res.data?.account)) {
            profileData = res.profile || res.data?.profile;
            accountData = res.account || res.data?.account;
          }
        } catch (err) {
          console.warn("[login_status] remote get failed:", err);
        }
      }

      // 仅当本地有先前已登录过的真实 Profile 凭证时，在弱网或接口瞬断时才兜底恢复
      if (!profileData && cachedProfile && cachedProfile.userId !== 10001) {
        profileData = cachedProfile;
        accountData = { id: profileData.userId };
      }

      if (profileData) {
        saveStoredProfile(profileData);
      } else {
        localStorage.removeItem(PROFILE_STORAGE_KEY);
      }

      return {
        code: 200,
        data: {
          profile: profileData,
          account: accountData,
        },
        profile: profileData,
        account: accountData,
      };
    }

    // 登录续期
    case "login_refresh": {
      const res = await requestEapi("/api/login/token/refresh", {});
      return res;
    }

    // 登出
    case "logout": {
      clearStoredCookie();
      return { code: 200 };
    }

    // 用户云盘曲目
    case "user_cloud": {
      const res = await requestEapi("/api/v1/cloud/get", {
        limit: params.limit || 30,
        offset: params.offset || 0,
      });
      return res;
    }

    // 用户云盘删除
    case "user_cloud_del": {
      const ids = Array.isArray(params.id) ? params.id : [params.id];
      const res = await requestEapi("/api/cloud/del", {
        songIds: ids,
      });
      return res;
    }

    // 用户歌单
    case "user_playlist": {
      const res = await requestEapi("/api/user/playlist", {
        uid: params.uid,
        limit: params.limit || 60,
        offset: params.offset || 0,
      });
      return res;
    }

    // 用户详情
    case "user_detail": {
      const res = await requestEapi(`/api/v1/user/detail/${params.uid}`, {});
      return res;
    }

    // 用户子数据（歌单数/收藏数）
    case "user_subcount": {
      const res = await requestEapi("/api/subcount", {});
      return res;
    }

    // 每日推荐歌曲
    case "recommend_songs": {
      const res = await requestEapi("/api/v3/discovery/recommend/songs", {});
      return res;
    }

    // 推荐歌单
    case "recommend_resource": {
      const res = await requestEapi("/api/v1/discovery/recommend/resource", {});
      return res;
    }

    // 推荐内容 / 个性化推荐
    case "personalized": {
      const res = await requestEapi("/api/personalized", {
        limit: params.limit || 30,
      });
      return res;
    }

    // 歌单详情
    case "playlist_detail": {
      const res = await requestEapi("/api/v6/playlist/detail", {
        id: params.id,
        n: 100000,
        s: 8,
      });
      return res;
    }

    // 歌曲详情 (获取歌曲名、歌手、专辑封面)
    case "song_detail": {
      let ids = params.ids || (params.id ? [params.id] : []);
      if (typeof ids === "string") {
        ids = ids.split(",").map((s: string) => s.trim()).filter(Boolean);
      } else if (!Array.isArray(ids)) {
        ids = [ids];
      }
      const res = await requestEapi("/api/v3/song/detail", {
        c: JSON.stringify(ids.map((id: any) => ({ id }))),
      });
      return res;
    }

    // 歌曲音频 URL (官方接口)
    case "song_url":
    case "song_url_v1": {
      let ids = params.ids;
      if (!ids && params.id) {
        ids = Array.isArray(params.id) ? params.id : [params.id];
      }
      if (typeof ids === "string") {
        ids = ids.split(",");
      }
      const res = await requestEapi("/api/song/enhance/player/url/v1", {
        ids: JSON.stringify(ids || []),
        level: params.level || "standard",
        encodeType: "flac",
      });
      return res;
    }

    // 歌词接口
    case "lyric_new":
    case "lyric": {
      const res = await requestEapi("/api/song/lyric/v1", {
        id: params.id,
        cp: false,
        tv: 0,
        lv: 0,
        rv: 0,
        kv: 0,
        yv: 0,
        ytv: 0,
        yrv: 0,
      });
      return res;
    }

    // 搜索
    case "search": {
      const res = await requestEapi("/api/search/get/web", {
        s: params.keywords,
        type: params.type || 1,
        limit: params.limit || 30,
        offset: params.offset || 0,
      });
      return res;
    }

    // 全量聚合云搜索 (单曲/专辑/歌手/歌单)
    case "cloudsearch": {
      const res = await requestEapi("/api/cloudsearch/pc", {
        s: params.keywords || "",
        type: String(params.type ?? 1),
        limit: params.limit ?? 30,
        offset: params.offset ?? 0,
        total: true,
      });
      return res;
    }

    // 搜索实时联想推荐
    case "search_suggest": {
      const res = await requestEapi("/api/search/suggest/web", {
        s: params.keywords || "",
      });
      return res;
    }

    // 综合多维度匹配
    case "search_multimatch": {
      const res = await requestEapi("/api/search/suggest/multimatch", {
        s: params.keywords || "",
        type: String(params.type ?? 1),
      });
      return res;
    }

    // 喜欢/取消喜欢音乐
    case "like": {
      const res = await requestEapi("/api/mobile/mp/like", {
        trackId: params.id || params.trackId,
        like: params.like !== false,
        time: 3,
      });
      return res;
    }

    // 喜欢音乐 ID 列表
    case "likelist": {
      const res = await requestEapi("/api/song/like/list", {
        uid: params.uid,
      });
      return {
        code: 200,
        ids: res.ids || res.data || [],
        checkPoint: res.checkPoint,
      };
    }

    // 搜索热榜 / 热搜
    case "search_hot_detail":
    case "search_hot": {
      const res = await requestEapi("/api/search/hot/detail", {});
      return {
        code: 200,
        data: Array.isArray(res.data) ? res.data : (res.data?.list || []),
      };
    }

    // 收藏专辑列表
    case "album_sublist": {
      const res = await requestEapi("/api/album/sublist", {
        limit: params.limit || 50,
        offset: params.offset || 0,
      });
      return {
        code: 200,
        data: res.data || [],
        count: res.count || 0,
        hasMore: res.hasMore || false,
      };
    }

    // 收藏歌手列表
    case "artist_sublist": {
      const res = await requestEapi("/api/artist/sublist", {
        limit: params.limit || 50,
        offset: params.offset || 0,
      });
      return {
        code: 200,
        data: res.data || [],
        count: res.count || 0,
        hasMore: res.hasMore || false,
      };
    }

    // 用户等级
    case "user_level": {
      const res = await requestEapi("/api/user/level", {});
      return {
        code: 200,
        data: res.data || { level: 8, info: "" },
      };
    }

    // 热门歌手
    case "top_artists": {
      const res = await requestEapi("/api/artist/top", {
        limit: params.limit || 50,
        offset: params.offset || 0,
      });
      return {
        code: 200,
        artists: res.artists || [],
        more: res.more || false,
      };
    }

    // 新碟上架
    case "album_new": {
      const res = await requestEapi("/api/album/new", {
        limit: params.limit || 30,
        offset: params.offset || 0,
        area: params.area || "ALL",
      });
      return {
        code: 200,
        albums: res.albums || [],
        total: res.total || 0,
      };
    }

    // 专辑详情
    case "album": {
      const res = await requestEapi(`/api/v1/album/${params.id}`, {});
      return res;
    }

    // 收藏/取消收藏专辑
    case "album_sub": {
      const res = await requestEapi(`/api/album/${params.t === 1 ? "sub" : "unsub"}`, {
        id: params.id,
      });
      return res;
    }

    // 歌手详情
    case "artists": {
      const res = await requestEapi(`/api/v1/artist/${params.id}`, {});
      return res;
    }

    // 歌手单曲列表
    case "artist_songs": {
      const res = await requestEapi("/api/v1/artist/songs", {
        id: params.id,
        offset: params.offset || 0,
        limit: params.limit || 50,
        order: params.order || "hot",
        private_cloud: "true",
        work_type: 1,
      });
      return res;
    }

    // 歌手专辑列表
    case "artist_album": {
      const res = await requestEapi(`/api/artist/albums/${params.id}`, {
        limit: params.limit || 200,
        offset: params.offset || 0,
        total: true,
      });
      return res;
    }

    // 收藏/取消收藏歌手
    case "artist_sub": {
      const res = await requestEapi(`/api/artist/${params.t === 1 ? "sub" : "unsub"}`, {
        artistId: params.id,
        artistIds: `[${params.id}]`,
      });
      return res;
    }

    // 歌单增删歌曲
    case "playlist_tracks": {
      const trackIds = typeof params.tracks === "string" ? params.tracks : JSON.stringify(params.tracks || params.trackIds || []);
      const res = await requestEapi("/api/playlist/manipulate/tracks", {
        op: params.op,
        pid: params.pid,
        trackIds,
      });
      return res;
    }

    // 新建歌单
    case "playlist_create": {
      const res = await requestEapi("/api/playlist/create", {
        name: params.name,
        privacy: params.privacy || 0,
        type: "NORMAL",
      });
      return res;
    }

    // 删除歌单
    case "playlist_delete": {
      const res = await requestEapi("/api/playlist/delete", {
        id: params.id,
        pid: params.id,
      });
      return res;
    }

    // 改歌单名
    case "playlist_name_update": {
      const res = await requestEapi("/api/playlist/update/name", {
        id: params.id,
        name: params.name,
      });
      return res;
    }

    // 改歌单描述
    case "playlist_desc_update": {
      const res = await requestEapi("/api/playlist/desc/update", {
        id: params.id,
        desc: params.desc || "",
      });
      return res;
    }

    // 收藏/取消收藏歌单
    case "playlist_subscribe": {
      const res = await requestEapi("/api/playlist/subscribe", {
        id: params.id,
        t: params.t,
      });
      return res;
    }

    // 私人 FM
    case "personal_fm": {
      const res = await requestEapi("/api/v1/radio/get", {});
      return res;
    }

    // 心动模式
    case "playmode_intelligence": {
      const res = await requestEapi("/api/playmode/intelligence/list", {
        songId: params.id,
        type: "fromPlaylist",
        playlistId: params.pid,
      });
      return res;
    }

    default: {
      console.warn("[neteaseApi] Unhandled api name:", name, params);
      return { code: 200, data: [] };
    }
  }
}
