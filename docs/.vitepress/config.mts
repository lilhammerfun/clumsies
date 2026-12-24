import { defineConfig, type DefaultTheme } from "vitepress";
import { katex } from "@mdit/plugin-katex";

const base = process.env.CLUMSIES_DOCS_BASE || "/";

function navigation(zh: boolean): DefaultTheme.Config {
  const link = (path: string, en: string, cn: string) => ({
    link: (zh ? "/zh/" : "/") + path,
    text: zh ? cn : en,
  });
  const start = link("quickstart/", "Installation", "安装与登录");
  const agents = link("guides/agent-runtime", "Connect an agent", "接入智能体");
  const service = link("server", "Account and sync", "账号与同步");
  return {
    nav: [{ text: zh ? "官网" : "Home", link: "https://clumsies.ai/?lang=" + (zh ? "zh" : "en") }, { text: zh ? "下载桌面端" : "Download", link: "https://clumsies.ai/?lang=" + (zh ? "zh" : "en") + "#downloads" }],
    outline: { level: [2, 3], label: zh ? "本页目录" : "On this page" },
    sidebar: [
      { text: zh ? "开始使用" : "Get started", items: [
        link("", "Introduction", "简介"), start, agents, service,
      ] },
      { text: zh ? "个人记忆" : "Personal memory", items: [
        link("architecture", "How memory works", "记忆如何工作"),
        link("guides/projects", "Scope and relationships", "适用范围与关系"),
        link("guides/memory", "Correct and forget", "更正与遗忘"),
      ] },
      { text: zh ? "技术原理" : "Engineering", collapsed: false, items: [
        link("technical/", "System architecture", "系统架构"),
        link("technical/ingestion", "Events and feedback", "会话接入与反馈"),
        link("technical/graph", "Facts, evidence and time", "图谱、证据与时间"),
        link("technical/identity", "Entity resolution", "实体识别与消歧"),
        link("technical/retrieval", "Retrieval and ranking", "召回与排序"),
        link("technical/retention", "Strength and forgetting", "记忆强度与遗忘"),
        link("technical/storage", "Storage and sync", "存储与同步"),
        link("technical/evaluation", "Evaluating memory", "记忆质量评估"),
      ] },
      { text: zh ? "参考与排查" : "Reference", items: [
        link("reference/cli", "Command line", "命令行"),
        link("performance/observability-runbook", "Troubleshooting", "故障排查"),
      ] },
    ],
  };
}

export default defineConfig({
  base,
  title: "Clumsies",
  description: "Explore your memory graph, check sources and manage what your agent can recall.",
  cleanUrls: true,
  // The static search button can be clicked before VitePress attaches its listeners.
  transformHead() {
    return [["script", {}, `(() => {
      const controller = new AbortController()
      const options = { signal: controller.signal }
      const selector = '#local-search button'
      const root = document.documentElement
      const pending = 'data-search-pending'
      document.addEventListener('click', event => {
        root.toggleAttribute(pending, event.target instanceof Element && !!event.target.closest(selector))
      }, options)
      document.addEventListener('keydown', event => {
        if (event.key === 'Escape' || event.key === 'Tab') root.removeAttribute(pending)
      }, options)
      document.addEventListener('clumsies:mounted', () => {
        controller.abort()
        if (!root.hasAttribute(pending)) return
        root.removeAttribute(pending)
        document.querySelector(selector)?.click()
      }, { once: true })
    })()`]];
  },
  markdown: {
    config(md) {
      md.use(katex, {
        output: "htmlAndMathml",
        strict: "error",
        throwOnError: true,
        trust: false,
        transformer(html: string) {
          if (html.includes("katex-error")) throw new Error("Invalid LaTeX in the documentation");
          // Leave TeX braces in the MathML source annotation untouched by Vue.
          return html.replace(/^<(p|span) /, "<$1 v-pre ");
        },
      });
      // Keep column names available when narrow screens stack cells within a row.
      md.renderer.rules.table_open = (tokens, index, options, _env, renderer) =>
        renderer.renderToken(tokens, index, options);
      md.core.ruler.after("inline", "table-column-labels", ({ tokens }) => {
        const columns: string[] = [];
        let column = 0;
        tokens.forEach((token, index) => {
          switch (token.type) {
            case "table_open":
              columns.length = 0;
              token.attrSet("role", "table");
              token.attrSet("tabindex", "0");
              break;
            case "thead_open":
            case "tbody_open":
              token.attrSet("role", "rowgroup");
              break;
            case "tr_open":
              column = 0;
              token.attrSet("role", "row");
              break;
            case "th_open":
              columns.push(tokens[index + 1]?.content ?? "");
              token.attrSet("role", "columnheader");
              token.attrSet("scope", "col");
              break;
            case "td_open":
              token.attrSet("role", "cell");
              token.attrSet("data-column", columns[column++] ?? "");
              break;
          }
        });
      });
    },
  },
  // Keep the previous team edition out of personal-library navigation and search.
  srcExclude: ["releases/**"],
  head: [["link", { rel: "icon", type: "image/svg+xml", href: base + "logo.svg" }]],
  locales: {
    root: { label: "English", lang: "en-US" },
    zh: {
      label: "简体中文", lang: "zh-CN", link: "/zh/",
      description: "搜索个人记忆图谱，核对原话，管理智能体可以使用的记忆。",
      themeConfig: {
        ...navigation(true),
        docFooter: { prev: "上一篇", next: "下一篇" },
        sidebarMenuLabel: "目录", returnToTopLabel: "回到顶部",
      },
    },
  },
  themeConfig: {
    ...navigation(false),
    logo: "/logo.svg",
    socialLinks: [{ icon: "github", link: "https://github.com/lilhammerfun/clumsies" }],
    search: {
      provider: "local",
      options: {
        miniSearch: {
          options: {
            tokenize(text) {
              return Array.from(new Intl.Segmenter("zh-CN", { granularity: "word" }).segment(text))
                .filter(({ isWordLike }) => isWordLike).map(({ segment }) => segment);
            },
          },
        },
        locales: {
          zh: {
            translations: {
              button: { buttonText: "搜索", buttonAriaLabel: "搜索文档" },
              modal: {
                displayDetails: "显示详情", resetButtonTitle: "清空搜索", backButtonTitle: "关闭搜索",
                noResultsText: "没有找到相关结果",
                footer: {
                  selectText: "选择", selectKeyAriaLabel: "回车键", navigateText: "切换",
                  navigateUpKeyAriaLabel: "向上箭头", navigateDownKeyAriaLabel: "向下箭头",
                  closeText: "关闭", closeKeyAriaLabel: "退出键",
                },
              },
            },
          },
        },
      },
    },
  },
});
