import { useEffect, useRef } from 'react'
import type { GraphTarget, GraphPoint, Id, NodeProfile } from '../data/contracts'
import { Overlay, Loading } from '../shared/controls'
import { DetailView } from './DetailView'
import { MemoryHistory, NodeFields } from './Memory'
import { CurrentNode } from './NodePanel'

interface Actions {
  removed: (notice: string) => void
  saved: (notice: string) => void
}
export interface NodeContext {
  point: GraphPoint
  profile?: NodeProfile
  choose: (id: Id) => void
}

interface Props extends Actions {
  id: string
  busy: boolean
  hidden: boolean
  target: GraphTarget
  memory?: Id
  profile?: NodeProfile
  point?: GraphPoint
  choose: (id: Id) => void
  source: (id: Id) => void
}

export function Inspector({
  id,
  busy,
  hidden,
  target,
  point,
  memory,
  profile,
  choose,
  source,
  ...actions
}: Props) {
  const panel = useRef<HTMLElement>(null)
  useEffect(() => {
    if (document.activeElement === document.body) panel.current?.focus({ preventScroll: true })
  }, [])
  const record = target.kind === 'entity' ? memory : target.id
  const node = target.kind === 'entity' && point ? { point, profile, choose } : undefined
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
        {record ? (
          (!hidden || !node) && (
            <DetailView
              key={record}
              id={record}
              node={node}
              source={source}
              hidden={hidden}
              {...actions}
            />
          )
        ) : node ? (
          <div className="detail">
            <CurrentNode point={node.point} />
            {profile && <NodeFields fields={profile.fields} open={choose} />}
            <MemoryHistory state={profile?.state} entityName={node.point.label} />
          </div>
        ) : busy ? (
          <Loading />
        ) : (
          <p role="status" className="p-5 text-sm text-muted-foreground">
            没有可核对的记忆
          </p>
        )}
      </aside>
    </div>
  )
}

export function Conversation({ id, close, ...actions }: Actions & { id: Id; close: () => void }) {
  return (
    <Overlay title="来源对话" close={close}>
      <div className="conversation">
        <DetailView key={id} id={id} conversation {...actions} />
      </div>
    </Overlay>
  )
}
