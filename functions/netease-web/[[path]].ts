/**
 * Cloudflare Pages Functions - 网易云 Web 接口反向代理
 * 路由：/netease-web/* -> https://music.163.com/*
 */

interface Env {}

export const onRequest: PagesFunction<Env> = async (context) => {
  const { request } = context;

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
  const targetPath = url.pathname.replace(/^\/netease-web/, "");
  const targetUrl = new URL(`https://music.163.com${targetPath}${url.search}`);

  const forwardHeaders = new Headers();
  forwardHeaders.set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36");
  forwardHeaders.set("Referer", "https://music.163.com");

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

    resHeaders.set("Access-Control-Allow-Origin", "*");
    resHeaders.set("Access-Control-Allow-Methods", "GET, POST, OPTIONS");
    resHeaders.set("Access-Control-Allow-Headers", "*");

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
