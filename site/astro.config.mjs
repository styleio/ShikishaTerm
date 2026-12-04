import { defineConfig } from "astro/config";
import starlight from "@astrojs/starlight";
import { beacon } from "./src/analytics.mjs";

const REPO = "https://github.com/styleio/ShikishaTerm";

export default defineConfig({
  // sitemap と OGP のURLに使われるので、公開しているドメインと一致させる
  site: "https://shikisha-term.com",
  integrations: [
    starlight({
      title: "SHIKISHA-TERM",
      description:
        "Run Claude Code, Codex and Gemini side by side — and let them hand work to each other.",
      // 英語を根っこに置き、日本語を /ja/ に置く。lang/ の構成と同じ考え方
      defaultLocale: "root",
      locales: {
        root: { label: "English", lang: "en" },
        ja: { label: "日本語", lang: "ja" },
      },
      // 見出しに出るのは高さ32px程度なので、文字入りのロゴではなくアプリと同じ
      // アイコン (assets/icon.ico と同じ絵)。題字は replacesTitle: false のまま横に添える。
      //
      // ファイル名が mark.png から変わっているのは、Cloudflare Pages のビルド
      // キャッシュが古い画像を出し続けたため (2026-09-04)。中身を差し替えた
      // コミットで public/ の favicon は新しくなったのに、src/assets を通る
      // これだけが古いハッシュのまま公開された。名前を変えると確実に作り直る
      logo: { src: "./src/assets/app-icon.png", alt: "SHIKISHA-TERM" },
      favicon: "/favicon.ico",
      head: [
        // SNSに貼られたときのカード。og:image は絶対URLでないと拾われない
        { tag: "meta", attrs: { property: "og:image", content: "https://shikisha-term.com/og.png" } },
        { tag: "meta", attrs: { name: "twitter:card", content: "summary_large_image" } },
        { tag: "meta", attrs: { name: "twitter:image", content: "https://shikisha-term.com/og.png" } },
        { tag: "link", attrs: { rel: "apple-touch-icon", href: "/apple-touch-icon.png" } },
        // Store のリンクを押したとき、Store は新しいタブで開き、こちらのタブは
        // /store/ へ移る。MDX の中には書けない (CSS/JS の { が JSX 式として
        // 読まれる) ので、全ページ共通の小さな外部ファイルにしてある
        { tag: "script", attrs: { src: "/store-tab.js", defer: true } },
        // 訪問者数の計測 (Cookie なし)。トークンと選定理由は src/analytics.mjs
        ...(beacon ? [{ tag: "script", attrs: beacon }] : []),
      ],
      social: [
        { icon: "github", label: "GitHub", href: REPO },
        { icon: "x.com", label: "X", href: "https://x.com/SHIKISHATERM" },
      ],
      // 検索は入れない。ページは実質5枚で、索引は4500語ほどしかない。
      // それでいて検索欄はヘッダーの真ん中を丸ごと占め、狭い画面では唯一の
      // ボタンとして残る。その場所は言語の切り替えに使いたい。
      // ドキュメントが増えて Ctrl+F では追えなくなったら true に戻す。
      pagefind: false,
      // ヘッダーは自前。狭い画面でも言語と GitHub を出しておくため
      components: { Header: "./src/components/Header.astro" },
      // 各ページに「編集する」リンクが出る。翻訳PRの入り口になる
      editLink: { baseUrl: `${REPO}/edit/main/site/` },
      lastUpdated: true,
      sidebar: [
        // 入れるところから読む人のために、インストールが先頭。AI を何も
        // 入れていない PC では、SHIKISHA-TERM を開いても使える AI が無い
        { label: "Install", link: "/install/", translations: { ja: "インストール" } },
        // アプリの歯車の隣の ? は、並びに関係なくここへ来る
        { label: "Manual", link: "/manual/", translations: { ja: "手引き" } },
        // スマホの画面は看板の売りのひとつだが、外出先から
        // 使うには他社製品 (Tailscale) の作業が挟まる。それを黙っていると
        // 「で、結局どうやるの」で止まる
        { label: "From your phone", link: "/phone/", translations: { ja: "スマホから使う" } },
        { label: "Security scans", link: "/security-scans/", translations: { ja: "セキュリティ検査" } },
        { label: "Automation", link: "/automation/", translations: { ja: "自動化" } },
        { label: "Translating", link: "/translating/" },
        { label: "Privacy", link: "/privacy/", translations: { ja: "プライバシー" } },
        { label: "Microsoft Store", link: "https://apps.microsoft.com/detail/9PB8XQVM87Z0", attrs: { target: "_blank" } },
        // zip は「押した瞬間に落ちてきて、こちらのページが残る」入口 (/get/) へ。
        // 初回の SmartScreen はそこで先に説明する
        { label: "Portable zip", link: "/get/", translations: { ja: "ポータブル版（zip）" } },
      ],
      customCss: ["./src/styles/custom.css"],
    }),
  ],
});
