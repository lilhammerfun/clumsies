import { useId } from 'react'
import { IconHourglass, IconTimeline } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import type { Id, MemoryState, NodeField } from '../data/contracts'
import { byTime, day, time } from '../shared/format'

export function NodeFields({
  fields,
  open,
  selected,
}: {
  fields: NodeField[]
  open: (memory: Id) => void
  selected?: Id
}) {
  return fields.map((field) => {
    const name = field.kind === 'property' ? field.name : field.kind === 'alias' ? '别名' : '标签'
    return (
      <Button
        key={field.memory}
        variant="item"
        className="node-field"
        aria-pressed={field.memory === selected}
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

function halfLife(days: number) {
  if (days >= 1) return metric.format(days) + ' 天'
  if (days >= 1 / 24) return metric.format(days * 24) + ' 小时'
  return metric.format(days * 1440) + ' 分钟'
}

function MemoryEvents({ state, shownRecall }: { state: MemoryState; shownRecall?: number }) {
  const { first_observed_at: first, last_observed_at: last, last_recalled_at: recalled } = state
  const events: { label: string; at: number }[] = []
  if (first != null && (last == null || time(first, true) !== time(last, true)))
    events.push({ label: '首次提及', at: first })
  if (last != null) events.push({ label: '最近提及', at: last })
  if (recalled != null && recalled !== shownRecall) events.push({ label: '本机召回', at: recalled })
  if (!events.length) return null
  events.sort((a, b) => b.at - a.at)
  return (
    <ol className="memory-events" aria-label="提及与召回">
      {events.map(({ label, at }) => {
        const date = new Date(at)
        return (
          <li key={label}>
            {label}
            <time dateTime={date.toISOString()} title={date.toLocaleString('zh-CN')}>
              <span>{day(at)}</span> {byTime(at)}
            </time>
          </li>
        )
      })}
    </ol>
  )
}

function Percentage({ value, kind }: { value: number; kind: 'strength' | 'salience' }) {
  const gradient = useId()
  const strength = kind === 'strength'
  const percent = Math.round(value * 100)
  return (
    <dd>
      <svg viewBox="0 0 32 32" aria-hidden="true" fill="none" strokeWidth="3.5">
        <defs>
          <linearGradient id={gradient} x1="95%" y1="25%" x2="5%" y2="75%">
            <stop offset="0%" stopColor={strength ? 'var(--flow-cyan)' : 'var(--flow-violet)'} />
            <stop offset="100%" stopColor={strength ? 'var(--flow-blue)' : 'var(--flow-pink)'} />
          </linearGradient>
        </defs>
        <circle cx="16" cy="16" r="13" stroke="var(--border)" />
        {percent > 0 && (
          <circle
            cx="16"
            cy="16"
            r="13"
            stroke={`url(#${gradient})`}
            transform="rotate(-90 16 16)"
            pathLength="100"
            strokeDasharray={percent + ' 100'}
            strokeLinecap="round"
          />
        )}
      </svg>
      {percent}%
    </dd>
  )
}

export function MemoryHistory({
  state,
  entityName,
  shownRecall,
}: {
  state?: MemoryState | null
  entityName?: string
  shownRecall?: number
}) {
  const heading = useId()
  if (!state) return null
  return (
    <section className="memory-history" aria-labelledby={heading}>
      <div className="flex min-h-8 items-center justify-between gap-2">
        <h3 id={heading} className="flex min-w-0 items-center text-sm font-medium">
          <IconTimeline aria-hidden className="mr-2 size-4 text-muted-foreground" />
          {entityName && (
            <bdi className="mr-1 truncate" title={entityName}>
              {entityName}
            </bdi>
          )}{' '}
          <span className="shrink-0">{entityName ? '的记忆历程' : '记忆历程'}</span>
        </h3>
        {state.observations > 0 && <small className="shrink-0">{state.observations} 次经历</small>}
      </div>
      <MemoryEvents state={state} shownRecall={shownRecall} />
      <dl className="memory-metrics">
        <div title="记忆随时间衰减后，当前剩余的强度">
          <dt>记忆强度</dt>
          <Percentage value={state.strength} kind="strength" />
        </div>
        {state.salience != null && (
          <div className="salience" title="相关经历中记录到的最高显著性">
            <dt>显著性</dt>
            <Percentage value={state.salience} kind="salience" />
          </div>
        )}
        <div title="如果没有新的强化，记忆强度降至当前一半所需的时间">
          <dt>半衰期</dt>
          <dd>
            <IconHourglass aria-hidden />
            {halfLife(state.half_life_days)}
          </dd>
        </div>
      </dl>
    </section>
  )
}
