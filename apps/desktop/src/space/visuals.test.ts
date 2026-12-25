import { getSvgPath } from 'figma-squircle'
import { afterEach, expect, test } from 'vitest'
import type { GraphPoint } from '../data/contracts'
import { layoutCache } from './layout'
import { edgeId, type Scene } from './model'
import { drawing, emphasis, paint, palette, pulseTarget } from './visuals'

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

test('the same pair moves emphasis from its subject to the verb when isolated', async () => {
  const edge = scene.edges[0]
  const pair = { nodes: scene.nodes.slice(0, 2), edges: [edge] }
  const linked = emphasis(pair, pair.nodes[0].target, edge.memory)
  const isolated = emphasis(pair, { kind: 'knowledge', id: edge.memory })
  expect(linked.states[edge.target]).toEqual(['selected'])
  expect(linked.states[edgeId(edge)]).toEqual(['selected'])
  expect(isolated.states[edgeId(edge)]).toEqual(['isolated'])
  for (const id of [edge.source, edge.target]) expect(isolated.states[id]).toEqual(['endpoint'])
  const layout = layoutCache('pair')
  const distance = async (focus: string) => {
    const points = await layout.place(pair, focus)
    return points.get(edge.target)![0] - points.get(edge.source)![0]
  }
  expect(await distance(edge.memory)).toBeLessThan(await distance(edge.target))
})

test('hover follows the pointer and leaves the node icon and active outline intact', () => {
  const theme = {
    ...palette(),
    paper: '#f2f2f2',
    surface: '#191919',
    hover: '#303030',
  }
  const { node, edge } = paint(theme, false)
  expect(node?.state?.hot).toEqual({ fill: theme.hover, labelFill: theme.paper })
  expect(edge?.state?.hot).toEqual({
    label: true,
    labelBackgroundFill: theme.hover,
    labelFill: theme.paper,
  })
  expect(node?.state?.preview).not.toHaveProperty('fill')
  expect(edge?.state?.preview).not.toHaveProperty('labelBackgroundFill')
  expect(edge?.state?.isolated).toMatchObject({
    labelBackgroundFill: theme.paper,
    labelFill: theme.surface,
  })
  expect(edge?.state?.selected).toMatchObject({ labelBackgroundFill: theme.surface })
})

test('SVG targets follow the actual path and match the Canvas hit width after zooming', async () => {
  const positions = await layoutCache('hit-areas').place(scene, '甲')
  const theme = palette()
  for (const level of [1, 0.64]) {
    const canvas = drawing(scene, positions, theme, level).edges!
    const svg = drawing(scene, positions, theme, level, { renderer: 'svg' }).edges!
    for (const [index, edge] of svg.entries()) {
      const style = canvas[index].style!
      expect(style).not.toHaveProperty('halo')
      expect(edge.style).not.toHaveProperty('increasedLineWidthForHitTesting')
      expect(edge.style).toMatchObject({
        halo: true,
        haloStroke: 'transparent',
        haloPointerEvents: 'stroke',
        haloLineWidth: Number(style.lineWidth) + Number(style.increasedLineWidthForHitTesting),
      })
    }
  }
})

test('review highlights only the chosen parallel edge and keeps the same entity and camera targets', () => {
  const focus = scene.nodes[0].target
  const normal = emphasis(scene, focus)
  const reviewed = emphasis(scene, focus, '2')
  const other = emphasis(scene, focus, '3')
  expect(reviewed.matches).toEqual(normal.matches)
  expect(other.matches).toEqual(normal.matches)
  expect(reviewed.states['甲']).toEqual(['selected'])
  expect(reviewed.states['丙']).toEqual(['reviewing'])
  expect(reviewed.states['乙']).toEqual(['dimmed'])
  expect(reviewed.states[edgeId(scene.edges[1])]).toEqual(['selected'])
  expect(reviewed.states[edgeId(scene.edges[2])]).toEqual(['dimmed'])
  expect(other.states[edgeId(scene.edges[1])]).toEqual(['dimmed'])
  expect(other.states[edgeId(scene.edges[2])]).toEqual(['selected'])
  expect(normal.states['丙']).toEqual(['adjacent'])
  expect(normal.states[edgeId(scene.edges[1])]).toEqual(['adjacent'])
})

