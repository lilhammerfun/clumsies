import { afterEach, expect, test } from 'vitest'
import type { GraphPoint } from '../data/contracts'
import { layoutCache } from './layout'
import type { Scene } from './model'
import { drawing, paint, palette } from './visuals'

const node = (id: string, category = 'project'): GraphPoint => ({
  target: { id, kind: 'entity' },
  label: id,
  category,
  validity: null,
})
const scene: Scene = {
  nodes: [node('甲'), node('乙', 'person'), node('丙', 'technology'), node('丁')],
  edges: [
    { source: '乙', predicate: 'maintains', target: '甲', memory: '1' },
    { source: '甲', predicate: 'uses', target: '丙', memory: '2' },
    { source: '甲', predicate: 'stopped_using', target: '丙', memory: '3' },
    { source: '甲', predicate: 'depends_on', target: '丁', memory: '4' },
  ],
}

afterEach(() => localStorage.clear())

test('objects keep one style across categories and degrees, and verbs retain their direction', async () => {
  const positions = await layoutCache('visuals').place(scene, '甲')
  const colors = palette()
  const graph = drawing(scene, positions, colors, 1)
  const styles = paint(colors)
  expect(styles.node).toMatchObject({ type: 'memory-node', style: { labelPlacement: 'center' } })
  expect(styles.edge).toMatchObject({
    style: { endArrow: true },
    state: { adjacent: { label: true, endArrow: true } },
  })
  const shapes = graph.nodes!.map(({ style }) => ({
    size: style!.size,
    outline: style!.d,
    fill: style!.fill,
    halo: style!.halo,
    font: style!.labelFontSize,
  }))
  expect(shapes[0].outline).toMatch(/ c .* a .* c /)
  for (const shape of shapes) expect(shape).toEqual(shapes[0])
  expect(graph.edges!.map((e) => [e.source, e.style!.labelText, e.target])).toEqual([
    ['乙', '维护', '甲'],
    ['甲', '使用', '丙'],
    ['甲', '不再使用', '丙'],
    ['甲', '依赖', '丁'],
  ])
  expect(new Set(graph.edges!.map((e) => e.id)).size).toBe(4)
})

test('one hop places subjects on the left and objects on the right, with room for parallel edges', async () => {
  const positions = await layoutCache('visuals').place(scene, '甲')
  const [x] = positions.get('甲')!
  expect(positions.get('乙')![0]).toBeLessThan(x)
  expect(positions.get('丙')![0]).toBeGreaterThan(x)
  expect(positions.get('丁')![0]).toBeGreaterThan(x)
  const gap = positions.get('丁')![1] - positions.get('丙')![1]
  const single = await layoutCache('visuals').place(
    { ...scene, edges: scene.edges.filter((e) => e.memory !== '3') },
    '甲',
  )
  expect(gap).toBeGreaterThan(single.get('丁')![1] - single.get('丙')![1])
})

test('dragging a neighbor survives re-opening its focus without re-arranging the overview', async () => {
  const cache = layoutCache('visuals')
  const first = (await cache.place(scene)).get('乙')
  await cache.place(scene, '甲')
  cache.put('乙', -720, 180)
  cache.persist()
  const restored = layoutCache('visuals')
  expect((await restored.place(scene, '甲')).get('乙')).toEqual([-720, 180])
  expect((await restored.place(scene)).get('乙')).toEqual(first)
})

test('opening a binary edge starts left to right even if an endpoint was dragged in the overview', async () => {
  const cache = layoutCache('visuals')
  const edge = scene.edges[0]
  const pair = { nodes: scene.nodes.slice(0, 2), edges: [edge] }
  await cache.place(scene)
  cache.put(edge.source, 700, -500)
  const focus = await cache.place(pair, edge.memory)
  const [x, y] = focus.get(edge.source)!
  const [tx, ty] = focus.get(edge.target)!
  expect(x).toBeLessThan(tx)
  expect(y).toBe(ty)
  cache.put(edge.source, -200, 35)
  expect((await cache.place(pair, edge.memory)).get(edge.source)).toEqual([-200, 35])
  expect((await cache.place(scene)).get(edge.source)).toEqual([700, -500])
})
