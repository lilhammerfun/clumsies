import type { Origin, Validity } from '../data/contracts'

export const origins: Record<Origin, string> = {
  explicit: '你明确说过',
  corrected: '你已更正',
  inferred: '根据对话推断',
  principle: '从多次对话归纳',
}

export const validity: Record<Validity, string> = {
  candidate: '还在确认',
  active: '生效中',
  needs_clarification: '有不同说法',
  revoked: '已撤销',
  superseded: '旧版本',
}

export function hostName(host: string) {
  if (host === 'codex') return 'Codex'
  if (host === 'claude') return 'Claude Code'
  return host
}

export function titleKey(title: string) {
  return title.trim().replace(/[。.!！]$/, '')
}

const clock = new Intl.DateTimeFormat('zh-CN', {
  hour: '2-digit',
  minute: '2-digit',
  hour12: false,
})
const date = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric' })
const past = new Intl.DateTimeFormat('zh-CN', { year: 'numeric', month: 'long', day: 'numeric' })
export function day(at: number, today = new Date()) {
  const value = new Date(at)
  if (value.toDateString() === today.toDateString()) return '今天'
  const yesterday = new Date(today)
  yesterday.setDate(today.getDate() - 1)
  if (value.toDateString() === yesterday.toDateString()) return '昨天'
  return (value.getFullYear() === today.getFullYear() ? date : past).format(value)
}

export function time(at: number, full = false) {
  const label = day(at)
  if (full) return label + ' ' + clock.format(at)
  return label === '今天' ? clock.format(at) : label
}

export function byTime(at: number) {
  return clock.format(at)
}
