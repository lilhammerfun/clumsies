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
    nav: [{ text: zh ? "官网" : "Home", link: "https://clumsies.ai/?lang=" + (zh ? "zh" : "en") }, { text: zh ? "下载桌面端" : "Download", link: "https://clumsies.ai/?lang=" + (zh ? "zh" : "en") + "#downloads" }],
    outline: { level: [2, 3], label: zh ? "本页目录" : "On this page" },
    sidebar: [
      { text: zh ? "个人使用" : "Your library", items: [
        link("", "Clumsies", "认识 Clumsies"), start, service, agents,
        link("guides/projects", "Scope and relationships", "适用范围与关系"),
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
  description: "Explore your memory graph, check sources and manage what your agent can recall.",
  cleanUrls: true,
  // Keep the previous team edition out of personal-library navigation and search.
  srcExclude: [
    "releases/**", "zh/archive/**",
    "**/{adapter,artifact,attestation,data-model,engineering-documents,flows,glossary,inbox,macos-memory-ui,mcp,meta-prompt,overview,project-authority-migration,project-org-memory-ownership,recall,repos,retrieval-evaluation,reviews-ui-design,runtime,tui,unified-memory-model,workspace}.md",
    "**/guides/{cli-commands,create-memory,deploy-for-an-org,development-workflow,dsh-integration,how-to-use-clumsies,index,memory-guidelines,rule-store-unification,troubleshooting,workspace-binding}.md",
    "**/performance/{client-error-feedback-audit,client-loading-audit,evidence-ledger,gzip-experiment,index,latency-model,macos-first-ready,observability-load-report,observability-plan,server-hot-path,signing-boundary}.md",
    "**/quickstart/{connect,create-project,install,review-and-publish,select-memory,update-memory,use-with-agent}.md",
    "**/reference/{auth,domain-api,http-api,index}.md",
  ],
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
