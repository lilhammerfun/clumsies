import { itemVariants } from '@/components/ui/item'
import { Button } from '@/components/ui/button'
import { useState } from 'react'
import { IconQuote, IconChevronLeft, IconChevronRight, IconArrowUpRight } from '@tabler/icons-react'
import { Disclosure } from '@/components/ui/disclosure'
import type {
  Actor,
  Availability,
  Entity,
  Feedback,
  Observed,
  Id,
  Revision,
} from '../data/contracts'
import { useSource } from '../data/library'
import { Failure, Loading, IconButton } from '../shared/controls'
import { time, hostName } from '../shared/format'

const sourceLabels: Record<Availability, string> = {
  full: '查看原话',
  partial: '查看保留的片段',
  not_collected: '未保存原文',
  discarded: '原文已删除',
  not_on_device: '这台电脑上没有原文',
  damaged: '无法确认原文是否完整',
}
const actors: Record<Actor, string> = {
  user: '你',
  assistant: '智能体',
  tool: '工具调用',
  result: '执行结果',
  expectation: '预期结果',
}

function assessment(feedback: Feedback) {
  const subject = {
    answer: '上次的回答',
    action: '上次的处理',
    approach: '上次的做法',
    result: '上次的结果',
    external: '提到的情况',
    unknown: '之前的内容',
  }[feedback.target]
  const intent = {
    rejected: '不认同' + subject,
    accepted: '认同' + subject,
    clarification: '在追问细节',
    new_goal: '提出了新的要求',
    stop: '想让智能体停下来',
    correction: '在更正' + subject,
    execution_error: '指出了操作错误',
    external: '在评价对话之外的事情',
    unknown: '',
  }[feedback.assessment]
  const tone = {
    angry: '有些生气',
    frustrated: '有些失望',
    surprised: '感到意外',
    pleased: '感到满意',
    unknown: '',
  }[feedback.emotion]
  return [intent, tone].filter(Boolean).join('，')
}

interface SourceProps {
  events: Observed[]
  project?: Entity
  timeShown?: number
}

export function Sources({ events, project, timeShown }: SourceProps) {
  const multiple = events.length > 1
  const rows = events.map((event) => (
    <EventRow
      key={event.id}
      event={event}
      multiple={multiple}
      project={project}
      timeShown={timeShown}
    />
  ))
  if (!multiple) return rows
  return (
    <Disclosure icon={IconQuote} label="对话记录">
      {rows}
    </Disclosure>
  )
}

function EventRow({
  event,
  multiple,
  project,
  timeShown,
}: Pick<SourceProps, 'project' | 'timeShown'> & { event: Observed; multiple: boolean }) {
  const o = event.observation
  const label =
    event.availability === 'full' && (o.actor === 'tool' || o.actor === 'result')
      ? '查看工具记录'
      : sourceLabels[event.availability]
  const accessible = event.availability === 'full' || event.availability === 'partial'
  const mentions = [
    ...new Set(o.mentions?.map((e) => e.name).filter((name) => name !== o.observed_in?.name)),
  ]
  const feedback = Array.from(new Set(o.feedback.map(assessment).filter(Boolean))).join('，')
  const occurredAt = o.occurred_at ?? o.seen_at
  const at = time(occurredAt, true)
  const date = multiple || timeShown == null || at !== time(timeShown, true) ? at : ''
  const who = actors[o.actor]
  const context =
    o.observed_in &&
    (project?.name !== o.observed_in.name || project?.identity !== o.observed_in.identity)
  const hint = [who, date].filter(Boolean).join(' ')
  const body = (
    <div className="source">
      {accessible && <Original event={event} />}
      {context && <small>对话所在项目 {o.observed_in?.name}</small>}
      {mentions.length > 0 && <small>提及 {mentions.join('、')}</small>}
      {feedback && <small>根据对话推测，你{feedback}。</small>}
    </div>
  )
  if (!accessible) {
    return (
      <article className={itemVariants({ variant: 'record' })}>
        <div className="between">
          <span>{label}</span>
          <small>{hint}</small>
        </div>
        {body}
      </article>
    )
  }
  return (
    <Disclosure label={label} hint={hint} icon={multiple ? undefined : IconQuote}>
      {body}
    </Disclosure>
  )
}

function Original({ event, excerpt }: { event: Observed; excerpt?: Mentions }) {
  const [expanded, setExpanded] = useState(false)
  const query = useSource(event)
  if (query.isPending) return <Loading />
  if (query.isError && !query.isFetchNextPageError)
    return <Failure error={query.error} retry={() => void query.refetch()} />
  const first = query.data.pages[0]
  if (first.text === null) return <small>{sourceLabels[first.availability]}</small>
  const text = query.data.pages.map((page) => page.text).join('')
  const long = excerpt && (text.length > 160 || text.split('\n').length > 5)
  const mentions = first.availability === 'full' ? excerpt : undefined
  return (
    <>
      <blockquote dir="auto">{quotation(text, mentions, !!long && !expanded)}</blockquote>
      {long && (
        <Button
          variant="link"
          size="link"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
        >
          {expanded ? '收起原文' : '展开原文'}
        </Button>
      )}
      {(!long || expanded) && query.hasNextPage && !query.isFetchNextPageError && (
        <Button
          variant="link"
          size="link"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          继续查看原文
        </Button>
      )}
      {query.isFetchNextPageError && (
        <Failure error={query.error} retry={() => void query.fetchNextPage()} />
      )}
      {first.availability === 'partial' && <small>只保留了部分内容。</small>}
    </>
  )
}

