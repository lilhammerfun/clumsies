import { itemVariants } from '@/components/ui/item'
import { Button } from '@/components/ui/button'
import { IconQuote, IconMessage } from '@tabler/icons-react'
import { Disclosure } from '@/components/ui/disclosure'
import { NodeLink } from './NodePanel'
import type { Actor, Availability, Entity, Feedback, Observed, Id, Link } from '../data/contracts'
import { useSource } from '../data/library'
import { Failure, Loading } from '../shared/controls'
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
  links: Link[]
  project?: Entity
  timeShown?: number
  correctedAt?: number
  openConversation?: (id: Id) => void
}

export function Sources({ events, links, ...context }: SourceProps) {
  const multiple = events.length > 1
  const relations = new Map(links.map((link) => [link.event, link.relation]))
  const rows = events.map((event) => (
    <EventRow
      key={event.id}
      event={event}
      multiple={multiple}
      relation={relations.get(event.id)}
      {...context}
    />
  ))
  if (!multiple) return rows
  return (
    <Disclosure icon={IconQuote} label={context.openConversation ? '记忆来源' : '对话记录'}>
      {rows}
    </Disclosure>
  )
}

function EventRow({
  event,
  openConversation,
  relation,
  multiple,
  project,
  timeShown,
  correctedAt,
}: Omit<SourceProps, 'events' | 'links'> & {
  event: Observed
  multiple: boolean
  relation?: Link['relation']
}) {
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
  const who = openConversation ? hostName(o.source.host) : actors[o.actor]
  const context =
    o.observed_in &&
    (project?.name !== o.observed_in.name || project?.identity !== o.observed_in.identity)
  const beforeCorrection = correctedAt != null && occurredAt <= correctedAt
  const note =
    relation === 'contradicts'
      ? '与记忆不符'
      : relation !== 'qualifies'
        ? ''
        : !beforeCorrection
          ? '补充说明'
          : o.actor === 'user' && accessible
            ? '更正前的原话'
            : '更正前的记录'
  const hint = [who, date].filter(Boolean).join(' ')
  const body = (
    <div className="source">
      {note && <small className="text-highlight">{note}</small>}
      {openConversation && o.actor !== 'user' && <small>{actors[o.actor]}</small>}
      {accessible && <Original event={event} />}
      {context && <small>对话所在项目 {o.observed_in?.name}</small>}
      {mentions.length > 0 && <small>提及 {mentions.join('、')}</small>}
      {feedback && <small>根据对话推测，你{feedback}。</small>}
      {openConversation && (
        <NodeLink
          icon={IconMessage}
          title="打开对话"
          onClick={() => openConversation(o.experience)}
        />
      )}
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

function Original({ event }: { event: Observed }) {
  const query = useSource(event)
  if (query.isPending) return <Loading />
  if (query.isError && !query.isFetchNextPageError)
    return <Failure error={query.error} retry={() => void query.refetch()} />
  const first = query.data.pages[0]
  if (first.text === null) return <small>{sourceLabels[first.availability]}</small>
  return (
    <>
      <blockquote dir="auto">{query.data.pages.map((page) => page.text).join('')}</blockquote>
      {query.hasNextPage && !query.isFetchNextPageError && (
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
