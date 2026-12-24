import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import type { GraphPoint } from '../data/contracts'
import type { Attribute } from './presentation'
import { Button } from '@/components/ui/button'
import { NodeType } from '../shared/NodeType'
import { nodeType } from '../space/model'

export function CurrentNode({ point }: { point: GraphPoint }) {
  return (
    <section className="node-identity" aria-label="当前节点">
      <NodeText key={point.target.id} text={point.label} as="strong" />
      <NodeType label={nodeType(point)} />
    </section>
  )
}

export function NodeText({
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