export function Evidence({
  events,
  revision,
  selected,
  select,
  open,
}: {
  events: Observed[]
  revision: Revision
  selected?: Id
  select: (id: Id) => void
  open?: (id: Id) => void
}) {
  // Evidence refers to an observation, not the entire conversation. Two turns in
  // the same chat may support and contradict the same claim.
  const evidence = new Map(revision.evidence.map((item) => [item.observation, item]))
  const conflict = events.find((e) => evidence.get(e.id)?.relation === 'contradicts')
  const original = events.find(
    (e) =>
      e.observation.actor === 'user' && (e.availability === 'full' || e.availability === 'partial'),
  )
  const event = events.find((e) => e.id === selected) ?? conflict ?? original ?? events[0]
  const index = events.indexOf(event)
  const o = event.observation
  const at = o.occurred_at ?? o.seen_at
  const match = evidence.get(event.id)
  const accessible = event.availability === 'full' || event.availability === 'partial'
  const corrected = revision.origin === 'corrected' && at <= revision.at
  const note =
    match?.relation === 'contradicts'
      ? '与记忆不符'
      : corrected
        ? o.actor === 'user' && accessible
          ? '更正前的原话'
          : '更正前的记录'
        : match?.relation === 'qualifies'
          ? '补充说明'
          : ''
  const source = o.actor === 'user' ? (accessible ? '你的原话' : '记忆来源') : actors[o.actor]
  const tool = o.actor === 'tool' || o.actor === 'result'
  return (
    <section className="evidence" aria-label="记忆来源">
      <div className="source-heading" data-conflict={match?.relation === 'contradicts'}>
        <IconQuote aria-hidden />
        <span>{note || source}</span>
        {note && o.actor !== 'user' && <small>{actors[o.actor]}</small>}
        {events.length > 1 && (
          <div className="source-pager">
            <IconButton
              label="上一条来源"
              icon={IconChevronLeft}
              disabled={!index}
              onClick={() => select(events[index - 1].id)}
            />
            <span aria-live="polite">
              {index + 1} / {events.length}
            </span>
            <IconButton
              label="下一条来源"
              icon={IconChevronRight}
              disabled={index + 1 === events.length}
              onClick={() => select(events[index + 1].id)}
            />
          </div>
        )}
      </div>
      <div className="quote-body rounded-control" key={event.id}>
        {!accessible ? (
          <small>{sourceLabels[event.availability]}</small>
        ) : tool ? (
          <Disclosure label="查看工具记录">
            <Original event={event} />
          </Disclosure>
        ) : (
          <Original event={event} excerpt={match?.mentions ?? []} />
        )}
        <div className="source-footer">
          <div className="meta">
            <span>{hostName(o.source.host)}</span>
            {o.observed_in && <span title="对话所在项目">{o.observed_in.name}</span>}
            {(!open || (revision.period?.valid_at ?? revision.at) !== at) && (
              <time>{time(at, true)}</time>
            )}
          </div>
          {open && (
            <Button size="link" variant="link" onClick={() => open(o.experience)}>
              打开对话 <IconArrowUpRight aria-hidden />
            </Button>
          )}
        </div>
      </div>
    </section>
  )
}

type Mentions = Revision['evidence'][number]['mentions']

function quotation(text: string, mentions: Mentions, shorten: boolean) {
  if (!mentions?.length && !shorten) return text
  const chars = Array.from(text)
  const ranges = (mentions ?? [])
    .filter(({ start, end }) => start >= 0 && end <= chars.length && end > start)
    .sort((a, b) => a.start - b.start)
  // Keep the first annotated phrase in view even when a long turn starts with
  // unrelated text. Offsets refer to the full original, never a partial copy.
  let from = 0
  let to = chars.length
  if (shorten) {
    const focus = ranges[0]?.start ?? 0
    const before = chars
      .slice(Math.max(0, focus - 50), focus)
      .join('')
      .split('\n')
      .slice(-2)
    from = focus - Array.from(before.join('\n')).length
    const after = chars
      .slice(focus, from + 160)
      .join('')
      .split('\n')
      .slice(0, 4)
    to = focus + Array.from(after.join('\n')).length
  }
  const parts = []
  if (from > 0) parts.push('…')
  let cursor = from
  for (const { start, end } of ranges) {
    if (start < cursor || end > to) continue
    parts.push(chars.slice(cursor, start).join(''))
    parts.push(<mark key={start}>{chars.slice(start, end).join('')}</mark>)
    cursor = end
  }
  parts.push(chars.slice(cursor, to).join(''))
  if (to < chars.length) parts.push('…')
  return parts
}
