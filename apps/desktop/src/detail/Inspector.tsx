import { useEffect, useId, useRef, useState } from 'react'
import { Collapsible } from '@base-ui/react/collapsible'
import { IconArrowDown, IconArrowLeft, IconArrowUp, IconChevronDown } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import type { GraphTarget, GraphPoint, Id } from '../data/contracts'
import { useDetail } from '../data/library'
import { groupsFor, type ConnectionGroup } from '../space/connections'
import { nodeType, type Scene } from '../space/model'
import { Failure, IconButton, Loading } from '../shared/controls'
import { relationName } from '../shared/knowledge'
import { DetailView } from './DetailView'
import { MemoryHistory, NodeFields } from './Memory'
import { CurrentNode, NodeLink, NodePanel } from './NodePanel'
import { usage } from './presentation'

interface Props {
  id: string
  hidden: boolean
  target: GraphTarget
  branch: Scene
  busy: boolean
  more?: () => void
  point?: GraphPoint
  back?: () => void
  follow: (target: GraphTarget) => void
  removed: (notice: string) => void
  saved: (notice: string) => void
}

export function Inspector({
  id,
  hidden,
  target,
  point,
  branch,
  busy,
  more,
  follow,
  back,
  removed,
  saved,
}: Props) {
  const panel = useRef<HTMLElement>(null)
  useEffect(() => {
    if (document.activeElement === document.body) panel.current?.focus({ preventScroll: true })
  }, [])
  const previous = back && <IconButton label="返回" icon={IconArrowLeft} onClick={back} />
  return (
    <div className="inspector-frame">
      <aside
        id={id}
        hidden={hidden}
        tabIndex={-1}
        ref={panel}
        className="inspector rounded-dialog outline-none"
        aria-label="详情"
      >
        {target.kind === 'entity' ? (
          <NodePanel
            summary={
              <CurrentNode
                name={point?.label}
                kind={point ? nodeType(point) : ''}
                previous={previous}
              >
                {branch.profile && (
                  <NodeFields
                    fields={branch.profile.fields}
                    open={(id) => follow({ kind: 'knowledge', id })}
                  />
                )}
              </CurrentNode>
            }
          >
            <Connections id={target.id} follow={follow} branch={branch} busy={busy} more={more} />
            <MemoryHistory state={branch.profile?.state} />
          </NodePanel>
        ) : (
          <DetailView
            id={target.id}
            open={(id, kind = 'knowledge') => follow({ id, kind })}
            previous={previous}
            removed={removed}
            saved={saved}
          />
        )}
      </aside>
    </div>
  )
}

function Connections({
  id,
  follow,
  branch,
  busy,
  more,
}: { id: Id } & Pick<Props, 'branch' | 'busy' | 'more' | 'follow'>) {
  const sections = groupsFor(id, branch)
  if (!sections.length && !more) {
    if (branch.profile?.fields.length) return null
    return busy ? <Loading /> : <p className="mt-6 text-muted-foreground">暂无关联记忆</p>
  }
  return (
    <section className="connections" aria-label="关联节点">
      {sections.map((group) => (
        <Relationship key={group.direction + ':' + group.predicate} group={group} follow={follow} />
      ))}
      {(more || busy) && (
        <Button variant="link" className="more" disabled={busy} onClick={more}>
          {busy ? '加载中…' : '显示更多关联'}
        </Button>
      )}
    </section>
  )
}

function Relationship({
  group: { predicate, direction, rows },
  follow,
}: {
  group: ConnectionGroup
  follow: Props['follow']
}) {
  const label = useId()
  const outgoing = direction === 'outgoing'
  const Arrow = outgoing ? IconArrowDown : IconArrowUp
  const description = outgoing ? '当前节点指向关联节点' : '关联节点指向当前节点'
  const name = relationName(predicate)
  const points = new Map(rows.map(({ point }) => [point.target.id, point]))
  const memories = [...new Set(rows.map(({ memory }) => memory).filter((id) => !points.has(id)))]
  const heading = (
    <>
      <Arrow aria-hidden />
      <span className="item-label">{name}</span>
      <span className="sr-only">{description}</span>
    </>
  )
  return (
    <Collapsible.Root render={<section />} className="connection-group">
      <h3 id={label}>
        {memories.length ? (
          <Collapsible.Trigger
            render={<Button variant="item" className="connection-toggle" />}
            title={`查看「${name}」的关联记忆`}
          >
            {heading}
            <IconChevronDown className="chevron" aria-hidden />
          </Collapsible.Trigger>
        ) : (
          <span className="connection-label" title={description}>
            {heading}
          </span>
        )}
      </h3>
      {memories.length > 0 && (
        <Collapsible.Panel className="connection-preview">
          <ConnectionMemories ids={memories} follow={follow} />
        </Collapsible.Panel>
      )}
      <ul className="connection-values" aria-labelledby={label}>
        {Array.from(points.values(), (point) => (
          <li key={point.target.id}>
            <NodeLink
              kind={nodeType(point)}
              title={point.label}
              onClick={() => follow(point.target)}
            />
          </li>
        ))}
      </ul>
    </Collapsible.Root>
  )
}

// A single predicate can span many pages of neighbors. Fetch details only for
// the visible batch, even if the user has already loaded the entire graph.
const previewPageSize = 4

function ConnectionMemories({ ids, follow }: { ids: Id[]; follow: Props['follow'] }) {
  const [limit, setLimit] = useState(previewPageSize)
  return (
    <>
      {ids.slice(0, limit).map((id) => (
        <ConnectionMemory key={id} id={id} follow={follow} />
      ))}
      {limit < ids.length && (
        <Button variant="link" size="sm" onClick={() => setLimit(limit + previewPageSize)}>
          显示更多记忆
        </Button>
      )}
    </>
  )
}

function ConnectionMemory({ id, follow }: { id: Id; follow: Props['follow'] }) {
  const query = useDetail(id)
  if (query.isPending) return <Loading />
  if (query.isError) return <Failure error={query.error} retry={() => void query.refetch()} />
  const fact = query.data.pages[0].document.fact
  if (fact.kind !== 'knowledge') return <p>未找到关联记忆</p>
  const { warning, limit } = usage(fact.data)
  return (
    <NodeLink
      title={fact.data.current.meaning.statement}
      detail={warning || limit}
      onClick={() => follow({ kind: 'knowledge', id })}
    />
  )
}
