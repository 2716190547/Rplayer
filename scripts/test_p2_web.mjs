import assert from "node:assert/strict";
import { globSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { preview } from "vite";
import { chromium } from "../target/p2-browser/node_modules/playwright-core/index.mjs";

const executablePath =
  process.env.CHROME_BIN ||
  globSync(
    join(
      homedir(),
      "Library/Caches/ms-playwright/chromium_headless_shell-*/*/chrome-headless-shell",
    ),
  ).at(-1);

test("P2-01 / P3-04 首播、断网拖动、切歌、离线包与返回 Vue", { timeout: 60000 }, async (t) => {
  const server = await preview({
    configFile: false,
    build: { outDir: "target/p2-web" },
    preview: { host: "127.0.0.1", port: 0, cors: false },
    appType: "mpa",
  });
  t.after(() => server.close());
  const origin = "http://127.0.0.1:" + server.httpServer.address().port;
  const base = new URL("/rune/", origin);
  const manifest = await (await fetch(new URL("manifest.webmanifest", base))).json();
  assert.equal(new URL(manifest.start_url, base).href, base.href);
  assert.equal(new URL(manifest.scope, base).href, base.href);
  assert.equal(manifest.icons.find((item) => item.purpose === "maskable")?.sizes, "512x512");
  const browser = await chromium.launch({
    executablePath,
    args: ["--autoplay-policy=user-gesture-required"],
  });
  t.after(() => browser.close());
  for (const disableGPU of [true, false]) {
    const context = await browser.newContext({ viewport: { width: 900, height: 600 } });
    await context.route("**/*", (route) => {
      const url = new URL(route.request().url());
      return url.origin === origin || url.protocol === "blob:" ? route.continue() : route.abort();
    });
    const page = await context.newPage();
    page.setDefaultTimeout(6000);
    const errors = [];
    page.on("pageerror", (err) => errors.push(err.message));
    await page.addInitScript((disableGPU) => {
      if (disableGPU) Object.defineProperty(navigator, "gpu", { value: undefined });
      const probe = (window.probe = { audio: [], first: 0, glDraw: 0 });
      // 只观测测试页创建的元素。保留原生的 play、seek 和绘制实现。
      const create = document.createElement.bind(document);
      document.createElement = (tag, ...args) => {
        const element = create(tag, ...args);
        if (tag === "audio") probe.audio.push(element);
        return element;
      };
      const draw = WebGL2RenderingContext.prototype.drawArrays;
      WebGL2RenderingContext.prototype.drawArrays = function (...args) {
        const result = draw.apply(this, args);
        if (!probe.glDraw && this.canvas.matches?.("[data-rune-cpu]"))
          probe.glDraw = Math.round(performance.now());
        return result;
      };
      document.addEventListener("runegpufallback", (e) => {
        probe.fallback = e.detail.stage;
      });
      function frame() {
        if (document.querySelector("[data-rune-a11y]")?.textContent.includes("440Hz")) {
          probe.first = Math.round(performance.now());
        } else requestAnimationFrame(frame);
      }
      requestAnimationFrame(frame);
    }, disableGPU);
    await page.goto(origin + "/rune/");
    await page.waitForFunction(
      () =>
        probe.first &&
        probe.audio[0]?.duration === 20 &&
        document.querySelector("[data-rune-a11y]").textContent.includes("00:20"),
    );
    const read = () =>
      page.evaluate(() => ({
        paused: probe.audio.map((a) => a.paused),
        position: probe.audio.at(-1).currentTime,
        text: document.querySelector("[data-rune-a11y]").textContent,
      }));
    const timing = await page.evaluate(() => ({
      first: probe.first,
      glDraw: probe.glDraw,
      fallback: probe.fallback,
      bytes: [
        ...performance.getEntriesByType("navigation"),
        ...performance.getEntriesByType("resource"),
      ]
        .filter((entry) => entry.name.startsWith(location.origin + "/rune/"))
        .reduce((sum, entry) => sum + entry.encodedBodySize, 0),
    }));
    console.log(browser.version(), { disableGPU, ...timing });
    if (disableGPU) {
      assert.equal(timing.fallback, "init");
      assert.ok(timing.glDraw > 0);
    }
    const links = await page
      .locator('link[rel*="icon"]')
      .evaluateAll((items) => items.map((item) => item.getAttribute("href")));
    assert.equal(links.length, 5);
    for (const path of [...links, ...manifest.icons.map((item) => item.src)]) {
      assert.ok(path.startsWith("./icons/"));
      const response = await fetch(new URL(path, base));
      assert.ok(response.ok && response.headers.get("content-type").startsWith("image/"), path);
    }
    const clickLabel = async (text) => {
      const label = page.locator("[data-rune-a11y]").getByText(text, { exact: true });
      await label.waitFor({ state: "attached" });
      const box = await label.boundingBox();
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    };
    await clickLabel("全屏歌词");
    await page.waitForFunction(() =>
      document.querySelector("[data-rune-a11y]").textContent.includes("低音轻轻响"),
    );
    const initial = await read();
    assert.deepEqual(initial.paused, [true]);
    assert.match(initial.text, /低音轻轻响/);
    // 900 × 600 全屏歌词页，底部时间标签之间的进度条宽 336px。
    await page.mouse.click(450, 549);
    await page.waitForFunction(() => !probe.audio[0].paused && probe.audio[0].currentTime > 0.4);
    await page.mouse.click(450, 549);
    await page.waitForFunction(() => probe.audio[0].paused);
    await context.setOffline(true);
    assert.equal(
      await page.evaluate(() =>
        fetch("./low.wav", { cache: "no-store" }).then(
          () => true,
          () => false,
        ),
      ),
      false,
    );
    const cached = () =>
      new Promise((resolve, reject) => {
        const open = indexedDB.open("rplayer-preview");
        open.onerror = () => reject(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const request = db.transaction("samples").objectStore("samples").get("p0-v1");
          request.onsuccess = () =>
            resolve(
              request.result?.map((item) => [
                item.audio.size,
                item.cover.length,
                JSON.parse(item.lyrics).length,
              ]),
            );
          request.onerror = () => reject(request.error);
          db.close();
        };
      });
    const end = await page
      .locator("[data-rune-a11y]")
      .getByText("00:20", { exact: true })
      .boundingBox();
    const barRight = end.x - 14;
    const barY = end.y + end.height / 2;
    await page.mouse.move(barRight - 330, barY);
    await page.mouse.down();
    await page.mouse.move(barRight - 84, barY, { steps: 8 });
    await page.mouse.up();
    await page.waitForFunction(
      () => !probe.audio[0].seeking && probe.audio[0].currentTime >= 14.95,
    );
    await page.waitForFunction(() =>
      document.querySelector("[data-rune-a11y]").textContent.includes("The last note"),
    );
    const sought = await read();
    console.log({ end, barRight, position: sought.position });
    assert.match(sought.text, /余音慢慢散/);
    assert.ok(Math.abs(sought.position - 15) < 0.05);
    assert.equal(await page.evaluate(cached), undefined);
    await page.mouse.click(450, 549);
    await page.waitForFunction(() => probe.audio[0].currentTime > 15.25);
    await page.waitForFunction(cached);
    const files = await page.evaluate(cached);
    assert.equal(files.length, 2);
    for (const [bytes, cover, lines] of files) {
      assert.equal(bytes, 960044);
      assert.ok(cover > 0);
      assert.equal(lines, 4);
    }
    await page.mouse.click(514, 549);
    await page.waitForFunction(() => probe.audio.length === 2 && probe.audio[1].duration === 20);
    await page.waitForFunction(() => probe.audio[1].currentTime > 0.25);
    const switched = await read();
    assert.deepEqual(errors, []);
    assert.deepEqual(switched.paused, [true, false]);
    assert.match(switched.text, /660Hz/);
    await context.setOffline(false);

    // 仅允许重新加载程序本身，验证新文档无需再次下载 WAV、封面和歌词。
    let downloads = 0;
    await page.route(/\/rune\/(low|high)\.(wav|png|json)$/, (route) => {
      downloads++;
      return route.abort();
    });
    await page.reload();
    await page.waitForFunction(() => probe.first && probe.audio[0]?.duration === 20);
    assert.equal(downloads, 0);
    assert.deepEqual((await read()).paused, [true]);
    await page.mouse.click(450, 564);
    await page.waitForFunction(() => probe.audio[0].currentTime > 0.25);
    assert.deepEqual(errors, []);
    await clickLabel("返回 Vue 版");
    await page.waitForSelector("#app[data-v-app]");
    assert.equal(new URL(page.url()).pathname, "/");
    await context.close();
  }
  // 固定同一首离线样本以便逐次对照侧栏、顶栏与移动端安全区。
  for (const [width, height, colorScheme] of [
    [1240, 820, "light"],
    [1440, 900, "dark"],
    [840, 900, "dark"],
    [393, 852, "light"],
  ]) {
    const page = await browser.newPage({ viewport: { width, height }, colorScheme });
    await page.goto(base.href);
    await page.waitForFunction(() =>
      document.querySelector("[data-rune-a11y]")?.textContent.includes("440Hz"),
    );
    assert.equal(
      await page.locator('link[rel="manifest"]').getAttribute("href"),
      "./manifest.webmanifest",
    );
    const theme = await page
      .locator('meta[name="theme-color"]')
      .evaluateAll((items) =>
        items.filter((m) => matchMedia(m.media).matches).map((m) => m.content),
      );
    assert.deepEqual(theme, [colorScheme === "dark" ? "#1B1B1A" : "#FAF9F6"]);
    const link = await page.locator("[data-rune-a11y]").getByText("返回 Vue 版").boundingBox();
    assert.ok(link && link.x > 0 && link.x + link.width <= width && link.y < 50);
    await page.screenshot({ path: "target/brand-" + width + ".png" });
    await page.close();
  }
});

// 先在桌面设置外观，再调整窗口，保证同一组截图始终使用相同曲目和选项。
test("B09 / 首页和播放器在四种尺寸下开合", { timeout: 90000 }, async (t) => {
  const server = await preview({
    configFile: false,
    build: { outDir: "target/p2-web" },
    preview: { host: "127.0.0.1", port: 0, cors: false },
    appType: "mpa",
  });
  t.after(() => server.close());
  const browser = await chromium.launch({ executablePath });
  t.after(() => browser.close());
  for (const [mode, accent, en] of [
    ["系统", "霁蓝", false],
    ["浅色", "绯红", true],
    ["深色", "跟随封面", false],
  ]) {
    const page = await browser.newPage({
      viewport: { width: 1240, height: 820 },
      colorScheme: mode === "浅色" ? "dark" : "light",
      hasTouch: true,
    });
    const errors = [];
    page.on("pageerror", (error) => errors.push(error.message));
    page.setDefaultTimeout(6000);
    await page.goto("http://127.0.0.1:" + server.httpServer.address().port + "/rune/");
    const ui = page.locator("[data-rune-a11y]");
    const click = async (title) => {
      const box = await ui.getByText(title, { exact: true }).first().boundingBox();
      assert.ok(box, title);
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
      await page.waitForTimeout(450);
    };
    await page.waitForFunction(() =>
      document.querySelector("[data-rune-a11y]")?.textContent.includes("440Hz"),
    );
    if (mode !== "系统") {
      await click("设置");
      await click(mode);
      // 色点没有文本节点。1240px 视口下第三、第六个色点分别为绯红和跟随封面。
      await page.mouse.click(accent === "绯红" ? 1081 : 1183, 373);
      if (en) await click("EN");
      await click(en ? "Home" : "首页");
    }
    const home = ui.getByText(en ? "Listen Now" : "现在就听", { exact: true });
    for (const [width, height] of [
      [1240, 820],
      [1440, 900],
      [840, 900],
      [393, 852],
    ]) {
      await page.setViewportSize({ width, height });
      await home.waitFor({ state: "attached" });
      const capture = async (view) => {
        // 等待布局与开合动效结束再保存画面。
        await page.waitForTimeout(550);
        assert.match(await ui.textContent(), /440Hz/);
        await page.screenshot({ path: `target/b09/${mode}-${accent}-${width}-${view}.png` });
      };
      await capture("home");
      if (width === 393) await page.touchscreen.tap(48, height - 101);
      else await page.keyboard.press("f");
      await home.waitFor({ state: "detached" });
      await capture("player");
      assert.match(await ui.textContent(), /00:20/);
      await page.keyboard.press("Escape");
      await home.waitFor({ state: "attached" });
      assert.deepEqual(errors, []);
    }
    await page.close();
  }
});
