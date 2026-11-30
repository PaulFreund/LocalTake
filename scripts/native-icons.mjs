// Writes the Lucide icons used by the native Slint UI as standalone SVGs.
// Same icon set as the web client (@lucide/vue, ISC); run after changing NAMES.
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { fileURLToPath, pathToFileURL } from "node:url";

const NAMES = [
  "mic",
  "mic-off",
  "video",
  "video-off",
  "volume-2",
  "volume-x",
  "screen-share",
  "screen-share-off",
  "phone-off",
  "users",
  "message-square",
  "settings",
  "folder-open",
  "ellipsis-vertical",
  "layout-grid",
  "maximize-2",
  "user-round",
  "user-plus",
  "x",
  "arrow-left",
  "chevron-right",
  "chevron-down",
  "info",
  "link",
  "plus",
  "refresh-cw",
  "log-in",
  "hard-drive",
  "camera",
  "triangle-alert",
  "check",
  "radio",
  "send",
  "download",
  "headphones",
  "monitor",
  "circle",
  "square",
  "picture-in-picture-2",
  "sliders-horizontal",
  "log-out",
  "chevron-up",
  "pin",
  "pin-off",
  "loader-circle",
  "ellipsis",
  "copy",
];
const root = new URL("../", import.meta.url);
const icons = new URL("node_modules/@lucide/vue/dist/esm/icons/", root);
const out = new URL("apps/native/ui/icons/", root);
await mkdir(out, { recursive: true });
const attrs = (o) =>
  Object.entries(o)
    .filter(([k]) => k !== "key")
    .map(([k, v]) => `${k}="${v}"`)
    .join(" ");
for (const name of NAMES) {
  const { __iconData } = await import(
    pathToFileURL(fileURLToPath(new URL(`${name}.mjs`, icons))).href
  );
  const body = __iconData.node
    .map(([tag, a]) => `<${tag} ${attrs(a)}/>`)
    .join("");
  await writeFile(
    new URL(`${name}.svg`, out),
    `<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="#ffffff" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">${body}</svg>\n`,
  );
}
const license = await readFile(
  new URL("node_modules/@lucide/vue/LICENSE", root),
  "utf8",
);
await writeFile(new URL("LICENSE-lucide.txt", out), license);
console.log(`${NAMES.length} icons`);
