import { resolve } from "path";
import { defineConfig } from "vite";
import UnoCSS from "unocss/vite";
import vue from "@vitejs/plugin-vue";
import AutoImport from "unplugin-auto-import/vite";
import Icons from "unplugin-icons/vite";
import IconsResolver from "unplugin-icons/resolver";
import { FileSystemIconLoader } from "unplugin-icons/loaders";
import RekaResolver from "reka-ui/resolver";
import Components from "unplugin-vue-components/vite";
import pkg from "./package.json" with { type: "json" };

export default defineConfig({
  root: ".",
  base: "./",
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
    __APP_REPO_URL__: JSON.stringify("https://github.com/SPlayer-Dev/SPlayer-Next"),
    __APP_REPO_NAME__: JSON.stringify(pkg.productName),
    __APP_AUTHOR__: JSON.stringify("imsyy"),
    __APP_HOMEPAGE__: JSON.stringify("https://splayer.imsyy.top"),
    __APP_AUTHOR_URL__: JSON.stringify("https://imsyy.top"),
    __COMMIT_HASH__: JSON.stringify("tauri-dev"),
    __COMMIT_DATE__: JSON.stringify(new Date().toISOString()),
  },
  server: {
    port: 14558,
    strictPort: true,
    proxy: {
      "/netease-interface": {
        target: "https://interface.music.163.com",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/netease-interface/, ""),
        configure: (proxy) => {
          proxy.on("proxyReq", (proxyReq, req) => {
            proxyReq.setHeader("Referer", "https://music.163.com");
            proxyReq.setHeader(
              "User-Agent",
              "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            );
            const xCookie = req.headers["x-cookie"];
            if (xCookie) {
              proxyReq.setHeader("Cookie", xCookie as string);
            }
          });
          proxy.on("proxyRes", (proxyRes, req, res) => {
            const setCookie = proxyRes.headers["set-cookie"];
            if (setCookie) {
              const joined = Array.isArray(setCookie) ? setCookie.join("; ") : setCookie;
              res.setHeader("x-set-cookie", joined);
              res.setHeader("Access-Control-Expose-Headers", "x-set-cookie");
            }
          });
        },
      },
      "/netease-web": {
        target: "https://music.163.com",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/netease-web/, ""),
        configure: (proxy) => {
          proxy.on("proxyReq", (proxyReq, req) => {
            proxyReq.setHeader("Referer", "https://music.163.com");
            proxyReq.setHeader(
              "User-Agent",
              "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
            );
            const xCookie = req.headers["x-cookie"];
            if (xCookie) {
              proxyReq.setHeader("Cookie", xCookie as string);
            }
          });
          proxy.on("proxyRes", (proxyRes, req, res) => {
            const setCookie = proxyRes.headers["set-cookie"];
            if (setCookie) {
              const joined = Array.isArray(setCookie) ? setCookie.join("; ") : setCookie;
              res.setHeader("x-set-cookie", joined);
              res.setHeader("Access-Control-Expose-Headers", "x-set-cookie");
            }
          });
        },
      },
      "/kuwo-search": {
        target: "https://search.kuwo.cn",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/kuwo-search/, ""),
        headers: {
          Referer: "https://kuwo.cn",
          "User-Agent":
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
        },
      },
      "/kuwo-api": {
        target: "https://antiserver.kuwo.cn",
        changeOrigin: true,
        rewrite: (path) => path.replace(/^\/kuwo-api/, ""),
        headers: {
          Referer: "https://kuwo.cn",
          "User-Agent":
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36",
        },
      },
    },
  },
  publicDir: resolve(__dirname, "public"),
  build: {
    target: "esnext",
    rollupOptions: {
      input: {
        index: resolve(__dirname, "index.html"),
        "desktop-lyric": resolve(__dirname, "windows/desktop-lyric/index.html"),
        "dynamic-island": resolve(__dirname, "windows/dynamic-island/index.html"),
        "taskbar-lyric": resolve(__dirname, "windows/taskbar-lyric/index.html"),
      },
      output: {
        manualChunks(id) {
          if (id.includes("node_modules")) {
            if (id.includes("reka-ui")) return "vendor-reka";
            if (id.includes("@applemusic-like-lyrics")) return "vendor-amll";
            if (id.includes("marked") || id.includes("fast-xml-parser") || id.includes("crypto-js")) {
              return "vendor-parsers";
            }
          }
        },
      },
    },
  },
  resolve: {
    alias: {
      "@": resolve(__dirname, "src"),
      "@shared": resolve(__dirname, "shared"),
      "@windows": resolve(__dirname, "windows"),
      "@root": resolve(__dirname),
    },
  },
  plugins: [
    vue(),
    UnoCSS(),
    AutoImport({
      imports: ["vue", "pinia", "vue-router", "@vueuse/core", "vue-i18n"],
      eslintrc: {
        enabled: true,
        filepath: "./auto-eslint.mjs",
      },
    }),
    Icons({
      compiler: "vue3",
      scale: 1,
      customCollections: {
        sp: FileSystemIconLoader("./src/assets/icons"),
      },
    }),
    Components({
      dirs: ["src/components"],
      resolvers: [RekaResolver(), IconsResolver({ prefix: "icon", customCollections: ["sp"] })],
    }),
    {
      name: "mock-netease-auth",
      configureServer(server) {
        server.middlewares.use("/netease-auth", (req, res) => {
          res.setHeader("Content-Type", "application/json");
          res.setHeader("Cache-Control", "no-store");
          const fail = (status: number, error: string) => {
            res.statusCode = status;
            res.end(JSON.stringify({ ok: false, error }));
          };
          if (req.method !== "POST") return fail(405, "Method Not Allowed");

          const pin = process.env.AUTH_PIN;
          const cookie = process.env.NETEASE_COOKIE?.trim();
          if (!pin || !/^\d{6}$/.test(pin) || !cookie) return fail(503, "未配置口令登录");

          let body = "";
          req.setEncoding("utf8");
          req.on("data", (chunk) => {
            body += chunk;
          });
          req.on("end", () => {
            try {
              const data = JSON.parse(body);
              if (typeof data?.pin === "string" && data.pin.trim() === pin) {
                res.end(JSON.stringify({ ok: true, cookie }));
                return;
              }
            } catch {}
            fail(401, "口令错误");
          });
        });
      },
    },
  ],
});
