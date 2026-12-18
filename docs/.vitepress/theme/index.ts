import type { Theme } from "vitepress";
import DefaultTheme from "vitepress/theme";
import { onMounted } from "vue";
import "katex/dist/katex.min.css";
import "./custom.css";

export default {
  extends: DefaultTheme,
  setup() {
    onMounted(() => document.dispatchEvent(new Event("clumsies:mounted")));
  },
} satisfies Theme;
