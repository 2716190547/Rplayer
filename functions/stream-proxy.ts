/**
 * Cloudflare Pages Functions - 音频流式代理（支持 Range 分片与 Referer 防盗链穿透）
 * 路由：/stream-proxy?url=...&ref=...
 */

interface Env {}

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
  const targetUrl = urlObj.searchParams.get("url");
  const referer = urlObj.searchParams.get("ref") || "https://www.bilibili.com/";

  if (!targetUrl) {
    return new Response("Missing url param", { status: 400 });
  }

  const forwardHeaders = new Headers();
  forwardHeaders.set("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36");
  forwardHeaders.set("Referer", referer);

  // 转发 Range 请求头，确保 Safari 可以快进与拖拽进度条
  const range = request.headers.get("range");
  if (range) {
    forwardHeaders.set("Range", range);
  }

  try {
    const upstreamRes = await fetch(targetUrl, {
      method: request.method,
      headers: forwardHeaders,
    });

    const resHeaders = new Headers(upstreamRes.headers);
    resHeaders.set("Access-Control-Allow-Origin", "*");
    resHeaders.set("Access-Control-Allow-Methods", "GET, HEAD, OPTIONS");
    resHeaders.set("Access-Control-Allow-Headers", "*");
    resHeaders.set("Access-Control-Expose-Headers", "Content-Length, Content-Range, Accept-Ranges");

    return new Response(upstreamRes.body, {
      status: upstreamRes.status,
      statusText: upstreamRes.statusText,
      headers: resHeaders,
    });
  } catch (err: any) {
    return new Response("Stream Fetch Failed", { status: 502 });
  }
};
