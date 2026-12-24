import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuItem,
  DropdownMenuContent,
} from '@/components/ui/dropdown-menu'
import { Disclosure } from '@/components/ui/disclosure'
import {
  IconMessage,
  IconFileText,
  IconHistory,
  IconCirclesRelation,
  IconDots,
  IconLock,
} from '@tabler/icons-react'
import { useState, type ReactNode } from 'react'
import type { Detail, Id, Item } from '../data/contracts'
import { memoryKind } from '../shared/knowledge'
import { Attributes, NodeHeader, NodePanel, NodeLink } from './NodePanel'
import { usage, relatedItems, relatedGroups, type RelatedItem, summaryRows } from './presentation'
import { MemoryContext, Rules } from './Understanding'
import { VersionHistory } from './VersionHistory'
import { useDetail } from '../data/library'
import { Failure, Loading } from '../shared/controls'
import { hostName, time, titleKey } from '../shared/format'
import { Manage, type Action } from './Manage'
import { Sources } from './Sources'
import { Receipts } from './Receipts'
import { MemoryHistory } from './Memory'

type Open = (id: Id, kind?: Item['kind']) => void

export function DetailView({
  id,
  open,
  previous,
  removed,
  saved,
}: {
  id: Id
  open: Open
  previous: ReactNode
  removed: (s: string) => void
  saved: (message: string) => void
}) {
  const query = useDetail(id)
  const [editing, setEditing] = useState<{
    action: Action
    document: Detail['document']
    projects?: Detail['projects']
  }>()
  const [assessment, setAssessment] = useState('')
  const pages = query.data?.pages
  const first = pages?.[0]
  const doc = first?.document
  if (!doc || !first || !pages || (query.isError && !query.isFetchNextPageError)) {
    return (
      <div className="detail">
        {previous}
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
  const info = knowledge && usage(knowledge)
  const revoked = knowledge?.current.validity === 'revoked'
  const summary = experience ? summaryRows(experience.goal, first.episode) : []
  const sources = pages.flatMap((p) => p.observations.items)
  const links = pages.flatMap((p) => p.related.items)
  const related = relatedItems(pages)
  const connections = related.length > 0 && (
    <Related entries={related} open={open} goal={experience?.goal} />
  )
  const records = pages.flatMap((p) => p.recalls.items)
  const start = (action: Action) => {
    setAssessment('')
    setEditing({ action, document: doc, projects: first.projects })
  }
  const menu = [
    ...(knowledge && !revoked ? [{ name: '更正记忆', op: 'edit' } as const] : []),
    ...(info?.canNarrow ? [{ name: '只限这次', op: 'narrow' } as const] : []),
    ...(knowledge
      ? [{ name: revoked ? '恢复使用' : '撤销记忆', op: revoked ? 'resume' : 'revoke' } as const]
      : []),
    {
      name: protectedItem ? '取消保护' : '保护这' + (knowledge ? '条记忆' : '段对话'),
      op: 'protect',
    } as const,
    { name: '检查能否找回', op: 'capacity' } as const,
    ...(experience && !protectedItem ? [{ name: '仅删除原文', op: 'release' } as const] : []),
    { name: knowledge ? '删除记忆' : '删除对话', op: 'delete' } as const,
  ]

  return (
    <NodePanel
      title={knowledge?.current.meaning.statement ?? experience?.goal}
      toolbar={
        <NodeHeader
          kind={knowledge ? memoryKind(knowledge.current.meaning.claim?.predicate) : '对话'}
          previous={previous}
        >
          {protectedItem && <IconLock className="size-4 text-highlight" aria-label="已保护" />}
          <DropdownMenu>
            <DropdownMenuTrigger
              render={
                <Button variant="ghost" size="icon-sm" aria-label="更多操作" title="更多操作" />
              }
            >
              <IconDots />
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              {menu.map((entry) => (
                <DropdownMenuItem
                  key={entry.op}
                  variant={entry.op === 'delete' ? 'destructive' : 'default'}
                  onClick={() => start(entry.op)}
                >
                  {entry.name}
                </DropdownMenuItem>
              ))}
            </DropdownMenuContent>
          </DropdownMenu>
        </NodeHeader>
      }
      context={
        <>
          {knowledge && info && <MemoryContext revision={knowledge.current} info={info} />}
          {experience && (
            <div className="meta">
              <span>{hostName(experience.host)}</span>
              <time>{time(experience.started_at, true)}</time>
              {first.episode?.mixed_projects ? (
                <span>涉及多个项目</span>
              ) : (
                first.episode?.observed_in && <span>{first.episode.observed_in.name}</span>
              )}
            </div>
          )}
          {assessment && (
            <p role="status" className="notice">
              {assessment}
            </p>
          )}
        </>
      }
    >
      {connections}
      {summary.length > 0 && (
        <Disclosure icon={IconFileText} label="对话摘要">
          <Attributes rows={summary} />
        </Disclosure>
      )}
      {sources.length > 0 && (
        <Sources
          events={sources}
          links={links}
          project={first.episode?.mixed_projects ? undefined : first.episode?.observed_in}
          correctedAt={knowledge?.current.origin === 'corrected' ? knowledge.current.at : undefined}
          timeShown={experience?.started_at ?? knowledge?.current.period?.valid_at}
          openConversation={knowledge ? (id) => open(id, 'experience') : undefined}
        />
      )}
      {info && <Rules info={info} />}
      <MemoryHistory state={first.state} />
      {!!knowledge?.history.length && <VersionHistory revisions={knowledge.history} />}
      {records.length > 0 && (
        <Disclosure label="检索记录" icon={IconHistory}>
          <Receipts records={records} current={id} open={open} />
        </Disclosure>
      )}
      {query.hasNextPage && (
        <Button
          variant="link"
          className="more"
          disabled={query.isFetchingNextPage}
          onClick={() => void query.fetchNextPage()}
        >
          加载更多记录
        </Button>
      )}
      <Failure error={query.error} />
      {editing && (
        <Manage
          {...editing}
          close={() => setEditing(undefined)}
          removed={removed}
          saved={(msg) => {
            setEditing(undefined)
            if (editing.action === 'capacity') setAssessment(msg)
            else saved(msg)
          }}
        />
      )}
    </NodePanel>
  )
}

function Related({ entries, open, goal }: { entries: RelatedItem[]; open: Open; goal?: string }) {
  return (['knowledge', 'experience'] as const).map((kind) => {
    const links = entries.filter(({ item }) => item.kind === kind)
    if (!links.length) return null
    const memories = kind === 'knowledge'
    if (
      memories &&
      goal &&
      links.length === 1 &&
      titleKey(links[0].item.title) === titleKey(goal) &&
      links[0].relation === 'supports'
    ) {
      return (
        <NodeLink
          key={kind}
          icon={IconCirclesRelation}
          title="查看这条记忆"
          onClick={() => open(links[0].item.id, kind)}
        />
      )
    }
    return (
      <Disclosure
        key={kind}
        icon={memories ? IconCirclesRelation : IconMessage}
        label={memories ? '关联记忆' : '相关对话'}
      >
        {relatedGroups(links).map(({ key, via, rows, origin, date }) => (
          <div className="related-group" key={key}>
            {via && (
              <p className="shared-subject">
                共同提及 <strong>{via.name}</strong>
              </p>
            )}
            {(origin || date) && (
              <p className="meta">
                {origin && <span>{origin}</span>}
                {date && <span>{date}</span>}
              </p>
            )}
            {rows.map((row) => {
              const { item, title, summary, notes } = row
              const hints = [...notes, !origin && row.origin, !date && row.date].filter(Boolean)
              return (
                <NodeLink
                  key={item.id}
                  title={title}
                  detail={
                    (!!summary || hints.length > 0) && (
                      <>
                        {summary && <span className="memory-excerpt">{summary}</span>}
                        {hints.map((hint) => (
                          <span key={String(hint)}>{hint}</span>
                        ))}
                      </>
                    )
                  }
                  onClick={() => open(item.id, item.kind)}
                />
              )
            })}
          </div>
        ))}
      </Disclosure>
    )
  })
}
