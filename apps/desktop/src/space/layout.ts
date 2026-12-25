import { AntVDagreLayout } from '@antv/g6/esm/exports'
import type { GraphPoint, Id } from '../data/contracts'
import { nodeType, type Scene } from './model'

type Point = [number, number]
export type MapLayout = 'full' | 'compact' | 'stacked'
const capacity = 500
export const parallelGap = 38

function glyphWidth(c: string) {
  if (/[ilI.,:;! |']/u.test(c)) return 5
  if (/[MWmw]/u.test(c)) return 16
  if (/[a-z0-9]/u.test(c)) return 9
  return /[A-Z]/u.test(c) ? 12 : 16
}

// Reserve the same footprint for collision handling and the G6 key shape.
// Reserve a single row for the name and type. Give the name the whole
// row first if the pair does not fit, before wrapping a long name.
export function nodeBox(node: GraphPoint, scale = 1, compact = false) {
  const label = node.label.replace(/\s+/gu, ' ').trim()
  const text = Array.from(label, glyphWidth).reduce((a, b) => a + b, 0)
  const iconBox = Math.min(28, 16 * scale)
  const inset = 11
  const left = inset + iconBox + 6
  const limit = compact ? 192 : 240
  const category = nodeType(node).replace(/\s+/gu, ' ').trim()
  const typeWidth = Array.from(category).length * 12 + (compact ? 8 : 10)
  const content = left + text + 3 + inset
  const caption = scale <= 1.2 && content + typeWidth <= limit ? category : ''
  const reserve = caption ? typeWidth : 0
  const width = Math.min(limit, Math.max(compact ? 114 : 124, content + reserve + (scale - 1) * 48))
  const labelWidth = width - left - inset - reserve
  const lines = text > 120 && text * scale > labelWidth ? 2 : 1
  // Restore the larger reading size as labels lose space at overview zoom.
  const size = Math.round((scale > 1 ? 16 : 14) * scale)
  const fontSize =
    lines === 1 ? Math.min(size, Math.floor((16 * labelWidth) / Math.max(1, text))) : size
  const lineHeight = fontSize * 1.25
  const height = Math.max(compact ? 42 : 46, lines * lineHeight + 16)
  return {
    width,
    height,
    label,
    caption,
    labelWidth,
    lines,
    fontSize,
    lineHeight,
    left,
    iconBox,
    inset,
  }
}

// Keep Dagre's spacing, but try a second ordering for shared neighbors.
// Moving an entire equal-height slot never changes the size of a column.
function separateBranches(
  scene: Scene,
  positions: Map<Id, Point>,
  boxes: Map<Id, { height: number }>,
) {
  const edges = scene.edges.map(({ source, target }) =>
    positions.get(source)![0] < positions.get(target)![0] ? [source, target] : [target, source],
  )
  const x = (id: Id) => positions.get(id)![0]
  const y = (id: Id) => positions.get(id)![1]
  function crossings() {
    let count = 0
    for (const [a, b] of edges) {
      for (const [c, d] of edges) {
        if (x(a) === x(c) && x(b) === x(d) && y(a) < y(c) && y(b) > y(d)) count++
      }
    }
    return count
  }
  const initial = crossings()
  if (!initial) return
  const before = new Map(positions)
  const groups = new Map<string, Id[]>()
  for (const [id, box] of boxes) {
    const key = x(id) + ':' + box.height
    const group = groups.get(key) ?? []
    group.push(id)
    groups.set(key, group)
  }
  // Put shared dependencies between the projects that use them. A second
  // pass lets changes at one end propagate to the other end of a chain.
  for (let pass = 0; pass < 2; pass++) {
    for (const ids of groups.values()) {
      if (ids.length < 2) continue
      const center = new Map<Id, number>()
      for (const id of ids) {
        const neighbors = edges.flatMap(([a, b]) => (id === a ? [y(b)] : id === b ? [y(a)] : []))
        center.set(
          id,
          neighbors.length ? neighbors.reduce((a, b) => a + b, 0) / neighbors.length : y(id),
        )
      }
      const slots = ids.sort((a, b) => y(a) - y(b)).map((id) => positions.get(id)!)
      ids.sort((a, b) => center.get(a)! - center.get(b)!)
      ids.forEach((id, i) => positions.set(id, slots[i]))
    }
  }
  if (crossings() >= initial) before.forEach((point, id) => positions.set(id, point))
}

// Reuse G6's layered layout for both the overview and focused statements.
// Leave extra room between rows when G6 fans out several parallel edges.
async function arrange(scene: Scene, focus: Id | undefined, mode: MapLayout) {
  const compact = mode !== 'full'
  const boxes = new Map(scene.nodes.map((n) => [n.target.id, nodeBox(n, 1, compact)]))
  const pairs = new Set<string>()
  const edges = scene.edges.map(({ source, target }, index) => {
    const key = JSON.stringify([source, target].sort())
    if (pairs.has(key)) {
      boxes.get(source)!.height += parallelGap
      boxes.get(target)!.height += parallelGap
    }
    pairs.add(key)
    // Fold incoming neighbors onto the same side in very narrow panels.
    // This is layout only. Arrows always follow the original statement.
    return compact && target === focus
      ? { id: String(index), source: target, target: source }
      : { id: String(index), source, target }
  })
  const isolated = scene.edges.some((edge) => edge.memory === focus)
  const layout = new AntVDagreLayout({
    rankdir: 'LR',
    // Above a bottom sheet the limiting dimension is height. Spend the
    // available width on the labels, and keep neighboring rows closer.
    ranksep: mode === 'stacked' ? 90 : compact ? 52 : isolated ? 62 : 82,
    nodesep: mode === 'stacked' ? 9 : 22,
    nodeSize: (n) => {
      const { width, height } = boxes.get(String(n.id))!
      return [width, height]
    },
  })
  const points = new Map<Id, Point>()
  try {
    await layout.execute({ nodes: Array.from(boxes.keys(), (id) => ({ id })), edges })
    layout.forEachNode((n) => points.set(String(n.id), [n.x, n.y]))
    if (!focus) separateBranches(scene, points, boxes)
    return points
  } finally {
    layout.destroy()
  }
}

// Persist only manual drags. The overview and each focused node or
// statement have separate positions, scoped to this device and library.
export function layoutCache(library: Id) {
  const key = 'clumsies.graph.v2.' + library
  const saved = new Map<Id, Point>()
  try {
    const pairs: unknown = JSON.parse(localStorage.getItem(key) ?? '[]')
    if (Array.isArray(pairs)) {
      for (const pair of pairs.slice(-capacity)) {
        if (!Array.isArray(pair)) continue
        const [id, x, y] = pair
        if (typeof id === 'string' && valid(x) && valid(y)) saved.set(id, [x, y])
      }
    }
  } catch {
    /* The view can be rebuilt when local storage is disabled. */
  }
  function valid(n: unknown): n is number {
    return typeof n === 'number' && Number.isFinite(n) && Math.abs(n) < 1e6
  }
  let anchor: Id | undefined
  function keyFor(id: Id) {
    return JSON.stringify([anchor, id])
  }
  function put(id: Id, x: number, y: number) {
    if (!valid(x) || !valid(y)) return
    saved.delete(keyFor(id))
    saved.set(keyFor(id), [Math.round(x), Math.round(y)])
    if (saved.size > capacity) saved.delete(saved.keys().next().value!)
  }
  function persist() {
    try {
      localStorage.setItem(key, JSON.stringify([...saved].map(([id, [x, y]]) => [id, x, y])))
    } catch {
      /* Saving a layout is optional. */
    }
  }

  async function place(scene: Scene, focus?: Id, mode: MapLayout = 'full') {
    anchor = focus
    const positions = await arrange(scene, focus, mode)
    const [x, y] = positions.get(focus ?? '') ?? positions.values().next().value ?? [0, 0]
    for (const [id, [px, py]] of positions)
      positions.set(id, saved.get(keyFor(id)) ?? [px - x, py - y])
    return positions
  }
  return { place, put, persist }
}
