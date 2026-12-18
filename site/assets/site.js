import { desktopPackage } from "./platform.js";

function preferredLanguage() {
  const lang = new URL(location.href).searchParams.get("lang");
  const explicit = lang === "zh" || lang === "en";
  try {
    if (explicit) localStorage.setItem("language", lang);
    const saved = localStorage.getItem("language");
    if (saved === "zh" || saved === "en") return saved;
  } catch {
    // An explicit link still works when browser storage is disabled.
    if (explicit) return lang;
  }
  return navigator.language.startsWith("zh") ? "zh" : "en";
}

function translate() {
  const language = document.querySelector("#language");
  if (preferredLanguage() === "en") {
    document.documentElement.lang = "en";
    document.title = document.querySelector('meta[property="og:title"]').content;
    document.querySelector('meta[name="description"]').content = document.querySelector('meta[property="og:description"]').content;
    for (const el of document.querySelectorAll("[data-en]")) el.textContent = el.dataset.en;
    for (const el of document.querySelectorAll("[data-en-label]")) el.setAttribute("aria-label", el.dataset.enLabel);
    for (const link of document.querySelectorAll("[data-guide]")) {
      link.href = link.href.replace("/personal/zh/", "/personal/");
    }
    language.href = "?lang=zh";
    language.lang = "zh-CN";
    language.setAttribute("aria-label", "切换到中文");
    language.textContent = "中文";
  }
  const keepSection = () => {
    language.hash = location.hash;
  };
  keepSection();
  window.addEventListener("hashchange", keepSection);
  language.hidden = false;
}

function setupDownloads() {
  const trigger = document.querySelector("#primary");
  const dialog = document.querySelector("#downloads");
  const platform = desktopPackage(navigator);
  if (platform) dialog.querySelector(`[data-os="${platform}"]`)?.classList.add("preferred");
  if (typeof dialog.showModal !== "function") return;

  dialog.classList.add("modal");
  trigger.setAttribute("aria-haspopup", "dialog");
  trigger.addEventListener("click", (event) => {
    if (event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
    event.preventDefault();
    dialog.showModal();
  });
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener("close", () => {
    if (location.hash === "#downloads") {
      history.replaceState(history.state, "", location.pathname + location.search);
      trigger.focus();
    }
  });

  // The installation guides link directly to the platform chooser.
  function syncWithLink() {
    if (location.hash === "#downloads") dialog.showModal();
    else dialog.close();
  }
  window.addEventListener("hashchange", syncWithLink);
  syncWithLink();
}

translate();
setupDownloads();
