import { Menu } from '@base-ui/react/menu'
import {
  ArrowLeft,
  ArrowUpRight,
  ChevronRight,
  Ellipsis,
  History,
  Pencil,
  Quote,
  ShieldCheck,
  Sparkles,
} from 'lucide-react'
import { useState } from 'react'
import type { Detail, Id, Knowledge, Link } from '../data/contracts'
import { useDetail } from '../data/library'
import { topicStyle } from '../library/theme'
import { CloseButton, Failure, IconButton, Loading, Overlay } from '../shared/controls'
import { hostName, origins, time, validity } from '../shared/format'
import { Manage, type Action } from './Manage'
import { Sources } from './Sources'
import { Receipts } from './Receipts'

interface Props {
  initial: Id
  close: () => void
  notify: (message: string) => void
}
type Open = (id: Id) => void

export function Drawer({ initial, close, notify }: Props) {
  const [trail, setTrail] = useState([initial])
  const id = trail[trail.length - 1]
  const back = trail.length > 1 ? () => setTrail(trail.slice(0, -1)) : undefined
  function open(next: Id) {
    const earlier = trail.indexOf(next)
    setTrail(earlier < 0 ? [...trail, next] : trail.slice(0, earlier + 1))
  }
  return (
    <Overlay title="详情" variant="drawer" close={close}>
      <Content
        key={id}
        id={id}
        open={open}
        back={back}
        removed={(message) => {
          notify(message)
          ;(back ?? close)()
        }}
      />
    </Overlay>
  )
}

function Content({
  id,
  open,
  back,
  removed,
}: {
  id: Id
  open: Open
  back?: () => void
  removed: (s: string) => void
}) {
  const query = useDetail(id)
  const [editing, setEditing] = useState<{ action: Action; document: Detail['document'] }>()
  const [notice, setNotice] = useState('')
  const [expanded, setExpanded] = useState(false)
  const pages = query.data?.pages
  const first = pages?.[0]
  const doc = first?.document
  const returnButton = back && <IconButton icon={ArrowLeft} label="返回" onClick={back} />
  if (!doc || !first || !pages || (query.isError && !query.isFetchNextPageError)) {
    return (
      <div className="detail">
        <div className="between">
          {returnButton}
          <span />
          <CloseButton />
        </div>
        {query.isPending ? (
          <Loading />
        ) : (
          <Failure error={query.error} retry={() => void query.refetch()} />
        )}
      </div>
    )
  }
  const knowledge = doc.fact.kind === 'knowledge' ? doc.fact.data : null
  const experience = doc.fact.kind === 'experience' ? doc.fact.data : null
  const protectedItem = knowledge?.retention.protected ?? experience?.protected ?? false
  const revoked = knowledge?.current.validity === 'revoked'
  const topic = knowledge?.current.meaning.topic ?? hostName(experience!.host)
  const { Icon, style } = topicStyle(topic)
  const related = pages.flatMap((p) => p.related.items)
  const sources = pages.flatMap((p) => p.observations.items)
  const records = pages.flatMap((p) => p.recalls.items)
  function start(action: Action) {
    setNotice('')
    setEditing({ action, document: first!.document })
  }
  const menu = [
    ...(knowledge
      ? [{ name: revoked ? '恢复使用' : '撤销要求', op: revoked ? 'resume' : 'revoke' } as const]
      : []),
    {
      name: protectedItem ? '取消保护' : '保护这条' + (knowledge ? '记忆' : '经历'),
      op: 'protect',
    } as const,
    { name: '检查能否找回', op: 'capacity' } as const,
    ...(experience && !protectedItem ? [{ name: '仅删除原文', op: 'release' } as const] : []),
    { name: knowledge ? '删除记忆' : '删除经历', op: 'delete' } as const,
  ]

  return (
    <div className="detail">
      <div className="sheetbar" style={style}>
        {returnButton}
        <span className="topic ellipsize">
          <span className="glyph">
            <Icon />
          </span>
          {topic}
        </span>
        {protectedItem && <ShieldCheck aria-label="已保护" />}
        <span className="fill" />
        {knowledge && !revoked && (
          <button className="btn" onClick={() => start('edit')}>
            <Pencil />
            更正
          </button>
        )}
        <Menu.Root>
          <Menu.Trigger className="icon" aria-label="更多操作" title="更多操作">
            <Ellipsis />
          </Menu.Trigger>
          <Menu.Portal>
            <Menu.Positioner align="end" sideOffset={5} className="floating">
              <Menu.Popup className="menu">
                {menu.map((entry) => (
                  <Menu.Item
                    key={entry.op}
                    className={entry.op === 'delete' ? 'red' : ''}
                    onClick={() => start(entry.op)}
                  >
                    {entry.name}
                  </Menu.Item>
                ))}
              </Menu.Popup>
            </Menu.Positioner>
          </Menu.Portal>
        </Menu.Root>
        <CloseButton />
      </div>
      {notice && (
        <p role="status" className="notice">
          {notice}
        </p>
      )}
      {knowledge && <Understanding value={knowledge} narrow={() => start('narrow')} />}
      {experience && (
        <>
          <h2 className="statement">{experience.goal}</h2>
          <div className="meta">
            <History />
            {hostName(experience.host)} · {time(experience.started_at, true)}
          </div>
          {first.episode && (
            <section className="offer">
              <h3>经历摘要</h3>
              {first.episode.action && <p>{first.episode.action}</p>}
              {first.episode.outcome && <p>{first.episode.outcome}</p>}
              {first.episode.feedback && <p>{first.episode.feedback}</p>}
              {!first.episode.action && !first.episode.outcome && !first.episode.feedback && (
                <p>{first.episode.goal}</p>
              )}
            </section>
          )}
        </>
      )}
      {related.length > 0 && (
        <Related entries={related} open={open} label={knowledge ? '相关经历' : '相关记忆'} />
      )}
      {sources.length > 0 && <Sources events={sources} />}
      {!!knowledge?.history.length && (
        <details className="fold">
          <summary>版本记录</summary>
          {knowledge.history
            .slice()
            .reverse()
            .map((rev) => (
              <article className="history-entry" key={rev.id}>
                <small>
                  {time(rev.at, true)} · {origins[rev.origin]}
                </small>
                <p>{rev.meaning.statement}</p>
                <small>适用于{rev.meaning.scope}</small>
              </article>
            ))}
        </details>
      )}
      {records.length > 0 && (
        <details
          className="fold"
          open={expanded}
          onToggle={(e) => setExpanded(e.currentTarget.open)}
        >
          <summary>检索记录</summary>
          {expanded && <Receipts records={records} current={id} open={open} />}
        </details>
      )}
      {query.hasNextPage && (
        <button
          className="text more"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          加载更多记录
        </button>
      )}
      <Failure error={query.error} />
      {editing && (
        <Manage
          {...editing}
          close={() => setEditing(undefined)}
          removed={removed}
          saved={(msg) => {
            setEditing(undefined)
            setNotice(msg)
          }}
        />
      )}
    </div>
  )
}

