import { useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import type { Icon } from '@tabler/icons-react'
import type { Attribute } from './presentation'
import { Button } from '@/components/ui/button'
import { NodeType } from '../shared/NodeType'

export function NodePanel({
  toolbar,
  summary,
  title,
  context,
  children,
}: {
  toolbar?: ReactNode
  summary?: ReactNode
  title?: string
  context?: ReactNode
  children: ReactNode
}) {
  return (
    <>
      {toolbar}
      <div className="detail">
        {summary}
        {title && (
          <NodeText key={title} text={title} as="h2">
            {context}
          </NodeText>
        )}
        <div className="detail-items">{children}</div>
      </div>
    </>
  )
}

export function CurrentNode({
  name,
  kind,
  previous,
  children,
}: {
  children?: ReactNode
  name?: string
  kind: string
  previous: ReactNode
}) {
  const label = useId()
  return (
    <section className="current-node" aria-labelledby={label}>
      <div className="layer-label">
        <h2 id={label}>当前节点</h2>
        {previous}
      </div>
      {name && (
        <div className="node-identity">
          <span aria-hidden className="node-marker" />
          <NodeText key={name} text={name} as="strong" />
          <NodeType label={kind} />
        </div>
      )}
      {children}
    </section>
  )
}

export function NodeHeader({
  kind,
  previous,
  children,
}: {
  kind: string
  previous: ReactNode
  children?: ReactNode
}) {
  return (
    <header className="sheetbar">
      {previous}
      <span className="node-type">{kind}</span>
      {children}
    </header>
  )
}

function NodeText({
  as: Text,
  text,
  children,
}: {
  as: 'strong' | 'h2'
  text: string
  children?: ReactNode
}) {
  const title = useRef<HTMLHeadingElement>(null)
  const [expanded, setExpanded] = useState(false)
  const [overflow, setOverflow] = useState(false)
  useLayoutEffect(() => {
    const el = title.current
    if (!el || expanded) return
    const measure = () => setOverflow(el.scrollHeight > el.clientHeight + 1)
    measure()
    const resize = new ResizeObserver(measure)
    resize.observe(el)
    return () => resize.disconnect()
  }, [text, expanded])
  return (
    <div className="node-heading">
      <Text className="statement" dir="auto" data-expanded={expanded} ref={title}>
        {text}
      </Text>
      {overflow && (
        <Button
          variant="link"
          size="link"
          aria-expanded={expanded}
          onClick={() => setExpanded(!expanded)}
        >
          {expanded ? '收起全文' : '展开全文'}
        </Button>
      )}
      {children}
    </div>
  )
}

export function NodeLink({
  title,
  kind,
  detail,
  icon: Icon,
  onClick,
}: {
  icon?: Icon
  title: string
  kind?: string
  detail?: ReactNode
  onClick: () => void
}) {
  const descriptionId = useId()
  return (
    <Button
      className="linked"
      variant="item"
      onClick={onClick}
      title={kind ? `查看 ${title} 的详情` : title}
      aria-label={title}
      aria-describedby={kind || detail ? descriptionId : undefined}
    >
      {Icon && <Icon className="text-muted-foreground" aria-hidden />}
      <span className="item-label">
        <strong>{title}</strong>
        {detail && <small id={kind ? undefined : descriptionId}>{detail}</small>}
      </span>
      {kind && <NodeType id={descriptionId} label={kind} />}
    </Button>
  )
}

export function Attributes({ rows }: { rows: Attribute[] }) {
  return (
    <dl className="attributes">
      {rows.map(({ label, text }) => (
        <div key={label}>
          <dt>{label}</dt>
          <dd dir="auto">{text}</dd>
        </div>
      ))}
    </dl>
  )
}
