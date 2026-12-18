/**
 * Cloudflare Pages Functions - 网易云 EAPI 接口反向代理
 * 路由：/netease-interface/* -> https://interface.music.163.com/*
 */

interface Env {}

export const onRequest: PagesFunction<Env> = async (context) => {
  const { request } = context;

  // 处理 OPTIONS 跨域预检
  if (request.method === "OPTIONS") {
    return new Response(null, {
      status: 204,
      headers: {
        "Access-Control-Allow-Origin": "*",
        "Access-Control-Allow-Methods": "GET, POST, OPTIONS",
        "Access-Control-Allow-Headers": "*",
        "Access-Control-Max-Age": "86400",
      },
    });
  }

  const url = new URL(request.url);
  const targetPath = url.pathname.replace(/^\/netease-interface/, "");
  const targetUrl = new URL(`https://interface.music.163.com${targetPath}${url.search}`);

  const forwardHeaders = new Headers();
  forwardHeaders.set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36");
  forwardHeaders.set("Referer", "https://music.163.com");

  // 提取自定义 x-cookie 或标准 Cookie
  const xCookie = request.headers.get("x-cookie") || request.headers.get("cookie");
  if (xCookie) {
    forwardHeaders.set("Cookie", xCookie);
  }

  const contentType = request.headers.get("content-type");
  if (contentType) {
    forwardHeaders.set("Content-Type", contentType);
  }

  const reqInit: RequestInit = {
    method: request.method,
    headers: forwardHeaders,
    redirect: "follow",
  };

  if (request.method !== "GET" && request.method !== "HEAD") {
    reqInit.body = await request.arrayBuffer();
  }

  try {
    const upstreamRes = await fetch(targetUrl.toString(), reqInit);
    const resHeaders = new Headers(upstreamRes.headers);

    // 注入跨域响应头
    resHeaders.set("Access-Control-Allow-Origin", "*");
    resHeaders.set("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
    resHeaders.set("Access-Control-Allow-Headers", "*");

    // 将网易云 set-cookie 暴露给前端 JS (作为 x-set-cookie)
    const setCookie = upstreamRes.headers.get("set-cookie");
    if (setCookie) {
      resHeaders.set("x-set-cookie", setCookie);
      resHeaders.set("Access-Control-Expose-Headers", "x-set-cookie");
    }

    return new Response(upstreamRes.body, {
      status: upstreamRes.status,
      statusText: upstreamRes.statusText,
      headers: resHeaders,
    });
  } catch (err: any) {
    return new Response(JSON.stringify({ code: 500, error: err?.message || "Proxy Error" }), {
      status: 500,
      headers: {
        "Content-Type": "application/json",
        "Access-Control-Allow-Origin": "*",
      },
    });
  }
};