function Understanding({ value, narrow }: { value: Knowledge; narrow: () => void }) {
  const { meaning: m, origin, validity: state, evidence } = value.current
  const Icon = origin === 'explicit' || origin === 'corrected' ? Quote : Sparkles
  const count = new Set(evidence.map((link) => link.experience)).size
  return (
    <>
      <h2 className="statement">{m.statement}</h2>
      <div className="meta">
        <Icon />
        {origins[origin]}
        {count > 0 && <> · {count} 段经历</>}
      </div>
      {state === 'active' ? (
        m.guidance !== m.statement && (
          <section className="offer">
            <h3>
              <ArrowUpRight />
              给智能体的建议
            </h3>
            <p>{m.guidance}</p>
          </section>
        )
      ) : (
        <p className="notice">{validity[state]}，Clumsies 不会把它作为当前要求发给智能体。</p>
      )}
      <section className="block">
        <h3>适用范围</h3>
        <div className="between">
          <span>{m.scope}</span>
          {state !== 'revoked' && !m.only_here && count === 1 && (
            <button className="text link" onClick={narrow}>
              只限这次
              <ChevronRight />
            </button>
          )}
        </div>
        {m.rationale && <p className="rationale">{m.rationale}</p>}
        {(m.exceptions.length > 0 || m.conditions.length > 0) && (
          <details className="criteria">
            <summary>条件与例外</summary>
            {m.conditions.map((group, index) => (
              <p key={index}>问题中需包含“{group.join('”或“')}”</p>
            ))}
            {m.exceptions.length > 0 && (
              <p>
                出现以下任一说法时，忽略这条要求
                <br />
                {m.exceptions.join('、')}
              </p>
            )}
          </details>
        )}
      </section>
    </>
  )
}

const relations = { supports: '与记忆一致', contradicts: '与记忆不符', qualifies: '补充适用条件' }
function Related({ entries, open, label }: { entries: Link[]; open: Open; label: string }) {
  return (
    <section className="block">
      <h3>{label}</h3>
      {entries.map(({ item, relation }) => (
        <button className="linked" key={item.id} onClick={() => open(item.id)}>
          <span>
            <strong>{item.title}</strong>
            <small>
              {item.kind === 'experience' ? hostName(item.topic) : item.topic} ·{' '}
              {time(item.at, true)}
              {relation && <> · {relations[relation]}</>}
            </small>
          </span>
          <ChevronRight />
        </button>
      ))}
    </section>
  )
}
