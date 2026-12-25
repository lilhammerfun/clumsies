import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuTrigger,
  DropdownMenuItem,
  DropdownMenuContent,
} from '@/components/ui/dropdown-menu'
import { Disclosure } from '@/components/ui/disclosure'
import {
  IconFileText,
  IconFileCheck,
  IconDots,
  IconLock,
  IconPencil,
  IconRestore,
} from '@tabler/icons-react'
import { useState } from 'react'
import type { Detail, Id } from '../data/contracts'
import { memoryKind } from '../shared/knowledge'
import { Attributes, CurrentNode, NodeText } from './NodePanel'
import { usage, summaryRows } from './presentation'
import { MemoryMeta, MemoryNotes, Rules } from './Understanding'
import { VersionHistory } from './VersionHistory'
import { useDetail } from '../data/library'
import { Failure, Loading, CloseButton } from '../shared/controls'
import { hostName, time } from '../shared/format'
import { Manage, type Action } from './Manage'
import { Sources, Evidence } from './Sources'
import { Receipts } from './Receipts'
import { MemoryHistory, NodeFields } from './Memory'
import type { NodeContext } from './Inspector'

export function DetailView({
  id,
  node,
  source,
  conversation,
  hidden,
  removed,
  saved,
}: {
  id: Id
  node?: NodeContext
  source?: (id: Id) => void
  conversation?: boolean
  hidden?: boolean
  removed: (s: string) => void
  saved: (message: string) => void
}) {
  const query = useDetail(id)
  const [sourceId, selectSource] = useState<Id>()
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
        {conversation && <CloseButton />}
        {node && <CurrentNode point={node.point} />}
        {query.isPending ? (
          <Loading />
        ) : (
          <Failure error={query.error} retry={() => void query.refetch()} />
        )}
      </div>
    )
  }
  if (doc.id !== id || (node && doc.fact.kind !== 'knowledge'))
    return <p role="alert">未找到这条记忆</p>
  const knowledge = doc.fact.kind === 'knowledge' ? doc.fact.data : null
  const experience = doc.fact.kind === 'experience' ? doc.fact.data : null
  const protectedItem = knowledge?.retention.protected ?? experience?.protected ?? false
  const info = knowledge && usage(knowledge)
  const revoked = knowledge?.current.validity === 'revoked'
  const summary = experience ? summaryRows(experience.goal, first.episode) : []
  const sources = pages.flatMap((p) => p.observations.items)
  const evidence = knowledge && sources.length > 0 && !hidden && (
    <Evidence
      events={sources}
      revision={knowledge.current}
      selected={sourceId}
      select={selectSource}
      open={editing ? undefined : source}
    />
  )
  const start = (action: Action) => {
    setAssessment('')
    setEditing({ action, document: doc, projects: first.projects })
  }

  const correct = knowledge && (
    <Button
      variant="ghost"
      size="sm"
      className="correct-memory text-foreground"
      onClick={() => start(revoked ? 'resume' : 'edit')}
    >
      {revoked ? <IconRestore aria-hidden /> : <IconPencil aria-hidden />}
      {revoked ? '恢复使用' : '更正记忆'}
    </Button>
  )
  const manager = editing && (
    <Manage
      {...editing}
      evidence={editing.document.version === doc.version ? evidence : undefined}
      close={() => setEditing(undefined)}
      removed={removed}
      saved={(msg) => {
        setEditing(undefined)
        if (editing.action === 'capacity') setAssessment(msg)
        else saved(msg)
      }}
    />
  )
  const noSource = knowledge && !sources.length && (
    <p className="no-source p-2 text-[13px] text-muted-foreground">暂无可核对的来源</p>
  )
  const meta = knowledge && info && <MemoryMeta revision={knowledge.current} info={info} />
  const metaInHeader = !node && knowledge && !info?.instruction

  const records = pages.flatMap((p) => p.recalls.items)
  const menu = [
    ...(info?.canNarrow ? [{ name: '只限这次', op: 'narrow' } as const] : []),
    ...(knowledge && !revoked ? [{ name: '撤销记忆', op: 'revoke' } as const] : []),
    {
      name: protectedItem ? '取消保护' : '保护这' + (knowledge ? '条记忆' : '段对话'),
      op: 'protect',
    } as const,
    { name: '检查能否找回', op: 'capacity' } as const,
    ...(experience && !protectedItem ? [{ name: '仅删除原文', op: 'release' } as const] : []),
    { name: knowledge ? '删除记忆' : '删除对话', op: 'delete' } as const,
  ]

  const last = pages.at(-1)!
  const loadMore = (label: string) => (
    <Button
      variant="link"
      className="more"
      disabled={query.isFetchingNextPage}
      onClick={() => void query.fetchNextPage()}
    >
      {label}
    </Button>
  )

  return (
    <>
      <header className="sheetbar">
        {node ? (
          <CurrentNode point={node.point} />
        ) : metaInHeader ? (
          meta
        ) : (
          <span className="node-type">
            {knowledge && <IconFileCheck aria-hidden />}
            {knowledge ? memoryKind(knowledge.current.meaning.claim?.predicate) : '来源对话'}
          </span>
        )}
        {protectedItem && <IconLock className="size-4 text-highlight" aria-label="已保护" />}
        {correct}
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

        {conversation && <CloseButton />}
      </header>
      <div className="detail">
        <section aria-label={knowledge ? '当前记忆' : '对话内容'} className="memory-review">
          <NodeText text={knowledge?.current.meaning.statement ?? experience?.goal ?? ''} as="h2">
            {!metaInHeader && meta}
            {info && <MemoryNotes info={info} />}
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
          </NodeText>
          {evidence}
          {noSource}
          {knowledge && last.observations.next != null && loadMore('加载更多来源')}
        </section>
        <div className="detail-items">
          {records.length > 0 && (
            <Receipts
              records={records}
              current={id}
              revision={knowledge?.current}
              hidden={hidden}
              more={last.recalls.next != null && loadMore('加载更多检索记录')}
            />
          )}
          {summary.length > 0 && (
            <Disclosure icon={IconFileText} label="对话摘要">
              <Attributes rows={summary} />
            </Disclosure>
          )}
          {experience && sources.length > 0 && (
            <Sources
              events={sources}
              project={first.episode?.mixed_projects ? undefined : first.episode?.observed_in}
              timeShown={experience.started_at}
            />
          )}

          {experience && last.observations.next != null && loadMore('加载更多对话记录')}
          {info && <Rules info={info} />}
          {!!knowledge?.history.length && <VersionHistory revisions={knowledge.history} />}
          {node?.profile && (
            <NodeFields fields={node.profile.fields} selected={id} open={node.choose} />
          )}
          <MemoryHistory
            state={node ? node.profile?.state : first.state}
            shownRecall={records[0]?.at}
            entityName={node?.point.label}
          />
          <Failure error={query.error} />
        </div>
        {manager}
      </div>
    </>
  )
}
