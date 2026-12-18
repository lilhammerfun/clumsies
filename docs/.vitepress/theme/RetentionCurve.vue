<script setup lang="ts">
import { computed, onMounted, ref } from "vue";

const props = defineProps<{ zh?: boolean }>();
const ready = ref(false);
onMounted(() => { ready.value = true; });

const day = ref(8);
const duration = 36;
const initial = 0.675;
const decay = (d: number) => initial * 2 ** (-d / 8);
const remaining = computed(() => decay(day.value));
// The worked example observes only independent repetition on the second visit.
const reinforced = computed(() => Math.min(1, remaining.value + 0.25 + 0.4));
const halfLife = computed(() => 8 * (1 + (day.value <= 7 ? 1 : 0.5) * 1.5));
const x = (d: number) => 600 * d / duration;
const y = (strength: number) => 176 * (1 - strength) + 4;
function curve(from: number, to: number, strength: (d: number) => number) {
  return Array.from({ length: (to - from) * 2 + 1 }, (_, i) => {
    const d = from + i / 2;
    return [x(d).toFixed(2), y(strength(d)).toFixed(2)].join(",");
  }).join(" ");
}

const baseline = curve(0, duration, decay);
const strengthened = computed(() => [
  curve(0, day.value, decay),
  curve(day.value, duration, d => reinforced.value * 2 ** (-(d - day.value) / halfLife.value)),
].join(" "));
const dayLabel = computed(() => props.zh ? `第 ${day.value} 天` : `Day ${day.value}`);
</script>

<template>
  <figure class="retention-curve">
    <label for="support-day">
      {{ zh ? "再次获得独立支持的时间" : "When new evidence arrives" }}
      <strong>{{ dayLabel }}</strong>
    </label>
    <input id="support-day" v-model.number="day" type="range" min="1" max="30"
      :aria-valuetext="dayLabel" :disabled="!ready">
    <div class="plot" aria-hidden="true">
      <div class="values"><span>1</span><span>0.5</span><span>0</span></div>
      <svg viewBox="0 0 600 184" preserveAspectRatio="none">
        <path class="guides" d="M0 4H600 M0 92H600 M0 180H600" />
        <polyline class="baseline" :points="baseline" />
        <polyline class="reinforced" :points="strengthened" />
      </svg>
      <div class="days">
        <span>0</span><span>12</span><span>24</span>
        <span>{{ zh ? "36 天" : "36 days" }}</span>
      </div>
    </div>
    <div class="legend" aria-hidden="true">
      <span>{{ zh ? "有新证据" : "With new evidence" }}</span>
      <span>{{ zh ? "无新证据" : "Without new evidence" }}</span>
    </div>
    <figcaption aria-live="polite">
      <template v-if="zh">
        {{ dayLabel }}，强度从 {{ remaining.toFixed(4) }} 升至 {{ reinforced.toFixed(4) }}，半衰期从 8 天延长至 {{ halfLife }} 天。
      </template>
      <template v-else>
        On day {{ day }}, strength rises from {{ remaining.toFixed(4) }} to {{ reinforced.toFixed(4) }}.
        The half-life increases from 8 to {{ halfLife }} days.
      </template>
    </figcaption>
  </figure>
</template>

<style scoped>
.retention-curve {
  margin: 28px 0;
  border-block: 1px solid var(--line);
  padding: 20px 0;
  font-size: 14px;
  font-variant-numeric: tabular-nums;
  line-height: 1.6;
}
label, .days, .values, .legend { display: flex; justify-content: space-between; gap: 8px; }
strong { white-space: nowrap; }
input { width: 100%; margin: 8px 0 20px; accent-color: var(--accent); cursor: pointer; min-height: 24px; }
input:focus-visible { outline: 2px solid var(--accent); outline-offset: 3px; }
.plot { display: grid; grid-template-columns: 26px 1fr; gap: 4px 10px; }
svg { display: block; width: 100%; height: clamp(144px, 24vw, 204px); fill: none; }
svg * { vector-effect: non-scaling-stroke; }
.guides { stroke: var(--line); }
.baseline { stroke: var(--soft); stroke-width: 1.5; stroke-dasharray: 4 4; }
.reinforced { stroke: var(--accent); stroke-width: 2.5; }
.days, .values { color: var(--soft); font-size: 12px; }
.days { grid-column: 2; position: relative; }
.days span:nth-child(2), .days span:nth-child(3) { position: absolute; transform: translateX(-50%); }
.days span:nth-child(2) { left: calc(100% / 3); }
.days span:nth-child(3) { left: calc(200% / 3); }
.values { flex-direction: column; text-align: right; }
.legend { justify-content: center; gap: 6px 18px; flex-wrap: wrap; margin-block: 12px; font-size: 13px; }
.legend span::before { content: ""; display: inline-block; border-top: 2px solid var(--accent); width: 20px; margin-right: 7px; vertical-align: middle; }
.legend span + span::before { border-top: 2px dashed var(--soft); }
figcaption { color: var(--soft); }
</style>
