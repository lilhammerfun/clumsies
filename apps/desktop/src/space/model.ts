import type {
  GraphEdge,
  GraphPoint,
  GraphSlice,
  GraphTarget,
  Id,
  Item,
  Subject,
} from '../data/contracts'
import { hostName, titleKey, validity } from '../shared/format'
import { memoryKind, subjectKind } from '../shared/knowledge'

export interface Focus {
  target: GraphTarget
  label: string
  category: string
}

export function fromEntity(entity: Subject): Focus {
  return { target: { kind: 'entity', id: entity.id }, label: entity.name, category: entity.kind }
}
export function fromItem(item: Item): Focus {
  return {
    target: { kind: item.kind, id: item.id },
    label: item.title || item.description,
    category:
      item.kind === 'experience'
        ? item.topic
        : item.validity && item.validity !== 'active'
          ? validity[item.validity]
          : memoryKind(item.predicate),
  }
}
export function kindLabel(item: Focus) {
  if (item.target.kind === 'entity') return subjectKind(item.category)
  if (item.target.kind === 'experience') return hostName(item.category)
  return item.category
}

// A record's category holds its topic or host, not an entity type.
export function nodeType(point: GraphPoint) {
  if (point.target.kind === 'entity') return subjectKind(point.category)
  return point.target.kind === 'experience' ? '对话' : '记忆'
}

export function edgeId(e: GraphEdge) {
  return [e.memory, e.source, e.target, e.predicate].join(':')
}

export interface Scene {
  profile?: GraphSlice['profile']
  nodes: GraphPoint[]
  edges: GraphEdge[]
}

// Keep one visible copy of a relationship when overlapping neighborhoods
// arrive. No absent edge is inferred from shared labels or nearby positions.
export function mergeSlices(parts: GraphSlice[]): Scene {
  const nodes = new Map<Id, GraphPoint>()
  const edges = new Map<string, GraphEdge>()
  for (const slice of parts) {
    for (const node of slice.nodes) nodes.set(node.target.id, node)
    for (const edge of slice.edges) edges.set(edgeId(edge), edge)
  }
  for (const edge of edges.values()) {
    if (edge.predicate !== 'source') continue
    const fact = nodes.get(edge.source)
    const origin = nodes.get(edge.target)
    if (
      fact &&
      origin?.target.kind === 'experience' &&
      titleKey(fact.label) === titleKey(origin.label)
    ) {
      nodes.set(edge.target, { ...origin, label: hostName(origin.category) + ' 对话' })
    }
  }
  const profile = parts[0]?.profile
  const fields = new Map(
    parts.flatMap(({ profile: page }) =>
      page && page.id === profile?.id
        ? page.fields.map((field) => [field.memory, field] as const)
        : [],
    ),
  )
  return {
    ...(profile && { profile: { ...profile, fields: Array.from(fields.values()) } }),
    nodes: Array.from(nodes.values()),
    edges: Array.from(edges.values()).filter((e) => nodes.has(e.source) && nodes.has(e.target)),
  }
}

export interface Neighborhood {
  focus: GraphTarget
  offset: number
}
export function extend(current: Neighborhood[], focus: GraphTarget, offset = 0) {
  // The inspector can page through all relations for one entity. When
  // navigating away keep only the last two visited slices as context.
  const recent = current.filter((entry) => entry.focus.id !== focus.id).slice(-2)
  const earlier =
    focus.kind === 'entity' && offset > 0
      ? current.filter((entry) => entry.focus.id === focus.id && entry.offset < offset)
      : []
  return [...recent, ...earlier, { focus, offset }]
}

export function focusElements(scene: Scene, selected: GraphTarget) {
  // A source view can also represent a binary claim as a node. Center the
  // camera on the claim itself, never halfway to a distant source.
  const claim =
    selected.kind === 'knowledge' &&
    scene.edges.find(
      (e) => e.memory === selected.id && e.source !== selected.id && e.target !== selected.id,
    )
  if (claim) {
    return { primary: [edgeId(claim)], related: new Set([claim.source, claim.target]) }
  }
  const primary = scene.nodes.some((n) => n.target.id === selected.id) ? [selected.id] : []
  const related = new Set<string>()
  for (const edge of scene.edges) {
    if (edge.source !== selected.id && edge.target !== selected.id) continue
    related.add(edgeId(edge))
    related.add(edge.source === selected.id ? edge.target : edge.source)
  }
  return { primary, related }
}
