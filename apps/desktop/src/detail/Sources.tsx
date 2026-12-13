import { ChevronDown, Quote } from 'lucide-react'
import { useState } from 'react'
import type { Actor, Availability, Feedback, Observed } from '../data/contracts'
import { useSource } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { time } from '../shared/format'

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

export function Sources({ events }: { events: Observed[] }) {
  return (
    <section className="block">
      <h3>当时的对话</h3>
      {events.map((event) => (
        <EventRow key={event.id} event={event} />
      ))}
    </section>
  )
}

function EventRow({ event }: { event: Observed }) {
  const [open, setOpen] = useState(false)
  const o = event.observation
  const label =
    event.availability === 'full' && (o.actor === 'tool' || o.actor === 'result')
      ? '查看工具记录'
      : sourceLabels[event.availability]
  const accessible = event.availability === 'full' || event.availability === 'partial'
  const feedback = Array.from(new Set(o.feedback.map(assessment).filter(Boolean))).join('，')
  return (
    <article className="source">
      <div className="between">
        <span>
          <strong>{actors[o.actor]}</strong>
          <small> · {time(o.occurred_at ?? o.seen_at, true)}</small>
        </span>
        {accessible ? (
          <button className="text link" onClick={() => setOpen(!open)} aria-expanded={open}>
            {open ? <ChevronDown /> : <Quote />}
            {open ? '收起' : label}
          </button>
        ) : (
          <small>{label}</small>
        )}
      </div>
      {feedback && (
        <small>
          {o.feedback.some((f) => f.judge === 'system_one') ? 'SystemOne' : 'Clumsies'} 推测你
          {feedback}。
        </small>
      )}
      {accessible && open && <Original event={event} />}
    </article>
  )
}

function Original({ event }: { event: Observed }) {
  const query = useSource(event)
  if (query.isPending) return <Loading />
  if (query.isError) return <Failure error={query.error} retry={() => void query.refetch()} />
  const first = query.data.pages[0]
  if (first.text === null) return <small>{sourceLabels[first.availability]}</small>
  return (
    <>
      <blockquote dir="auto">{query.data.pages.map((page) => page.text).join('')}</blockquote>
      {query.hasNextPage && (
        <button
          className="text link"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          继续查看原文
        </button>
      )}
      {first.availability === 'partial' && <small>只保留了部分内容。</small>}
    </>
  )
}
