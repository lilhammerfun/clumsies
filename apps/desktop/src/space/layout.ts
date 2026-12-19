import { AntVDagreLayout } from '@antv/g6/esm/exports'
import type { Id } from '../data/contracts'
import type { Scene } from './model'

type Point = [number, number]
const capacity = 500
export const parallelGap = 44

// Reserve the same footprint for collision handling and the G6 key shape.
// Long names wrap within two lines. The full name remains in the inspector.
export function nodeBox(label: string, scale = 1) {
  const text = Array.from(label, (c) =>
    /[ilI.,:;! |']/u.test(c) ? 5 : /[a-z0-9]/u.test(c) ? 9 : /[A-Z]/u.test(c) ? 12 : 16,
  ).reduce<number>((a, b) => a + b, 0)
  // At smaller zooms wrap the text instead of growing the node over its
  // connecting verb. Keep the same maximum of two lines at every scale.
  const base = Math.max(76, text + 34)
  const width = Math.min(204, base * scale, base + 32)
  const lines = text * scale > width - 18 ? 2 : 1
  return { width, height: 20 + lines * 20 * scale }
}

// Reuse G6's layered layout for both the overview and focused statements.
// Leave extra room between rows when G6 fans out several parallel edges.
async function arrange(scene: Scene) {
  const boxes = new Map(scene.nodes.map((n) => [n.target.id, nodeBox(n.label)]))
  const pairs = new Set<string>()
  const edges = scene.edges.map(({ source, target }, index) => {
    const key = JSON.stringify([source, target].sort())
    if (pairs.has(key)) {
      boxes.get(source)!.height += parallelGap
      boxes.get(target)!.height += parallelGap
    }
    pairs.add(key)
    return { id: String(index), source, target }
  })
  const layout = new AntVDagreLayout({
    rankdir: 'LR',
    ranksep: 62,
    nodesep: 21,
    nodeSize: (n) => {
      const { width, height } = boxes.get(String(n.id))!
      return [width, height]
    },
  })
  const points = new Map<Id, Point>()
  try {
    await layout.execute({ nodes: Array.from(boxes.keys(), (id) => ({ id })), edges })
    layout.forEachNode((n) => points.set(String(n.id), [n.x, n.y]))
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

  async function place(scene: Scene, focus?: Id) {
    anchor = focus
    const positions = await arrange(scene)
    const [x, y] = positions.get(focus ?? '') ?? positions.values().next().value ?? [0, 0]
    for (const [id, [px, py]] of positions)
      positions.set(id, saved.get(keyFor(id)) ?? [px - x, py - y])
    return positions
  }
  return { place, put, persist }
}
