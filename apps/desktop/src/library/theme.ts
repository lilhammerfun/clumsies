import {
  Clock,
  Compass,
  Fingerprint,
  Layers3,
  MessageCircle,
  Workflow,
  type LucideIcon,
} from 'lucide-react'
import type { CSSProperties } from 'react'

// Use the same visual cue everywhere a topic reappears.
const colors: [LucideIcon, string, string][] = [
  [Compass, '#5e49c8', '#f0edff'],
  [Layers3, '#c82768', '#fcebf1'],
  [MessageCircle, '#aa319d', '#f9eafa'],
  [Workflow, '#b75820', '#fff0e3'],
  [Clock, '#14776b', '#e4f5ef'],
  [Fingerprint, '#306daa', '#e7f2fc'],
]

export function topicStyle(topic: string) {
  const known = [
    /产品|需求|目标|决策/,
    /技术|工具|开发|框架/,
    /沟通|互动|反馈|工作/,
    /表达|展示|格式/,
    /时间|预算|节奏/,
    /身份|个人|账号/,
  ]
  let index = known.findIndex((re) => re.test(topic))
  if (index === -1) {
    index = Array.from(topic).reduce(
      (value, ch) => (value * 31 + ch.charCodeAt(0)) % colors.length,
      0,
    )
  }
  const [Icon, tone, light] = colors[index]
  return { Icon, tone, style: { '--tone': tone, '--light': light } as CSSProperties }
}