test('review follows all participants of a multi-party statement, including incoming links', () => {
  const statement = { ...node('m'), target: { id: 'm', kind: 'knowledge' as const } }
  const graph = {
    nodes: [...scene.nodes, statement],
    edges: [
      { source: '甲', target: 'm', predicate: 'uses', memory: 'm' },
      { source: 'm', target: '丙', predicate: 'object', memory: 'm' },
    ],
  }
  const { states } = emphasis(graph, scene.nodes[2].target, 'm')
  expect(states['丙']).toEqual(['selected'])
  expect(states.m).toEqual(['reviewing'])
  expect(states['甲']).toEqual(['reviewing'])
  for (const link of graph.edges) expect(states[edgeId(link)]).toEqual(['selected'])
  const isolated = emphasis(graph, statement.target)
  expect(isolated.states.m).toEqual(['statement'])
  expect(pulseTarget(graph, statement.target, isolated.states)).toBeUndefined()
  for (const link of graph.edges) expect(isolated.states[edgeId(link)]).toEqual(['isolated'])
})

test('review cannot override knowledge focus, unrelated entities, or a missing statement', () => {
  const focus = scene.nodes[1].target
  const memory = { kind: 'knowledge', id: '2' } as const
  expect(emphasis(scene, memory, '1')).toEqual(emphasis(scene, memory))
  expect(emphasis(scene, focus, '2')).toEqual(emphasis(scene, focus))
  expect(emphasis(scene, focus, 'missing')).toEqual(emphasis(scene, focus))
  expect(emphasis(scene, undefined, '2')).toEqual(emphasis(scene))
})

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
  expect(graph.edges!.map((e) => e.type)).toEqual([
    'relationship',
    'quadratic',
    'quadratic',
    'relationship',
  ])
  expect(graph.edges![1].style!.curveOffset).toBe(-Number(graph.edges![2].style!.curveOffset))
  expect(graph.edges![1].style!.curveOffset).not.toBe(0)
  expect(new Set(graph.nodes!.map((n) => n.style!.iconGlyph)).size).toBe(3)
  expect(graph.nodes!.map((n) => n.style!.iconCaption)).toEqual(['项目', '人物', '技术', '项目'])
})

function nodeStyle(point: GraphPoint, compact: boolean, level = 1, colors = palette()) {
  const graph = { nodes: [point], edges: [] }
  const positions = new Map<string, [number, number]>([[point.target.id, [0, 0]]])
  return drawing(graph, positions, colors, level, { compact }).nodes![0].style!
}

test('a bare glyph leaves the node as the only smooth outline', () => {
  const theme = palette()
  expect(theme.nodeSpan).toBe(16)
  for (const colors of [theme, { ...theme, nodeSpan: 100 }]) {
    const style = nodeStyle(node('Clumsies'), true, 1, colors)
    const [width, height] = style.size as [number, number]
    expect(style).not.toHaveProperty('iconOutline')
    expect(style.iconBox).toBeGreaterThan(0)
    expect(style.iconGlyph).toMatch(/^M/)
    expect(style.d).toBe(
      getSvgPath({
        width,
        height,
        cornerRadius: Math.min(colors.nodeSpan, width / 2, height / 2) / (1 + colors.smoothing),
        cornerSmoothing: colors.smoothing,
      }),
    )
  }
})

test.each([false, true])(
  'the type fits beside the name without using a second row (compact %s)',
  (compact) => {
    for (const point of [node('Clumsies'), node('甲')]) {
      const style = nodeStyle(point, compact)
      const [width] = style.size as [number, number]
      const nameEnd = Number(style.labelOffsetX) + Number(style.labelMaxWidth)
      const contentEnd = width / 2 - Number(style.iconInset)
      expect(style).toMatchObject({
        labelText: point.label,
        labelMaxLines: 1,
        labelOffsetY: 0,
        iconCaption: '项目',
      })
      expect(contentEnd - nameEnd).toBeGreaterThanOrEqual(8 + 2 * 12)
    }
  },
)

test.each([false, true])(
  'a long name, long type or distant zoom leaves the row to the name (compact %s)',
  (compact) => {
    for (const [point, level] of [
      [node('跨平台桌面客户端的本地记忆管理和搜索工作区'), 1],
      [node('甲', '需要多个平台共同维护的软件开发项目'), 1],
      [node('Clumsies'), 0.64],
    ] as const) {
      const style = nodeStyle(point, compact, level)
      expect(style).toMatchObject({ iconCaption: '', labelText: point.label, labelOffsetY: 0 })
      expect(style.iconGlyph).toMatch(/^M/)
    }
  },
)

