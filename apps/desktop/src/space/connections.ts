import type { GraphPoint, Id } from '../data/contracts'
import type { Scene } from './model'

export interface ConnectionGroup {
  predicate: string
  direction: 'incoming' | 'outgoing'
  rows: { memory: Id; point: GraphPoint }[]
}

export function groupsFor(id: Id, branch: Scene) {
  const points = new Map(branch.nodes.map((node) => [node.target.id, node]))
  const groups = new Map<string, ConnectionGroup>()
  const fields = new Set(branch.profile?.fields.map((field) => field.memory))
  for (const { source, target, memory, predicate } of branch.edges) {
    if (branch.profile?.id === id && fields.has(memory)) continue
    if (source !== id && target !== id) continue
    const outgoing = source === id
    const point = points.get(outgoing ? target : source)
    if (!point) continue
    const direction = outgoing ? 'outgoing' : 'incoming'
    const key = direction + ':' + predicate
    let group = groups.get(key)
    if (!group) {
      group = { predicate, direction, rows: [] }
      groups.set(key, group)
    }
    group.rows.push({ memory, point })
  }
  return Array.from(groups.values())
}
