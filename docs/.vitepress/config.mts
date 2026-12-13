import { defineConfig, type DefaultTheme } from "vitepress";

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
    nav: [start, agents, { text: zh ? "下载桌面端" : "Download", link: "https://clumsies.ai/?lang=" + (zh ? "zh" : "en") + "#downloads" }],
    outline: { level: [2, 3], label: zh ? "本页目录" : "On this page" },
    sidebar: [
      { text: zh ? "个人使用" : "Your library", items: [
        link("", "Clumsies", "认识 Clumsies"), start, service, agents,
        link("guides/memory", "Correct and forget", "更正与遗忘"),
      ] },
      { text: zh ? "开发与运维" : "Develop and operate", items: [
        link("architecture", "How memory works", "记忆如何工作"),
        link("reference/cli", "Command line", "命令行"),
        link("performance/observability-runbook", "Troubleshooting", "故障排查"),
      ] },
    ],
  };
}

export default defineConfig({
  base,
  title: "Clumsies",
  description: "Personal memory for your agents on macOS, Windows and Linux.",
  cleanUrls: true,
  // Published 0.20.x release notes describe a retired client.
  srcExclude: ["releases/**", "zh/archive/**"],
  head: [["link", { rel: "icon", type: "image/svg+xml", href: base + "logo.svg" }]],
  locales: {
    root: { label: "English", lang: "en-US" },
    zh: {
      label: "简体中文", lang: "zh-CN", link: "/zh/",
      description: "让智能体记住你的偏好，核对来源并随时更正。",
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
