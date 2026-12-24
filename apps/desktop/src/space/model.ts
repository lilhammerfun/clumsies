import type {
  GraphEdge,
  GraphPoint,
  GraphSlice,
  GraphTarget,
  Id,
  Item,
  Subject,
} from '../data/contracts'
import { hostName, time, validity } from '../shared/format'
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
  const target = { kind: item.kind, id: item.id }
  const label = item.title || item.description
  if (item.kind === 'experience') return { target, label, category: item.topic }
  if (item.validity && item.validity !== 'active')
    return { target, label, category: validity[item.validity] }
  if (item.application?.status === 'unresolved')
    return { target, label, category: '适用项目待确认' }
  const relation = memoryKind(item.predicate)
  return { target, label, category: label.includes(relation) ? time(item.at) : relation }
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
    // A running older daemon can still return conversation previews and source links.
    const conversations = new Set(
      slice.nodes.filter((n) => n.target.kind === 'experience').map((n) => n.target.id),
    )
    const evidence = new Set(
      slice.edges
        .filter((e) => e.predicate === 'source' && conversations.has(e.target))
        .map((e) => e.source),
    )
    for (const node of slice.nodes) {
      if (node.target.kind === 'experience') continue
      if (
        node.target.kind === 'knowledge' &&
        (node.validity !== 'active' || evidence.has(node.target.id))
      )
        continue
      nodes.set(node.target.id, node)
    }
    for (const edge of slice.edges) edges.set(edgeId(edge), edge)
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

const pageSize = 6

// Start with the latest relationship, then fill the page with connected facts.
// Only the bounded overview needs ordering. An entity's neighbors already share it.
function together(groups: GraphEdge[][]) {
  const ordered: GraphEdge[][] = []
  const ids = new Set<Id>()
  while (groups.length) {
    if (ordered.length % pageSize === 0) ids.clear()
    const index = groups.findIndex((edges) =>
      edges.some((e) => ids.has(e.source) || ids.has(e.target)),
    )
    const [group] = groups.splice(Math.max(0, index), 1)
    ordered.push(group)
    for (const edge of group) {
      ids.add(edge.source)
      ids.add(edge.target)
    }
  }
  return ordered
}

// Keep each statement intact, including all participants and parallel edges.
// A node known solely by its own fields is also independently selectable.
export function graphPage(scene: Scene, requested: number, memory?: Id) {
  const byMemory = new Map<Id, GraphEdge[]>()
  const connected = new Set<Id>()
  for (const edge of scene.edges) {
    const group = byMemory.get(edge.memory) ?? []
    group.push(edge)
    byMemory.set(edge.memory, group)
    connected.add(edge.source)
    connected.add(edge.target)
  }
  const standalone = scene.nodes.filter((n) => !connected.has(n.target.id))
  const total = byMemory.size + standalone.length
  const count = Math.max(1, Math.ceil(total / pageSize))
  const groups = Array.from(byMemory.values())
  const ordered = count === 1 || scene.profile ? groups : together(groups)
  // An endpoint can put the same statement on a different page. Follow the
  // statement that was opened, even when an edit changes the sort order.
  const index = memory ? ordered.findIndex((edges) => edges[0].memory === memory) : -1
  const page = index >= 0 ? Math.floor(index / pageSize) : Math.min(requested, count - 1)
  const full = total >= (page + 1) * pageSize
  if (count === 1) return { scene, page, count, full }
  const start = page * pageSize
  const edges = ordered.slice(start, start + pageSize).flat()
  const ids = new Set(edges.flatMap((e) => [e.source, e.target]))
  standalone.forEach((n, index) => {
    if (Math.floor((byMemory.size + index) / pageSize) === page) ids.add(n.target.id)
  })
  const nodes = scene.nodes.filter((n) => ids.has(n.target.id))
  return { scene: { ...scene, nodes, edges }, page, count, full }
}

// A statement may contribute several edges. Keep the original order and read
// each record once, regardless of which endpoint the user selected.
export function nodeMemories(scene: Scene, node: Id, neighbor?: Id) {
  const ids = new Set<Id>()
  for (const edge of scene.edges) {
    if (edge.source !== node && edge.target !== node) continue
    if (neighbor && edge.source !== neighbor && edge.target !== neighbor) continue
    ids.add(edge.memory)
  }
  if (!ids.size && !neighbor && scene.profile?.id === node) {
    for (const field of scene.profile.fields) ids.add(field.memory)
  }
  return [...ids]
}

export function statementScene(scene: Scene, memory: Id): Scene {
  const edges = scene.edges.filter((edge) => edge.memory === memory)
  const ids = new Set(edges.flatMap(({ source, target }) => [source, target]))
  if (scene.profile?.fields.some((field) => field.memory === memory)) ids.add(scene.profile.id)
  const nodes = scene.nodes.filter((node) => ids.has(node.target.id) || node.target.id === memory)
  return { ...scene, nodes, edges }
}

export function focusElements(scene: Scene, selected: GraphTarget) {
  if (
    selected.kind === 'knowledge' &&
    scene.profile?.fields.some((f) => f.memory === selected.id)
  ) {
    return { primary: [scene.profile.id], related: new Set<string>() }
  }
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
