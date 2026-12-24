import assert from "node:assert/strict";
import { readdirSync } from "node:fs";
import MiniSearch from "minisearch";
import config from "../docs/.vitepress/config.mts";

// Exercise VitePress's generated locale indexes, including route anchors.
// Run after bun run build:docs. Source text alone cannot test locale routing.
const assets = new URL("../docs/.vitepress/dist/assets/chunks/", import.meta.url);
const files = readdirSync(assets);
const checks = {
  root: [["recall", "/architecture"], ["projects", "/guides/projects"], ["retention", "/guides/memory"], ["sync", "/server"]],
  zh: [["检索", "/zh/architecture"], ["项目", "/zh/guides/projects"], ["原件", "/zh/architecture"], ["原文", "/zh/guides/memory"], ["检索记录", "/zh/guides/memory"], ["同步", "/zh/server"]],
};
for (const [locale, lookups] of Object.entries(checks)) {
  const chunk = files.find((path) => path.startsWith("@localSearchIndex" + locale + "."));
  assert(chunk, "Missing built search index for " + locale);
  const { default: serialized } = await import(new URL(chunk, assets).href);
  const search = MiniSearch.loadJSON(serialized, {
    fields: ["title", "titles", "text"],
    ...config.themeConfig.search.options.miniSearch.options,
  });
  for (const [query, expected] of lookups) {
    const results = search.search(query).map((match) => match.id.split("#")[0]);
    const route = config.base + expected.slice(1);
    assert(results.includes(route), query + " must find " + route + " in " + results);
  }
}
console.log("Published Chinese and English search indexes resolve all requested routes.");
