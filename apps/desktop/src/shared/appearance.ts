import { useSyncExternalStore } from 'react'

const storageKey = 'clumsies.appearance'
const system =
  typeof window.matchMedia === 'function'
    ? window.matchMedia('(prefers-color-scheme: dark)')
    : undefined
const choices = ['dark', 'light', 'system'] as const
export type Appearance = (typeof choices)[number]
const listeners = new Set<() => void>()

function initial(): Appearance {
  try {
    const saved = localStorage.getItem(storageKey)
    return choices.find((value) => value === saved) ?? 'system'
  } catch {
    return 'system'
  }
}

let choice = initial()
function apply() {
  document.documentElement.dataset.theme =
    choice === 'system' ? (system?.matches ? 'dark' : 'light') : choice
  listeners.forEach((fn) => fn())
}
apply()
system?.addEventListener('change', apply)
function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}
export function useAppearance() {
  return useSyncExternalStore(subscribe, () => choice)
}
export function useTheme() {
  return useSyncExternalStore(subscribe, () => document.documentElement.dataset.theme ?? 'dark')
}
export function setAppearance(value: Appearance) {
  choice = value
  try {
    localStorage.setItem(storageKey, value)
  } catch {
    /* Session only. */
  }
  apply()
}
