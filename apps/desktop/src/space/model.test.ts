import { afterEach, expect, test } from 'vitest'
import type { GraphEdge, GraphPoint, GraphSlice, GraphTarget } from '../data/contracts'
import { groupsFor } from './connections'
import { layoutCache } from './layout'
import { edgeId, extend, focusElements, mergeSlices } from './model'
import { drawing, palette, selectionZoom, zoomLevel } from './visuals'

const entity = (id: string, label: string, category = 'person'): GraphPoint => ({
  target: { kind: 'entity', id },
  label,
  category,
  validity: null,
})
const owner = entity('p', '林然')
const project = entity('x', '星河', 'project')
const tech = entity('t', 'Tauri', 'technology')
const db = entity('db', 'HawDB', 'technology')
const fact: GraphEdge = { source: 'p', target: 'x', predicate: 'maintains', memory: 'a' }
const uses: GraphEdge = { source: 'x', target: 't', predicate: 'uses', memory: 'b' }
const another: GraphEdge = { source: 'x', target: 'db', predicate: 'uses', memory: 'c' }
const overview: GraphSlice = { nodes: [owner, project, tech], edges: [fact, uses], next: null }
const more: GraphSlice = { nodes: [project, tech, db], edges: [uses, another], next: null }

test('node fields are paged once per source and never inherited from another focus', () => {
  const label = { kind: 'label', value: '桌面框架', memory: 'one' } as const
  const alias = { kind: 'alias', value: '小星', memory: 'two' } as const
  const state = {
    first_observed_at: 10,
    last_observed_at: 20,
    last_recalled_at: null,
    observations: 2,
    strength: 0.9,
    half_life_days: 5,
    salience: 0.4,
  }
  const scene = mergeSlices([
    { ...overview, profile: { id: 'tech', fields: [label], state } },
    { ...more, profile: { id: 'tech', fields: [label, alias], state: null } },
    { ...more, profile: { id: 'project', fields: [{ ...alias, memory: 'other' }], state: null } },
  ])
  expect(scene.profile).toEqual({ id: 'tech', fields: [label, alias], state })
})

afterEach(() => localStorage.clear())

test('overlapping pages share identities without collapsing parallel relationships or names', () => {
  const coworker = entity('p2', '林然')
  const owns = { ...fact, memory: 'd', predicate: 'develops' }
  const orphan = { ...fact, memory: 'e', target: 'gone' }
  const scene = mergeSlices([
    overview,
    more,
    { nodes: [coworker], edges: [owns, orphan], next: null },
  ])
  expect(scene.nodes).toHaveLength(5)
  expect(scene.edges).toEqual([fact, uses, another, owns])
  expect(edgeId(owns)).not.toBe(edgeId(fact))
  expect(groupsFor('p2', scene)).toEqual([])
})

test('the panel groups relations by direction and retains each original statement id', () => {
  const scene = mergeSlices([overview, more])
  expect(groupsFor('x', scene)).toEqual([
    { predicate: 'maintains', direction: 'incoming', rows: [{ memory: 'a', point: owner }] },
    {
      predicate: 'uses',
      direction: 'outgoing',
      rows: [
        { memory: 'b', point: tech },
        { memory: 'c', point: db },
      ],
    },
  ])
  expect(groupsFor('p', scene)).toEqual([
    { predicate: 'maintains', direction: 'outgoing', rows: [{ memory: 'a', point: project }] },
  ])
  expect(groupsFor('t', scene)).toEqual([
    { predicate: 'uses', direction: 'incoming', rows: [{ memory: 'b', point: project }] },
  ])
  const link = focusElements(scene, { kind: 'knowledge', id: 'b' })
  expect(link.primary).toEqual([edgeId(uses)])
  expect(link.related).toEqual(new Set(['x', 't']))
  const point = focusElements(scene, owner.target)
  expect(point.related).toEqual(new Set([edgeId(fact), 'x']))
})

test('node types do not split a relation, and reversing the edge keeps its own direction', () => {
  const film = entity('film', '星河', '电影')
  const scene = {
    nodes: [owner, project, film],
    edges: [
      { source: 'p', target: 'x', predicate: '提到', memory: 'a' },
      { source: 'p', target: 'film', predicate: '提到', memory: 'a' },
      { source: 'film', target: 'p', predicate: '提到', memory: 'b' },
    ],
  }
  expect(groupsFor('p', scene)).toEqual([
    {
      predicate: '提到',
      direction: 'outgoing',
      rows: [
        { memory: 'a', point: project },
        { memory: 'a', point: film },
      ],
    },
    { predicate: '提到', direction: 'incoming', rows: [{ memory: 'b', point: film }] },
  ])
})

