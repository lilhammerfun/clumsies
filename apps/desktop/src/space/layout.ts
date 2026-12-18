import {
  forceCollide,
  forceLink,
  forceManyBody,
  forceSimulation,
  forceX,
  forceY,
  type SimulationNodeDatum,
} from 'd3-force'
import type { Id } from '../data/contracts'
import type { Scene } from './model'

type Point = [number, number]
interface Particle extends SimulationNodeDatum {
  id: Id
  radius: number
}
const capacity = 500

// Coordinates are local to this device and library. Do not store search
// terms, labels, relationships, article content or the user's viewport.
export function layoutCache(library: Id) {
  const key = 'clumsies.graph.v1.' + library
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
  function put(id: Id, x: number, y: number) {
    if (!valid(x) || !valid(y)) return
    saved.delete(id)
    saved.set(id, [Math.round(x), Math.round(y)])
    if (saved.size > capacity) saved.delete(saved.keys().next().value!)
  }
  function persist() {
    try {
      localStorage.setItem(key, JSON.stringify([...saved].map(([id, [x, y]]) => [id, x, y])))
    } catch {
      /* Saving a layout is optional. */
    }
  }

  function place(scene: Scene) {
    const particles: Particle[] = scene.nodes.map(({ label, target }) => {
      const location = saved.get(target.id)
      const radius = Math.min(114, 52 + Array.from(label).length * 3.7)
      return { id: target.id, radius, fx: location?.[0], fy: location?.[1] }
    })
    if (particles.some((n) => n.fx == null)) {
      // Use the same D3 solver as G6's force layout. Run a finite number
      // of ticks before drawing, with all previously seen nodes pinned.
      const links = scene.edges.map(({ source, target }) => ({ source, target }))
      const attraction = forceLink<Particle, (typeof links)[number]>(links).id((n) => n.id)
      const simulation = forceSimulation(particles)
        .stop()
        .force('link', attraction.distance(46))
        .force('charge', forceManyBody().strength(-1700))
        .force('x', forceX(0).strength(0.027))
        .force('y', forceY(0).strength(0.078))
      // Establish connected groups before spacing their labels.
      simulation.tick(45)
      attraction.distance(172)
      simulation
        .force('collision', forceCollide<Particle>((n) => n.radius).iterations(2))
        .alpha(0.67)
        .tick(112)
      for (const p of particles) put(p.id, p.x!, p.y!)
      persist()
    }
    return saved
  }
  return { place, put, persist }
}
