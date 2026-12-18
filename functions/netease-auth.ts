/** 仅在服务端显式配置后启用口令登录。 */
interface Env {
  AUTH_PIN?: string;
  NETEASE_COOKIE?: string;
}

export const onRequest: PagesFunction<Env> = async ({ request, env }) => {
  const headers = { "Content-Type": "application/json", "Cache-Control": "no-store" };
  const fail = (status: number, error: string) =>
    new Response(JSON.stringify({ ok: false, error }), { status, headers });

  if (request.method !== "POST") return fail(405, "Method Not Allowed");

  const pin = env.AUTH_PIN;
  const cookie = env.NETEASE_COOKIE?.trim();
  if (!pin || !/^\d{6}$/.test(pin) || !cookie) return fail(503, "未配置口令登录");

  const body = (await request.json().catch(() => null)) as { pin?: unknown } | null;
  if (typeof body?.pin !== "string" || body.pin.trim() !== pin) return fail(401, "口令错误");

  return new Response(JSON.stringify({ ok: true, cookie }), { headers });
};
