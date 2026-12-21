// 输入来自 rplayer.html v1.0 FINAL 的 cerulean + duotone。原稿校验值包含末尾换行。
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";

process.chdir(resolve(import.meta.dirname, ".."));
const {
  theme: t,
  master,
  small,
  wordmark,
} = JSON.parse(readFileSync("assets/brand/cerulean.json"));
const hashes = new Map(
  readFileSync("assets/brand/original.sha256", "utf8")
    .trim()
    .split("\n")
    .map((line) => line.split("  ").reverse()),
);
const reverse = "translate(128, 126) scale(0.965) translate(-128, -126)";
const mask = "translate(128, 128) scale(0.56) translate(-128, -126)";
const light = [t.inkLight, t.accentLight];
const dark = [t.inkDark, t.accentDark];

function save(file, data) {
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, data);
}
function group(paths, [ink, blue = ink], transform = "") {
  const body = paths
    .map(({ d, part, evenOdd }) => {
      const rule = evenOdd ? ' fill-rule="evenodd" clip-rule="evenodd"' : "";
      return `    <path d="${d}" fill="${part === "leaf" ? blue : ink}"${rule} />`;
    })
    .join("\n");
  return `  <g${transform ? ` transform="${transform}"` : ""}>\n${body}\n  </g>`;
}
function svg(title, body, size = "256 256") {
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${size}" fill="none">
  <title>Rplayer ${title}</title>
${body}
</svg>
`;
}
function original(name, data) {
  const file = name + ".svg";
  if (createHash("sha256").update(data).digest("hex") !== hashes.get(file))
    throw new Error("与原稿不一致 " + file);
  hashes.delete(file);
  save("assets/brand/" + file, data);
}
function tile(bg, radius = 58) {
  return `  <rect width="256" height="256" rx="${radius}" fill="${bg}" />\n`;
}
const border = `  <rect x="2" y="2" width="252" height="252" rx="56" fill="none" stroke="${t.paperStroke}" stroke-width="2" />\n`;
original(
  "app-icon-paper",
  svg("App Icon — Warm Paper", tile(t.paperBg) + border + group(master, light)),
);
original(
  "app-icon-dark",
  svg("App Icon — Warm Charcoal", tile(t.darkBg) + group(master, dark, reverse)),
);
original(
  "app-icon-brand",
  svg("App Icon Muted Blue", tile(t.brandTileBg) + group(master, [t.brandTileFg], reverse)),
);
original(
  "app-icon-maskable",
  svg("Maskable Warm Paper", tile(t.paperBg, 0) + group(master, light, mask)),
);
original("symbol-color", svg("Primary Symbol", group(master, light)));
original("symbol-dark-color", svg("Dark Mode Symbol", group(master, dark, reverse)));
original("symbol-black", svg("Symbol Charcoal Monochrome", group(master, [t.inkLight])));
original("symbol-white", svg("Symbol Reversed White", group(master, ["#F5F3EE"], reverse)));
original("favicon-small", svg("Favicon Small Companion", group(small, light)));
original("tray-mono", svg("Menu Bar Tray Template", group(small, ["currentColor"], reverse)));
original(
  "wordmark-dark",
  svg("Pure-Path Wordmark", group(wordmark, light, "translate(17, -54)"), "580 176"),
);

const icon = "packaging/macos/AppIcon.icon";
const groups = [];
// 原稿 Dock 样图 44px 底板两侧各留 4px。系统遮罩不再加 ICNS 外边距。
const inset = `translate(128, 128) scale(${36 / 44}) translate(-128, -128)`;
for (const [mode, colors] of [
  ["light", light],
  ["dark", dark],
]) {
  const night = mode === "dark";
  const thin = night ? " " + reverse : "";
  original(
    "lockup-horizontal-" + (night ? "dark" : "color"),
    svg(
      "Horizontal Lockup " + (night ? "Dark" : "Light"),
      group(master, colors, "translate(10, 4)" + thin) +
        "\n" +
        group(wordmark, colors, "translate(272, 0)"),
      "840 256",
    ),
  );
  const stacked = svg(
    "Stacked Lockup",
    group(
      master,
      colors,
      "translate(42, -4) translate(128, 126) scale(0.86) translate(-128, -126)" + thin,
    ) +
      "\n" +
      group(wordmark, colors, "translate(33.5, 212) scale(0.5)"),
    "340 340",
  );
  if (night) save("assets/brand/derived/lockup-stacked-dark.svg", stacked);
  else original("lockup-stacked-color", stacked);
  save(`assets/brand/derived/tray-${mode}.svg`, svg("Tray", group(small, colors, thin.trim())));
  save(
    `assets/brand/derived/square-${mode}.svg`,
    svg("Square", tile(night ? t.darkBg : t.paperBg, 0) + group(master, colors, inset + thin)),
  );
  if (!night) {
    for (const [name, paths] of [
      ["master", master],
      ["small", small],
    ]) {
      save(
        `assets/brand/derived/dock-${name}.svg`,
        svg("Dock", tile(t.paperBg) + border + group(paths, light, inset)),
      );
      save(
        `assets/brand/derived/windows-${name}.svg`,
        svg(
          "Windows",
          tile(t.paperBg) +
            border +
            group(paths, light, "translate(128, 128) scale(0.78) translate(-128, -128)"),
        ),
      );
    }
    save(
      "assets/brand/derived/app-small.svg",
      svg("Small", tile(t.paperBg) + border + group(small, light)),
    );
  }
  for (const [index, name] of ["primary", "leaf"].entries()) {
    const file = `${name}-${mode}.svg`;
    const paths = master.filter((p) => (p.part === "leaf") === (name === "leaf"));
    save(
      `${icon}/Assets/${file}`,
      svg(name, group(paths, colors, inset + thin)).replace(
        "<svg ",
        '<svg width="1024" height="1024" ',
      ),
    );
    groups[index] ??= { layers: [], specular: false };
    groups[index].layers.push({
      name: name + " " + mode,
      "image-name": file,
      glass: false,
      hidden: night,
      "hidden-specializations": [{ appearance: "dark", value: !night }],
    });
  }
}
if (hashes.size) throw new Error("原稿缺项");
function fill(hex) {
  const rgb = hex
    .slice(1)
    .match(/../g)
    .map((c) => (parseInt(c, 16) / 255).toFixed(5));
  return { solid: `extended-srgb:${rgb.join(",")},1.00000` };
}
save(
  icon + "/icon.json",
  JSON.stringify(
    {
      fill: fill(t.paperBg),
      "fill-specializations": [{ appearance: "dark", value: fill(t.darkBg) }],
      groups,
      "supported-platforms": { squares: ["macOS"] },
    },
    null,
    2,
  ) + "\n",
);