test('shared technology sits between the projects’ own tools without crossing their edges', async () => {
  const graph = {
    nodes: ['a', 'b', 'one', 'two', 'shared', 'three', 'four'].map((id) => node(id)),
    edges: [
      ['a', 'one'],
      ['a', 'two'],
      ['a', 'shared'],
      ['a', 'three'],
      ['b', 'shared'],
      ['b', 'four'],
    ].map(([source, target], i) => ({ source, target, memory: String(i), predicate: 'uses' })),
  }
  const points = await layoutCache('overview').place(graph)
  const y = (id: string) => points.get(id)![1]
  for (const id of ['one', 'two', 'three']) {
    expect((y(id) - y('shared')) * (y('four') - y('shared'))).toBeLessThan(0)
  }
})

test('compact mode folds the incoming column without reversing any relationship', async () => {
  const cache = layoutCache('small')
  const small = await cache.place(scene, '甲', 'compact')
  expect(small.get('乙')![0]).toBeGreaterThan(small.get('甲')![0])
  const graph = drawing(scene, small, palette(), 1, { compact: true })
  expect(graph.edges![0]).toMatchObject({
    source: '乙',
    target: '甲',
    style: { labelText: '维护' },
  })
  expect(graph.nodes!.every((n) => n.style!.iconGlyph)).toBe(true)
  expect(graph.nodes!.map((n) => n.style!.iconCaption)).toEqual(['项目', '人物', '技术', '项目'])
  const full = await cache.place(scene, '甲')
  expect(full.get('乙')![0]).toBeLessThan(full.get('甲')![0])
})

test('five neighbors fit above a bottom sheet with space for labels between columns', async () => {
  const neighbors = ['React', 'Tauri', 'Rust', 'HawDB', 'Lin']
  const graph = {
    nodes: ['Clumsies', ...neighbors].map((id) => node(id)),
    edges: neighbors.map((target) => ({
      source: 'Clumsies',
      target,
      memory: target,
      predicate: 'uses',
    })),
  }
  const points = await layoutCache('sheet').place(graph, 'Clumsies', 'stacked')
  const positions = neighbors.map((id) => points.get(id)!).sort((a, b) => a[1] - b[1])
  expect(positions[0][0]).toBeGreaterThan(270)
  expect(positions[4][1] - positions[0][1]).toBeLessThan(280)
  for (let i = 1; i < positions.length; i++)
    expect(positions[i][1] - positions[i - 1][1]).toBeGreaterThanOrEqual(60)
})

test('the same name only gets a technology symbol when it represents a technology', async () => {
  const graph = {
    nodes: [node('React'), { ...node('framework', 'technology'), label: 'React' }],
    edges: [],
  }
  const points = await layoutCache('types').place(graph)
  const view = drawing(graph, points, palette(), 1)
  const [project, technology] = view.nodes!
  expect(project.style!.iconGlyph).not.toEqual(technology.style!.iconGlyph)
  expect(technology.style!.iconGlyph).toMatch(/^M/)
  const zoomed = drawing(graph, points, palette(), 0.64)
  expect(zoomed.nodes![0].style!.iconCaption).toBe('')
  expect(zoomed.nodes![0].style!.labelText).toBe('React')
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

test('a gesture illuminates only its own visible target and skips negative links', () => {
  const focus = scene.nodes[0].target
  const { states } = emphasis(scene, focus, '2')
  expect(pulseTarget(scene, focus, states)).toBeUndefined()
  expect(pulseTarget(scene, { kind: 'knowledge', id: '2' }, states)).toBe(edgeId(scene.edges[1]))
  expect(pulseTarget(scene, { kind: 'knowledge', id: '4' }, states)).toBeUndefined()
  const negative = { kind: 'knowledge', id: '3' } as const
  expect(pulseTarget(scene, negative, emphasis(scene, negative).states)).toBeUndefined()
})

test('dense overviews defer verb labels until zoom or interaction', () => {
  const points = new Map<string, [number, number]>(
    scene.nodes.map((n, i) => [n.target.id, [i * 120, 0]]),
  )
  const dense = {
    ...scene,
    edges: [...scene.edges, ...scene.edges.map((e) => ({ ...e, memory: e.memory + 'b' }))],
  }
  const theme = palette()
  expect(drawing(dense, points, theme, 0.64).edges![0].style!.label).toBe(false)
  expect(drawing(dense, points, theme, 1).edges![0].style!.label).toBe(true)
  expect(drawing(scene, points, theme, 0.64).edges![0].style!.label).toBe(true)
  for (const name of ['hot', 'selected', 'isolated']) {
    expect(paint(theme).edge?.state?.[name]).toMatchObject({ label: true })
  }
})
