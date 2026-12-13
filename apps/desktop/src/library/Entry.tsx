import { ArrowRight, ChevronRight, ShieldCheck } from 'lucide-react'
import type { Item } from '../data/contracts'
import { byTime, hostName, time, validity } from '../shared/format'
import { topicStyle } from './theme'

export function Entry({
  item,
  open,
  grouped = false,
  activity = false,
}: {
  item: Item
  open: (id: string) => void
  grouped?: boolean
  activity?: boolean
}) {
  const experience = item.kind === 'experience'
  const { Icon, style } = topicStyle(item.topic)
  const title = experience ? item.title : item.topic
  const state = item.validity && item.validity !== 'active' ? validity[item.validity] : null
  const summary = experience ? item.description || hostName(item.topic) : item.description
  return (
    <button
      className={'entry ' + (experience ? 'experience' : '')}
      onClick={() => open(item.id)}
      style={style}
    >
      <span className="glyph">
        <Icon />
      </span>
      <strong className="ellipsize" title={title}>
        {title}
      </strong>
      <span className="entry-text">
        {activity && item.previous && (
          <>
            <del className="ellipsize">{item.previous}</del>
            <ArrowRight />
          </>
        )}
        <span className="ellipsize">{summary}</span>
      </span>
      {item.protected && <ShieldCheck aria-label="已保护" />}
      {state && <small>{state}</small>}
      <time dateTime={new Date(item.at).toISOString()} title={time(item.at, true)}>
        {grouped ? byTime(item.at) : time(item.at)}
      </time>
      <ChevronRight />
    </button>
  )
}
