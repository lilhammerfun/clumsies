import { IconTimeline } from '@tabler/icons-react'
import { Disclosure } from '@/components/ui/disclosure'
import { Button } from '@/components/ui/button'
import type { Id, MemoryState, NodeField } from '../data/contracts'
import { time } from '../shared/format'
import { Attributes } from './NodePanel'
import type { Attribute } from './presentation'

export function NodeFields({ fields, open }: { fields: NodeField[]; open: (memory: Id) => void }) {
  return fields.map((field) => {
    const name = field.kind === 'property' ? field.name : field.kind === 'alias' ? '别名' : '标签'
    return (
      <Button
        key={field.memory}
        variant="item"
        className="node-field"
        title={`查看${name}的来源`}
        onClick={() => open(field.memory)}
      >
        <span>{name}</span>
        <strong dir="auto">{field.value}</strong>
      </Button>
    )
  })
}

const metric = new Intl.NumberFormat('zh-CN', { maximumFractionDigits: 1 })

export function MemoryHistory({ state }: { state?: MemoryState | null }) {
  if (!state) return null
  const { first_observed_at: first, last_observed_at: last, last_recalled_at: recalled } = state
  const rows: Attribute[] = []
  if (first != null && last != null && time(first, true) !== time(last, true))
    rows.push({ label: '首次提及', text: time(first, true) })
  if (last != null) rows.push({ label: '最近提及', text: time(last, true) })
  if (recalled != null) rows.push({ label: '本机召回', text: time(recalled, true) })
  rows.push(
    { label: '记忆强度', text: Math.round(state.strength * 100) + '%' },
    { label: '半衰期', text: metric.format(state.half_life_days) + ' 天' },
  )
  if (state.salience != null)
    rows.push({ label: '显著性', text: Math.round(state.salience * 100) + '%' })
  return (
    <Disclosure
      icon={IconTimeline}
      label="记忆历程"
      hint={state.observations > 0 ? state.observations + ' 次经历' : undefined}
    >
      <Attributes rows={rows} />
    </Disclosure>
  )
}
