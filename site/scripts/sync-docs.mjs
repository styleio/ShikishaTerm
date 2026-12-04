// docs/*.md をサイトのページに変換する。
//
// 情報源は必ずリポジトリの docs/ 側ひとつだけにする。
// あれは exe に include_str! で埋め込まれ、AIに渡す仕様書でもあるので、
// サイト用にコピーを持つと必ず食い違う。ここで毎回作り直す。
import { cp, mkdir, readFile, writeFile, rm } from "node:fs/promises";
import { dirname, join, posix } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "..", "..");
const out = join(here, "..", "src", "content", "docs");

const REPO_URL = "https://github.com/styleio/ShikishaTerm";

/** src: リポジトリ上の位置 / dest: サイト上の位置 / order: サイドバーの並び */
const PAGES = [
  // The manual first: it is where the ? beside the app's gear leads
  { src: "docs/MANUAL.md", dest: "manual.md", order: 0 },
  { src: "docs/MANUAL.ja.md", dest: "ja/manual.md", order: 0 },
  // 設定の事典。アプリが自分の設定画面から書き出したもので、手では書かない
  { src: "docs/SETTINGS.md", dest: "settings.md", order: 1 },
  { src: "docs/SETTINGS.ja.md", dest: "ja/settings.md", order: 1 },
  { src: "docs/AUTOMATION.md", dest: "automation.md", order: 2 },
  { src: "docs/TRANSLATING.md", dest: "translating.md", order: 3 },
  // Microsoft Store の掲載情報がこのURLを指す。消すとストアの審査が落ちる
  { src: "docs/PRIVACY.md", dest: "privacy.md", order: 4 },
  { src: "docs/AUTOMATION.ja.md", dest: "ja/automation.md", order: 2 },
  { src: "docs/PRIVACY.ja.md", dest: "ja/privacy.md", order: 4 },
  { src: "docs/SECURITY-SCANS.md", dest: "security-scans.md", order: 5 },
  { src: "docs/SECURITY-SCANS.ja.md", dest: "ja/security-scans.md", order: 5 },
];

/** 1行目の `# 見出し` をページタイトルに使い、本文からは取り除く */
function splitTitle(md) {
  const m = md.match(/^#\s+(.+?)\s*\n+/);
  return m ? { title: m[1], body: md.slice(m[0].length) } : { title: null, body: md };
}

/** 「最初の段落」を description に回す (検索結果とOGPに出る) */
function firstParagraph(body) {
  const p = body.split(/\n\s*\n/).find((s) => s.trim() && !s.startsWith("#") && !s.startsWith("|"));
  return p ? p.replace(/\s+/g, " ").replace(/[*`\[\]]/g, "").trim().slice(0, 160) : "";
}

/**
 * リポジトリ内への相対リンクはサイト上では壊れる。
 * サイトにも存在するページは相対リンクへ、それ以外は GitHub へ向ける。
 */
function fixLinks(body, src) {
  const onSite = new Map([
    ["docs/MANUAL.md", "/manual/"],
    ["docs/MANUAL.ja.md", "/ja/manual/"],
    ["docs/SETTINGS.md", "/settings/"],
    ["docs/SETTINGS.ja.md", "/ja/settings/"],
    ["docs/AUTOMATION.md", "/automation/"],
    ["docs/AUTOMATION.ja.md", "/ja/automation/"],
    ["docs/TRANSLATING.md", "/translating/"],
    ["docs/PRIVACY.md", "/privacy/"],
    ["docs/PRIVACY.ja.md", "/ja/privacy/"],
    ["docs/SECURITY-SCANS.md", "/security-scans/"],
    ["docs/SECURITY-SCANS.ja.md", "/ja/security-scans/"],
  ]);
  return body.replace(/\]\((?!https?:|#|\/)([^)]+)\)/g, (whole, href) => {
    // A link is written from the page's own folder: SETTINGS.ja.md in docs/
    // is docs/SETTINGS.ja.md. What follows a # is kept as it is
    const [file, hash] = href.split("#");
    const clean = posix.normalize(posix.join(posix.dirname(src), file));
    const tail = hash === undefined ? "" : "#" + hash;
    if (onSite.has(clean)) return `](${onSite.get(clean)}${tail})`;
    // A picture of docs/images is served by the site itself (copied below)
    if (clean.startsWith("docs/images/")) return `](/docs-images/${clean.slice("docs/images/".length)})`;
    return `](${REPO_URL}/blob/main/${clean}${tail})`;
  });
}

function frontmatter({ title, description, order }) {
  const esc = (s) => `"${s.replace(/"/g, '\\"')}"`;
  return [
    "---",
    `title: ${esc(title)}`,
    description ? `description: ${esc(description)}` : null,
    "sidebar:",
    `  order: ${order}`,
    "---",
    "",
    "<!-- このファイルは docs/ から生成されています。編集は docs/ 側で行ってください -->",
    "",
  ]
    .filter(Boolean)
    .join("\n");
}

for (const page of PAGES) {
  const raw = await readFile(join(repo, page.src), "utf8");
  const { title, body } = splitTitle(raw);
  const target = join(out, page.dest);
  await mkdir(dirname(target), { recursive: true });
  await rm(target, { force: true });
  await writeFile(
    target,
    frontmatter({
      title: title ?? page.dest,
      description: firstParagraph(body),
      order: page.order,
    }) + fixLinks(body, page.src),
    "utf8"
  );
  console.log(`${page.src} -> src/content/docs/${page.dest}`);
}

// The pictures the pages show, made afresh as the pages are
const images = join(here, "..", "public", "docs-images");
await rm(images, { recursive: true, force: true });
await cp(join(repo, "docs", "images"), images, { recursive: true });
console.log("docs/images -> public/docs-images");