test('a one-line source stays distinct and never pulls the camera off the selected claim', () => {
  const node: GraphPoint = {
    target: { kind: 'knowledge', id: fact.memory },
    category: '事实与关系',
    label: '林然维护星河',
    validity: 'active',
  }
  const origin: GraphPoint = {
    target: { kind: 'experience', id: 'source' },
    category: 'codex',
    label: '林然维护星河。',
    validity: null,
  }
  const link = { source: fact.memory, target: 'source', memory: fact.memory, predicate: 'source' }
  const branch = { nodes: [node, origin], edges: [link], next: null }
  const scene = mergeSlices([overview, branch])
  expect(scene.nodes.find((n) => n.target.id === 'source')?.label).toBe('Codex 对话')
  expect(origin.label).toBe('林然维护星河。')
  expect(focusElements(scene, node.target).primary).toEqual([edgeId(fact)])
  expect(focusElements(branch, node.target)).toEqual({
    primary: [fact.memory],
    related: new Set([edgeId(link), 'source']),
  })
})

test('opening a different node releases earlier pages and revisiting never duplicates a query key', () => {
  const focus: GraphTarget = project.target
  const pages = [0, 24, 48, 72, 96].reduce<ReturnType<typeof extend>>(
    (a, offset) => extend(a, focus, offset),
    [],
  )
  expect(pages).toHaveLength(5)
  const next = extend(pages, owner.target)
  expect(next).toHaveLength(3)
  const revisited = extend(next, focus)
  expect(revisited).toEqual([
    { focus: owner.target, offset: 0 },
    { focus, offset: 0 },
  ])
})

test('expansion keeps existing coordinates and a drag survives a fresh mount only in its own library', () => {
  const first = layoutCache('alpha')
  const before = first.place(overview).get('p')
  first.put('x', 1100.13, -500.78)
  first.persist()
  const restored = layoutCache('alpha')
  const extended = restored.place(mergeSlices([overview, more]))
  expect(extended.get('p')).toEqual(before)
  expect(extended.get('x')).toEqual([1100, -501])
  expect(extended.get('db')?.every(Number.isFinite)).toBe(true)
  const cache = localStorage.getItem(localStorage.key(0)!)!
  expect(cache).not.toMatch(/林然|星河|Tauri|HawDB|maintains|uses/)
  expect(layoutCache('beta').place(overview).get('x')).not.toEqual([1100, -501])
})

test('corrupt coordinates cannot break a drawing and local history stays bounded', () => {
  localStorage.setItem('clumsies.graph.v1.alpha', '[["p",0,99999999],["x",null],false]')
  const cache = layoutCache('alpha')
  expect(cache.place(overview).get('p')?.[1]).not.toBe(99999999)
  for (let i = 0; i < 600; i++) cache.put('node-' + i, i, -i)
  cache.persist()
  expect(JSON.parse(localStorage.getItem('clumsies.graph.v1.alpha')!)).toHaveLength(500)
})

test('selection zoom fits both sides of the selected node to the canvas dimensions', () => {
  const bounds = (x: number, y: number): Parameters<typeof selectionZoom>[2] => ({
    center: [x, y, 0],
    halfExtents: [22, 18, 0],
  })
  const viewport = { clientWidth: 645, clientHeight: 809 }
  const current = bounds(100, 200)
  const neighbors = [bounds(-218, 230), bounds(477, 349)]
  const scale = selectionZoom(viewport, 1, current, neighbors)
  expect(scale * (377 + 22)).toBeLessThan(viewport.clientWidth / 2)
  expect(selectionZoom({ ...viewport, clientWidth: 1000 }, 1, current, neighbors)).toBe(1)
  expect(selectionZoom(viewport, 1, current, [bounds(100, -325)]) * (525 + 18)).toBeLessThan(
    viewport.clientHeight / 2,
  )
  expect(selectionZoom(viewport, 1, current, [bounds(10000, 0)])).toBe(0.45)
})

test('zooming out keeps labels readable and a dense group does not repeat a verb on every edge', () => {
  const apps = Array.from({ length: 12 }, (_, i) => entity('t' + i, '工具' + i, 'technology'))
  const scene = {
    nodes: [project, ...apps],
    edges: apps.map((n, i) => ({ ...uses, memory: 'm' + i, target: n.target.id })),
  }
  const positions = layoutCache('main').place(scene)
  const normal = drawing(scene, positions, palette(), zoomLevel(1))
  const out = drawing(scene, positions, palette(), zoomLevel(0.5))
  expect(normal.edges?.every((e) => e.style?.label === false)).toBe(true)
  expect(out.nodes![0].style!.label).toBe(true)
  expect(Number(out.nodes![0].style!.labelFontSize) * 0.5).toBeGreaterThan(15)
})
