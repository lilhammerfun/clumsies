import userEvent from '@testing-library/user-event'
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type {
  Detail,
  GraphSlice,
  GraphTarget,
  Item,
  Library,
  Status,
  Validity,
} from './data/contracts'
import type { MapActions } from './space/runtime'
import { Personal } from './data/library'
import { Workspace } from './Workspace'

const fake = vi.hoisted(() => ({
  request: vi.fn(),
  draw: vi.fn(),
  destroy: vi.fn(),
  actions: undefined as MapActions | undefined,
}))

vi.mock('./data/desktop', async (original) => ({
  ...(await original<Record<string, unknown>>()),
  desktop: () => ({ request: fake.request }),
}))
vi.mock('./space/runtime', () => ({
  mountMap: (_host: HTMLElement, _account: string, actions: MapActions) => {
    fake.actions = actions
    return { draw: fake.draw, destroy: fake.destroy }
  },
}))

const orion = { kind: 'entity', id: 'project' } as const
const page: GraphSlice = {
  nodes: [
    { target: orion, category: 'project', label: '星河', validity: null },
    {
      target: { kind: 'entity', id: 'tech' },
      category: 'technology',
      label: 'Tauri',
      validity: null,
    },
  ],
  edges: [{ source: 'project', target: 'tech', predicate: 'uses', memory: 'fact' }],
  next: null,
}
function memoryRow(id: string, description: string): Item {
  return {
    id,
    version: '1',
    kind: 'knowledge',
    at: 1,
    title: '技术栈',
    description,
    topic: '开发',
    previous: null,
    scope: '相关实体',
    only_here: false,
    protected: false,
    origin: 'explicit',
    support: 1,
    validity: 'active',
  }
}
const statement = '星河使用 Tauri'

async function selectNode(target: GraphTarget) {
  act(() => fake.actions!.select(target))
  await waitFor(() => expect(fake.draw.mock.lastCall?.[0].focus).toEqual(target))
}

function requestedDetails() {
  return fake.request.mock.calls.filter(([op]) => op === 'detail').map(([, input]) => input.id)
}

function expectNoModeControls() {
  const canvas = within(screen.getByRole('region', { name: '记忆空间' }))
  expect(canvas.queryByRole('group', { name: '图谱模式' })).toBeNull()
  expect(canvas.queryAllByRole('button', { name: /^(关联图|单条记忆)$/ })).toHaveLength(0)
  expect(
    canvas.queryByText(/点节点展开关联|点连线或相邻节点核对记忆|点连线核对单条记忆/),
  ).toBeNull()
}

async function graphKey(user: ReturnType<typeof userEvent.setup>, key: 'Enter' | 'Escape') {
  const map = screen.getByRole('img', { name: '记忆关系图' })
  map.focus()
  expect(document.activeElement).toBe(map)
  await user.keyboard('{' + key + '}')
}

function memoryStep(name: '上一条记忆' | '下一条记忆') {
  return within(screen.getByRole('region', { name: '记忆空间' })).getByRole('button', { name })
}

async function expectCurrentMemory(text: string) {
  const panel = within(screen.getByRole('complementary', { name: '详情' }))
  const review = await panel.findByRole('region', { name: '当前记忆' })
  expect(within(review).getByRole('heading', { name: text })).toBeTruthy()
  expect(
    panel.queryByRole('button', { name: /^(查看记忆详情|上一条记忆|下一条记忆|返回)$/ }),
  ).toBeNull()
}

async function expectReview(focus: GraphTarget, id: string, text: string) {
  await waitFor(() =>
    expect(fake.draw.mock.lastCall?.[0]).toMatchObject({ focus, reviewMemory: id }),
  )
  await expectCurrentMemory(text)
  expect(screen.getByRole('region', { name: '当前节点' })).toBeTruthy()
}

async function expectSingle(id: string, text: string) {
  await waitFor(() => expect(fake.draw.mock.lastCall?.[0].focus).toEqual({ kind: 'knowledge', id }))
  await expectCurrentMemory(text)
  expect(screen.queryByRole('region', { name: '当前节点' })).toBeNull()
}

function mount({
  signedOut = vi.fn(),
  pending = 0,
  indexError = '',
  access = {},
  experiences = 0,
  memories = 0,
} = {}) {
  const library = {
    account: { library: 'owner', username: 'example@example.org' },
    sync: { pending },
    index: { last_error: indexError },
    settings: {
      values: {
        hosts: [],
        observe: true,
        keep_originals: true,
        sync: true,
        sync_originals: false,
        ...access,
      },
    },
    generation: 1,
    experiences,
    memories,
  } as unknown as Library
  const status: Status = { library, version: '1', server: '', system_one: null, extractor: null }
  return render(
    <Personal status={status} library={library} refresh={async () => {}}>
      <Workspace signedOut={signedOut} />
    </Personal>,
  )
}

beforeEach(() => {
  fake.request.mockReset().mockImplementation(async (op: string, input) => {
    if (['graph_overview', 'graph_neighbors'].includes(op)) return page
    if (op === 'detail') return memoryDetail(input.id, statement)
    if (op === 'graph_search')
      return {
        names: { items: [{ id: 'project', kind: 'project', name: '星河' }], next: null },
        results: { items: [], next: null },
      }
    throw new Error('Unexpected operation ' + op)
  })
  fake.draw.mockClear()
  fake.destroy.mockClear()
  fake.actions = undefined
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
})
afterEach(() => {
  cleanup()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

test('one search field and one graph stay mounted while opening and dismissing a node', async () => {
  const view = mount()
  const map = await screen.findByRole('img', { name: '记忆关系图' })
  expect(screen.queryByRole('tab')).toBeNull()
  const field = screen.getByRole('combobox', { name: '搜索记忆' })
  expect(document.activeElement).toBe(field)
  await selectNode(orion)
  const panel = await screen.findByRole('complementary', { name: '详情' })
  expect(within(panel).queryByRole('region', { name: '相关记忆' })).toBeNull()
  expect(within(panel).queryByRole('button', { name: '关联对象' })).toBeNull()
  expect(within(panel).queryByRole('button', { name: 'Tauri' })).toBeNull()
  await expectReview(orion, 'fact', statement)
  expect(within(panel).getByRole('button', { name: '更正记忆' })).toBeTruthy()
  expectNoModeControls()
  expect(requestedDetails()).toEqual(['fact'])
  expect(within(panel).getAllByText('星河')).toHaveLength(1)
  expect(within(panel).getByText('项目')).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(page.edges)
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
  fireEvent.keyDown(window, { key: 'k', ctrlKey: true })
  expect(document.activeElement).toBe(field)
  act(() => fake.actions!.clear())
  expect(screen.queryByRole('complementary')).toBeNull()
  expect(fake.destroy).not.toHaveBeenCalled()
  expect(new Set(fake.request.mock.calls.map(([op]) => op))).toEqual(
    new Set(['graph_overview', 'graph_neighbors', 'detail']),
  )
  view.unmount()
  expect(fake.destroy).toHaveBeenCalledOnce()
})

test('toggling details preserves the isolated fact and its original entity', async () => {
  const user = userEvent.setup()
  mount()
  const map = await screen.findByRole('img', { name: '记忆关系图' })
  const bar = within(screen.getByRole('banner'))
  expect(bar.queryByRole('button', { name: '节点详情' })).toBeNull()
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  act(() => fake.actions!.select(page.nodes[1].target))
  const edge = { kind: 'knowledge', id: 'fact' } as const
  await expectSingle(edge.id, statement)
  const panel = await screen.findByRole('complementary', { name: '详情' })
  expect(within(panel).queryByRole('button', { name: '关闭详情' })).toBeNull()
  const toggle = bar.getByRole('button', { name: '节点详情', expanded: true })
  expect(toggle.getAttribute('aria-controls')).toBe(panel.id)
  for (const button of [toggle, bar.getByRole('button', { name: /账号菜单/ })]) {
    expect(button.classList.contains('rounded-control')).toBe(true)
    expect(button.classList.contains('ui-action')).toBe(true)
  }
  expect(toggle.closest('[data-tauri-drag-region]')?.getAttribute('data-tauri-drag-region')).toBe(
    'false',
  )
  const calls = fake.request.mock.calls.length
  const focusRequest = fake.draw.mock.lastCall?.[0].request
  expect(focusRequest).toBeGreaterThan(0)
  await user.click(toggle)
  expect(screen.queryByRole('complementary')).toBeNull()
  expect(toggle.getAttribute('aria-expanded')).toBe('false')
  expect(fake.draw.mock.lastCall?.[0].focus).toEqual(edge)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(focusRequest)
  await user.keyboard('{Enter}')
  expect(screen.getByRole('complementary')).toBe(panel)
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(focusRequest)
  expect(fake.request.mock.calls).toHaveLength(calls)
  await graphKey(user, 'Escape')
  await expectReview(orion, 'fact', statement)
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('星河')).toBeTruthy()
  await user.click(toggle)
  act(() => fake.actions!.select(page.nodes[1].target))
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  await expectSingle(edge.id, statement)
})

test('Enter and repeated node clicks isolate the reviewed fact and restore its connections', async () => {
  const user = userEvent.setup()
  const database = { kind: 'entity', id: 'database' } as const
  const node = { target: database, category: 'technology', label: 'SQLite', validity: null }
  const edge = { source: orion.id, target: database.id, predicate: 'database_is', memory: 'db' }
  const graph = { nodes: [...page.nodes, node], edges: [...page.edges, edge], next: null }
  const text = '星河使用 SQLite'
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail') return memoryDetail(args.id, args.id === edge.memory ? text : statement)
    return graph
  })
  mount()
  const map = await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  expect(fake.draw.mock.lastCall?.[0].pulse).toEqual(orion)
  await user.click(memoryStep('下一条记忆'))
  await expectReview(orion, edge.memory, text)
  expect(fake.draw.mock.lastCall?.[0].pulse).toEqual({ kind: 'knowledge', id: edge.memory })
  const requests = fake.request.mock.calls.length
  expectNoModeControls()
  await graphKey(user, 'Enter')
  await expectSingle(edge.memory, text)
  expectNoModeControls()
  expect(fake.draw.mock.lastCall?.[0].scene.nodes).toEqual([page.nodes[0], node])
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([edge])
  await graphKey(user, 'Enter')
  await expectReview(orion, edge.memory, text)
  expect(fake.draw.mock.lastCall?.[0].pulse).toBeUndefined()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(graph.edges)
  expect(fake.request.mock.calls).toHaveLength(requests)
  act(() => fake.actions!.select(orion))
  await expectSingle(edge.memory, text)
  await selectNode(orion)
  await expectReview(orion, edge.memory, text)
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(graph.edges)
  expect(fake.request.mock.calls).toHaveLength(requests)
  await selectNode({ kind: 'knowledge', id: edge.memory })
  await expectSingle(edge.memory, text)
  await user.click(memoryStep('上一条记忆'))
  await expectSingle('fact', statement)
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(page.edges)
  expect(fake.draw.mock.lastCall?.[0].scene.nodes).toEqual(page.nodes)
  await user.click(memoryStep('下一条记忆'))
  await expectSingle(edge.memory, text)
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
  act(() => fake.actions!.select({ kind: 'knowledge', id: edge.memory }))
  await expectReview(orion, edge.memory, text)
  await selectNode({ kind: 'knowledge', id: edge.memory })
  await expectSingle(edge.memory, text)
  await selectNode(database)
  await expectReview(database, edge.memory, text)
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('SQLite')).toBeTruthy()
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
})

test('picking another project follows its incoming edge instead of the previewed fact', async () => {
  const tool = page.nodes[1].target
  const other = { kind: 'entity', id: 'other' } as const
  const branch = {
    nodes: [...page.nodes, { target: other, category: 'project', label: '晨光', validity: null }],
    edges: [
      ...page.edges,
      { source: other.id, target: tool.id, predicate: 'uses', memory: 'next' },
    ],
    next: null,
  }
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'detail')
      return memoryDetail(input.id, input.id === 'fact' ? '星河使用 Tauri' : '晨光使用 Tauri')
    return branch
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(tool)
  await expectReview(tool, 'fact', statement)
  const current = within(screen.getByRole('region', { name: '当前节点' }))
  expect(current.getByText('Tauri')).toBeTruthy()
  expect(current.getByText('技术')).toBeTruthy()
  expect(requestedDetails()).toEqual(['fact'])
  act(() => fake.actions!.select(other))
  await expectSingle('next', '晨光使用 Tauri')
  expect(requestedDetails()).toEqual(['fact', 'next'])
  await selectNode(tool)
  await expectReview(tool, 'next', '晨光使用 Tauri')
})

test.each(['statement', 'overview'])(
  'following a %s to an endpoint finds the visible relationship on the right graph page',
  async (from) => {
    const user = userEvent.setup()
    const tool = page.nodes[1].target
    const earlier = Array.from({ length: 6 }, (_, i) => ({
      ...page.edges[0],
      memory: 'newer-' + i,
    }))
    fake.request.mockImplementation(async (op, input) => {
      if (op === 'graph_neighbors' && input.focus.id === tool.id)
        return { ...page, edges: [...earlier, ...page.edges] }
      if (op === 'detail')
        return memoryDetail(input.id, input.id === 'fact' ? statement : '其他用法')
      return page
    })
    mount()
    await screen.findByRole('img', { name: '记忆关系图' })
    if (from === 'statement') {
      await selectNode({ kind: 'knowledge', id: 'fact' })
      await expectSingle('fact', statement)
    }
    await selectNode(tool)
    await expectReview(tool, 'fact', statement)
    expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(page.edges)
    expect(requestedDetails()).not.toContain('newer-0')
    await user.click(screen.getByRole('button', { name: '上一组' }))
    await expectReview(tool, 'newer-0', '其他用法')
  },
)

test('entity history and fields stay visible and separate from an attribute’s own history', async () => {
  const user = userEvent.setup()
  const state = {
    first_observed_at: 100,
    last_observed_at: 100,
    last_recalled_at: null,
    observations: 3,
    strength: 0.84,
    half_life_days: 12,
    salience: null,
  }
  const profile = {
    id: 'project',
    fields: [
      { kind: 'property', name: '发布渠道', value: '内测', memory: 'channel' },
      { kind: 'label', value: '开源项目', memory: 'label' },
    ],
    state,
  }
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'graph_neighbors') return { ...page, profile }
    if (op === 'detail' && input.id === 'channel')
      return {
        ...memoryDetail('channel', '星河的发布渠道是内测'),
        state: { ...state, observations: 1, strength: 0.19 },
      }
    if (op === 'detail') return memoryDetail(input.id, statement)
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  const property = await screen.findByRole('button', { name: /发布渠道.*内测/ })
  expect(screen.getByText('开源项目')).toBeTruthy()
  const history = within(screen.getByRole('region', { name: '星河 的记忆历程' }))
  expect(history.getByText('3 次经历')).toBeTruthy()
  expect(history.getByText('84%')).toBeTruthy()
  expect(history.getByText('显著性').nextElementSibling?.textContent).toBe('—')
  expect(history.queryByText('本机召回')).toBeNull()
  expect(screen.queryByRole('button', { name: /记忆历程/ })).toBeNull()
  expect(requestedDetails()).toEqual(['fact'])
  const frame = fake.draw.mock.lastCall?.[0]
  await user.click(property)
  await expectReview(orion, 'channel', '星河的发布渠道是内测')
  expect(fake.request).toHaveBeenCalledWith('detail', { id: 'channel', offset: 0 })
  expect(screen.getByRole('button', { name: /发布渠道.*内测/, pressed: true })).toBeTruthy()
  const retained = within(screen.getByRole('region', { name: '星河 的记忆历程' }))
  expect(retained.getByText('3 次经历')).toBeTruthy()
  expect(retained.getByText('84%')).toBeTruthy()
  expect(retained.queryByText('19%')).toBeNull()
  expect(fake.draw.mock.lastCall?.[0]).toMatchObject({ request: frame.request, scene: frame.scene })
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
  await graphKey(user, 'Enter')
  await expectSingle('channel', '星河的发布渠道是内测')
  expect(screen.getByText('19%')).toBeTruthy()
  expect(screen.queryByText('84%')).toBeNull()
  await graphKey(user, 'Escape')
  await expectReview(orion, 'channel', '星河的发布渠道是内测')
  await user.click(memoryStep('上一条记忆'))
  await expectReview(orion, 'fact', statement)
})

test('an isolated node pages through its attributes from the graph', async () => {
  const user = userEvent.setup()
  const text = '星河的发布渠道是内测'
  const profile = {
    id: orion.id,
    fields: [
      { kind: 'property', name: '发布渠道', value: '内测', memory: 'channel' },
      { kind: 'alias', value: '银河', memory: 'alias' },
    ],
    state: null,
  }
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'detail')
      return memoryDetail(input.id, input.id === 'channel' ? text : '星河又名银河')
    if (op === 'graph_neighbors') return { nodes: [page.nodes[0]], edges: [], profile, next: null }
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'channel', text)
  expect(requestedDetails()).toEqual(['channel'])
  expect(screen.getByRole('button', { name: '更正记忆' })).toBeTruthy()
  expect(screen.queryByRole('heading', { name: statement })).toBeNull()
  await user.click(memoryStep('下一条记忆'))
  await expectReview(orion, 'alias', '星河又名银河')
  expect(requestedDetails()).toEqual(['channel', 'alias'])
  await user.click(memoryStep('上一条记忆'))
  await expectReview(orion, 'channel', text)
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
})

function memoryDetail(id: string, statement: string, validity: Validity = 'active'): Detail {
  return {
    document: {
      id,
      version: '1',
      changed_at: 1,
      fact: {
        kind: 'knowledge',
        data: {
          retention: { protected: false },
          history: [],
          current: {
            id: 'v1',
            at: 1,
            origin: 'explicit',
            validity,
            evidence: [],
            meaning: {
              title: statement,
              statement,
              topic: '开发',
              scope: '相关实体',
              guidance: statement,
              rationale: '',
              only_here: false,
              conditions: [],
              exceptions: [],
              claim: {
                predicate: 'uses',
                participants: [],
                application: { status: 'all_projects' },
              },
            },
          },
        },
      },
    },
    episode: null,
    related: { items: [], next: null },
    observations: { items: [], next: null },
    recalls: { items: [], next: null },
  }
}

function sourcedDetail(id: string, text: string, event: string): Detail {
  const detail = memoryDetail(id, text)
  detail.observations.items.push({
    id: event,
    version: '1',
    availability: 'full',
    original_version: 'raw',
    observation: {
      experience: 'chat',
      actor: 'user',
      source: { host: 'codex' },
      occurred_at: 1,
      seen_at: 1,
      feedback: [],
    },
  })
  return detail
}

test('correcting the second fact in place uses its source and version and leaves the node selected', async () => {
  const user = userEvent.setup()
  const database = { kind: 'entity', id: 'database' } as const
  const graph: GraphSlice = {
    ...page,
    nodes: [
      ...page.nodes,
      { target: database, category: 'technology', label: 'SQLite', validity: null },
    ],
    edges: [
      ...page.edges,
      { source: orion.id, target: database.id, predicate: 'database_is', memory: 'db' },
    ],
  }
  const text = '星河使用 SQLite'
  const original = '星河只有测试环境用 SQLite。'
  const corrected = '星河只在测试环境使用 SQLite'
  const detail = sourcedDetail('db', text, 'database-event')
  detail.document.version = 'db-v2'
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail') return args.id === 'db' ? detail : memoryDetail(args.id, statement)
    if (op === 'source') return { text: original, version: 'raw', availability: 'full', next: null }
    if (op === 'change') return 'db-v3'
    return graph
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  expect(requestedDetails()).toEqual(['fact'])
  expect(fake.request.mock.calls.some(([op]) => op === 'source')).toBe(false)
  const request = fake.draw.mock.lastCall?.[0].request
  await user.click(memoryStep('下一条记忆'))
  await expectReview(orion, 'db', text)
  const review = within(screen.getByRole('region', { name: '当前记忆' }))
  expect(await review.findByText(original)).toBeTruthy()
  expect(fake.request).toHaveBeenCalledWith('source', {
    event: 'database-event',
    version: 'raw',
    offset: 0,
  })
  await user.click(screen.getByRole('button', { name: '更正记忆' }))
  const editor = within(await screen.findByRole('dialog', { name: '更正记忆' }))
  expect(editor.getByText(original)).toBeTruthy()
  const input = editor.getByRole('textbox', { name: '记忆内容' }) as HTMLTextAreaElement
  expect(input.value).toBe(text)
  fireEvent.change(input, { target: { value: corrected } })
  await user.click(editor.getByRole('button', { name: '保存更正' }))
  expect(fake.request).toHaveBeenCalledWith('change', {
    id: 'db',
    version: 'db-v2',
    change: { operation: 'correct', meaning: expect.objectContaining({ statement: corrected }) },
  })
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.getByRole('region', { name: '当前节点' })).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0]).toMatchObject({ focus: orion, reviewMemory: 'db', request })
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
})

test('searching a project shows its first fact and source before following the neighbor', async () => {
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(330)
  const user = userEvent.setup()
  const graph = {
    ...page,
    nodes: [
      { ...page.nodes[0], label: 'Clumsies' },
      { ...page.nodes[1], label: 'React' },
    ],
  }
  const text = 'Clumsies 使用 React'
  const original = '只有 Clumsies 桌面端用 React。'
  const corrected = 'Clumsies 的桌面端使用 React'
  const detail = sourcedDetail('fact', text, 'event')
  fake.request.mockImplementation(async (op) => {
    if (op === 'graph_search')
      return {
        names: { items: [{ id: orion.id, kind: 'project', name: 'Clumsies' }], next: null },
        results: { items: [], next: null },
      }
    if (op === 'detail') return detail
    if (op === 'source') return { text: original, version: 'raw', availability: 'full', next: null }
    if (op === 'change') return 'new-version'
    return graph
  })
  mount()
  const field = await screen.findByRole('combobox', { name: '搜索记忆' })
  await user.type(field, 'Clumsies')
  await user.click(await screen.findByRole('option', { name: /Clumsies/ }))
  await expectReview(orion, 'fact', text)
  expect(
    within(screen.getByRole('region', { name: '当前节点' })).getByText('Clumsies'),
  ).toBeTruthy()
  expect(fake.request).toHaveBeenCalledWith('detail', { id: 'fact', offset: 0 })
  expect(await screen.findByText(original)).toBeTruthy()
  expect(fake.request).toHaveBeenCalledWith('source', { event: 'event', version: 'raw', offset: 0 })
  expect(fake.request.mock.calls.some(([op]) => op === 'entity_memories')).toBe(false)
  act(() => fake.actions!.select(graph.nodes[1].target))
  await expectSingle('fact', text)
  expect(await screen.findByText(original)).toBeTruthy()
  expect(screen.getByRole('img', { name: '生效中' })).toBeTruthy()
  await user.click(screen.getByRole('button', { name: '更正记忆' }))
  const editor = within(await screen.findByRole('dialog', { name: '更正记忆' }))
  expect(editor.getByText(original)).toBeTruthy()
  const input = editor.getByRole('textbox', { name: '记忆内容' }) as HTMLTextAreaElement
  expect(input.value).toBe(text)
  fireEvent.change(input, { target: { value: corrected } })
  await user.click(editor.getByRole('button', { name: '保存更正' }))
  expect(fake.request).toHaveBeenCalledWith('change', {
    id: 'fact',
    version: '1',
    change: { operation: 'correct', meaning: expect.objectContaining({ statement: corrected }) },
  })
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await selectNode(orion)
  await expectReview(orion, 'fact', text)
  expect(screen.getByRole('combobox', { name: '搜索记忆' })).toBe(field)
  expect((field as HTMLInputElement).value).toBe('Clumsies')
})

test('clicking the subject of an incoming edge inspects that edge in the original direction', async () => {
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  const tool = page.nodes[1].target
  await selectNode(tool)
  await expectReview(tool, 'fact', statement)
  act(() => fake.actions!.select(orion))
  await expectSingle('fact', statement)
  expect(fake.request).toHaveBeenCalledWith('detail', { id: 'fact', offset: 0 })
})

test('parallel edges offer only distinct memories between the two selected nodes', async () => {
  const user = userEvent.setup()
  const tool = page.nodes[1].target
  const second = '星河依赖 Tauri'
  const other = { ...page.nodes[0], target: { kind: 'entity', id: 'other' }, label: '晨光' }
  const graph = {
    ...page,
    nodes: [...page.nodes, other],
    edges: [
      ...page.edges,
      { ...page.edges[0], predicate: 'object' },
      { ...page.edges[0], predicate: 'depends_on', memory: 'second' },
      { ...page.edges[0], source: 'other', memory: 'unrelated' },
    ],
  }
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail') {
      const text = args.id === 'second' ? second : args.id === 'fact' ? statement : '晨光使用 Tauri'
      return memoryDetail(args.id, text)
    }
    return graph
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  await selectNode(tool)
  await expectReview(tool, 'fact', statement)
  expect(screen.queryByRole('button', { name: statement })).toBeNull()
  expect(screen.queryByRole('heading', { name: second })).toBeNull()
  expect(requestedDetails()).not.toContain('second')
  const request = fake.draw.mock.lastCall?.[0].request
  await user.click(memoryStep('下一条记忆'))
  await expectReview(tool, 'second', second)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(request)
  expect(screen.queryByRole('heading', { name: statement })).toBeNull()
  expect((memoryStep('下一条记忆') as HTMLButtonElement).disabled).toBe(true)
  act(() => fake.actions!.select(tool))
  await expectSingle('second', second)
  await selectNode(tool)
  await expectReview(tool, 'second', second)
  await selectNode(orion)
  await expectReview(orion, 'second', second)
  await selectNode(tool)
  await expectReview(tool, 'second', second)
  expect(requestedDetails()).not.toContain('unrelated')
})

test('isolating a parallel fact absent from the other endpoint’s first page keeps its graph', async () => {
  const user = userEvent.setup()
  const tool = page.nodes[1].target
  const second = { ...page.edges[0], predicate: 'depends_on', memory: 'second' }
  const text = '星河依赖 Tauri'
  const project = { ...page, edges: [...page.edges, second] }
  const isolated = { ...page, edges: [second] }
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'graph_overview') return project
    if (op === 'detail') return memoryDetail(input.id, input.id === 'second' ? text : statement)
    if (op === 'graph_neighbors') {
      if (input.focus.id === orion.id) return project
      if (input.focus.id === tool.id) return input.offset === 0 ? { ...page, next: 24 } : isolated
      if (input.focus.id === 'second') return isolated
    }
    throw Error('Unexpected operation ' + op)
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  await selectNode(tool)
  await expectReview(tool, 'fact', statement)
  await user.click(memoryStep('下一条记忆'))
  await expectReview(tool, 'second', text)
  expect(fake.request).toHaveBeenCalledWith('graph_neighbors', {
    focus: { kind: 'knowledge', id: second.memory },
    offset: 0,
  })
  expect(fake.request).not.toHaveBeenCalledWith('graph_neighbors', { focus: tool, offset: 24 })
  await graphKey(user, 'Enter')
  await expectSingle('second', text)
  expect(fake.draw.mock.lastCall?.[0].scene.nodes).toEqual(page.nodes)
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([second])
  expect(screen.queryByRole('button', { name: '导入会话' })).toBeNull()
  await graphKey(user, 'Escape')
  await expectReview(tool, 'second', text)
})

test('the revoked filter opens an inactive record without adding it to the graph', async () => {
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(330)
  const user = userEvent.setup()
  const revoked = { ...memoryRow('old', '星河使用 SQLite'), validity: 'revoked' }
  fake.request.mockImplementation(async (op) => {
    if (op === 'graph_search')
      return { names: { items: [], next: null }, results: { items: [revoked], next: null } }
    if (op === 'detail') return memoryDetail(revoked.id, revoked.description, 'revoked')
    if (op === 'graph_neighbors') return { nodes: [], edges: [], next: null }
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await user.click(screen.getByRole('button', { name: '筛选记忆' }))
  const menu = within(await screen.findByRole('menu'))
  expect(menu.queryByText('内容类型')).toBeNull()
  expect(menu.queryByRole('menuitem', { name: /^(事实|偏好与要求|对话)$/ })).toBeNull()
  await user.click(menu.getByRole('menuitem', { name: '已撤销' }))
  const result = await screen.findByRole('option', { name: /技术栈.*已撤销/ })
  expect(fake.request).toHaveBeenCalledWith(
    'graph_search',
    expect.objectContaining({ collection: 'revoked', text: '' }),
  )
  expect(fake.request.mock.calls.some(([op]) => op === 'detail' || op === 'source')).toBe(false)
  await user.click(result)
  expect(await screen.findByRole('heading', { name: revoked.description })).toBeTruthy()
  expect(screen.getByRole('img', { name: '已撤销' })).toBeTruthy()
  expect(screen.getByRole('button', { name: '恢复使用' })).toBeTruthy()
  expect(screen.queryByRole('button', { name: '更正记忆' })).toBeNull()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(page.edges)
})

test('keyboard review loads one fact and source at a time without moving the camera', async () => {
  const user = userEvent.setup()
  const edges = Array.from({ length: 5 }, (_, i) => ({ ...page.edges[0], memory: 'fact-' + i }))
  const graph = { ...page, edges }
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail')
      return sourcedDetail(args.id, '星河使用 Tauri ' + args.id, 'event-' + args.id)
    if (op === 'source')
      return { text: '原话 ' + args.event, version: 'raw', availability: 'full', next: null }
    return graph
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact-0', '星河使用 Tauri fact-0')
  expect(await screen.findByText('原话 event-fact-0')).toBeTruthy()
  expect(requestedDetails()).toEqual(['fact-0'])
  const request = fake.draw.mock.lastCall?.[0].request
  const next = memoryStep('下一条记忆')
  next.focus()
  await user.keyboard('{Enter}')
  await expectReview(orion, 'fact-1', '星河使用 Tauri fact-1')
  expect(await screen.findByText('原话 event-fact-1')).toBeTruthy()
  expect(screen.queryByText('原话 event-fact-0')).toBeNull()
  expect(requestedDetails()).toEqual(['fact-0', 'fact-1'])
  expect(fake.request.mock.calls.filter(([op]) => op === 'source')).toHaveLength(2)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(request)
  memoryStep('上一条记忆').focus()
  await user.keyboard('{Enter}')
  await expectReview(orion, 'fact-0', '星河使用 Tauri fact-0')
  expect(await screen.findByText('原话 event-fact-0')).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].request).toBe(request)
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
})

test('a failed edge lookup can be retried or left without blocking graph navigation', async () => {
  const user = userEvent.setup()
  let attempts = 0
  fake.request.mockImplementation(async (op) => {
    if (op === 'detail') {
      if (++attempts === 1) throw new Error('读取失败')
      return memoryDetail('fact', statement, 'needs_clarification')
    }
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  expect((await screen.findByRole('alert')).textContent).toContain('读取失败')
  await user.click(screen.getByRole('button', { name: '重试' }))
  await expectReview(orion, 'fact', statement)
  expect(screen.queryByRole('alert')).toBeNull()
  await graphKey(user, 'Enter')
  await expectSingle('fact', statement)
  expect(await screen.findByRole('img', { name: '有不同说法' })).toBeTruthy()
  await graphKey(user, 'Escape')
  await expectReview(orion, 'fact', statement)
  await selectNode({ kind: 'knowledge', id: 'fact' })
  expect(await screen.findByRole('heading', { name: statement })).toBeTruthy()
})

test('custom node types retain the original predicate from either endpoint', async () => {
  const movie = { kind: 'entity', id: 'movie' } as const
  const graph = {
    nodes: [page.nodes[0], { target: movie, category: '电影', label: '远山', validity: null }],
    edges: [{ source: 'project', target: 'movie', predicate: '改编自', memory: 'first' }],
    next: null,
  }
  const text = '星河改编自远山'
  fake.request.mockImplementation(async (op) =>
    op === 'detail' ? memoryDetail('first', text) : graph,
  )
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(movie)
  await expectReview(movie, 'first', text)
  const current = within(screen.getByRole('region', { name: '当前节点' }))
  expect(current.getByText('远山')).toBeTruthy()
  expect(current.getByText('电影')).toBeTruthy()
  expect(screen.queryByRole('heading', { name: '远山' })).toBeNull()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(graph.edges)
  act(() => fake.actions!.select(orion))
  await expectSingle('first', text)
  act(() => fake.actions!.clear())
  await selectNode(orion)
  await expectReview(orion, 'first', text)
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('项目')).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(graph.edges)
  act(() => fake.actions!.select(movie))
  await expectSingle('first', text)
})

test('selecting an alias keeps the typed query and navigates by id, not by a display label', async () => {
  // jsdom has no layout. Give the virtual list a visible viewport.
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(330)
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  const field = screen.getByRole('combobox', { name: '搜索记忆' }) as HTMLInputElement
  await userEvent.type(field, '银河')
  const result = await screen.findByRole('option', { name: /星河/ })
  expect(within(result).getByText('项目')).toBeTruthy()
  expect(result.classList.contains('rounded-item')).toBe(true)
  await userEvent.click(result)
  await waitFor(() =>
    expect(fake.request).toHaveBeenCalledWith('graph_neighbors', { focus: orion, offset: 0 }),
  )
  expect(field.value).toBe('银河')
  await expectReview(orion, 'fact', statement)
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('星河')).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: '清除搜索' }))
  expect(screen.queryByRole('complementary')).toBeNull()
  expect(field.value).toBe('')
})

test('a failed overview offers a retry instead of presenting a new library', async () => {
  fake.request.mockRejectedValueOnce(new Error('读取失败'))
  mount()
  const retry = await screen.findByRole('button', { name: '重试' })
  expect(screen.queryByText('添加第一条记忆')).toBeNull()
  fireEvent.click(retry)
  expect(await screen.findByRole('img', { name: '记忆关系图' })).toBeTruthy()
})

test('an empty account offers connection and import without example memories', async () => {
  fake.request.mockResolvedValue({ nodes: [], edges: [], next: null })
  mount()
  expect(await screen.findByRole('button', { name: 'Codex' })).toBeTruthy()
  expect(screen.getByRole('button', { name: '连接模型' })).toBeTruthy()
  expect(screen.getByRole('button', { name: '导入会话' })).toBeTruthy()
  expect(screen.queryByRole('img', { name: '记忆关系图' })).toBeNull()
  expect(fake.draw).not.toHaveBeenCalled()
})

test.each([
  [true, true, 300, '允许记录对话和查找记忆'],
  [true, false, 300, '仅允许记录对话'],
  [true, true, 0, '仅允许记录对话'],
  [false, true, 300, '仅允许查找记忆'],
  [false, false, 300, '记录和检索均已暂停'],
] as const)(
  '接入设置反映记录 %s、检索 %s 和时间上限 %i',
  async (observe, recall, budget_ms, label) => {
    const user = userEvent.setup()
    mount({ access: { hosts: ['codex'], observe, recall, budget_ms } })
    await user.click(screen.getByRole('button', { name: /账号菜单/ }))
    await user.click(await screen.findByRole('menuitem', { name: '设置' }))
    const dialog = within(await screen.findByRole('dialog', { name: '设置' }))
    await user.click(dialog.getByRole('button', { name: '接入与导入' }))
    expect(dialog.getByText(label)).toBeTruthy()
    expect(dialog.getByRole('button', { name: '断开' })).toBeTruthy()
    expect(dialog.getByRole('button', { name: '接入' })).toBeTruthy()
    expect(dialog.queryByText(/\/hooks|再开始新对话/)).toBeNull()
  },
)

test('the title bar keeps search and account actions separate from window dragging', async () => {
  const user = userEvent.setup()
  mount()
  const bar = screen.getByRole('banner')
  const field = within(bar).getByRole('combobox', { name: '搜索记忆' })
  const avatar = within(bar).getByRole('button', { name: '账号菜单，example@example.org' })
  expect(bar.getAttribute('data-tauri-drag-region')).toBe('deep')
  for (const control of [field, avatar]) {
    expect(
      control.closest('[data-tauri-drag-region]')?.getAttribute('data-tauri-drag-region'),
    ).toBe('false')
  }
  expect(avatar.textContent).toBe('E')
  const map = await screen.findByRole('img', { name: '记忆关系图' })
  fake.request.mockResolvedValueOnce({
    ...page,
    profile: {
      id: orion.id,
      fields: [{ kind: 'alias', value: '银河', memory: 'alias' }],
      state: null,
    },
  })
  await selectNode(orion)
  const link = await screen.findByRole('button', { name: /别名.*银河/ })
  await user.click(avatar)
  const menu = await screen.findByRole('menu')
  expect(within(menu).getByText('example@example.org')).toBeTruthy()
  expect(within(menu).getByText('尚未完成首次同步')).toBeTruthy()
  await user.keyboard('{Escape}')
  await waitFor(() => expect(screen.queryByRole('menu')).toBeNull())
  expect(screen.getByRole('complementary', { name: '详情' })).toBeTruthy()
  await waitFor(() => expect(document.activeElement).toBe(avatar))
  await user.keyboard('{Enter}')
  const settings = await screen.findByRole('menuitem', { name: '设置' })
  await user.click(settings)
  const dialog = await screen.findByRole('dialog', { name: '设置' })
  const section = within(dialog).getByRole('button', { name: '账号与同步', pressed: true })
  expect(within(dialog).getByText('example@example.org')).toBeTruthy()
  for (const item of [settings, section, link]) {
    expect(item.classList.contains('rounded-item')).toBe(true)
    expect(item.classList.contains('rounded-control')).toBe(false)
  }
  await user.keyboard('{Escape}')
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.getByRole('button', { name: /别名.*银河/ })).toBe(link)
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('complementary')).toBeNull()
})

test('sign-out warns about pending uploads and sends no request until confirmation', async () => {
  const user = userEvent.setup()
  const signedOut = vi.fn()
  mount({ signedOut, pending: 3 })
  async function start() {
    await user.click(screen.getByRole('button', { name: /账号菜单/ }))
    await user.click(await screen.findByRole('menuitem', { name: '退出登录' }))
    return screen.findByRole('dialog', { name: '退出当前账号？' })
  }
  const dialog = await start()
  expect(within(dialog).getByText(/3 条变更未上传/)).toBeTruthy()
  await user.click(within(dialog).getByRole('button', { name: '取消' }))
  expect(fake.request).not.toHaveBeenCalledWith('logout')
  const confirm = await start()
  fake.request.mockResolvedValueOnce(false)
  await user.click(within(confirm).getByRole('button', { name: '退出登录' }))
  await waitFor(() => expect(signedOut).toHaveBeenCalledWith(false))
  expect(fake.request).toHaveBeenCalledWith('logout')
})

test('a library with only conversations can browse sources without drawing prompt nodes', async () => {
  const user = userEvent.setup()
  fake.request.mockResolvedValueOnce({
    nodes: [
      {
        target: { kind: 'experience', id: 'chat' },
        label: '## Prompt',
        category: 'codex',
        validity: null,
      },
    ],
    edges: [],
    next: null,
  })
  mount({ experiences: 41, access: { hosts: ['codex'] } })
  expect(await screen.findByRole('button', { name: '连接模型' })).toBeTruthy()
  expect(screen.getByText(/查看 41 段对话/)).toBeTruthy()
  await user.click(screen.getByRole('button', { name: '查看对话' }))
  expect(screen.queryByText('等待第一段对话')).toBeNull()
  expect(fake.draw).not.toHaveBeenCalled()
  await waitFor(() =>
    expect(fake.request).toHaveBeenCalledWith(
      'graph_search',
      expect.objectContaining({ collection: 'experiences', text: '' }),
    ),
  )
})

test.each([orion, { kind: 'knowledge', id: 'fact' } as const])(
  'opening a source from $kind keeps the current memory mounted behind a dialog',
  async (target) => {
    const user = userEvent.setup()
    const detail = memoryDetail('fact', '星河使用 Tauri')
    detail.observations.items.push({
      id: 'event',
      version: '1',
      availability: 'not_collected',
      original_version: null,
      observation: {
        experience: 'chat',
        actor: 'user',
        source: { host: 'codex' },
        occurred_at: 1,
        seen_at: 1,
        feedback: [],
      },
    })
    const chat = {
      ...detail,
      document: {
        ...detail.document,
        id: 'chat',
        fact: {
          kind: 'experience',
          data: { goal: '星河桌面端讨论', started_at: 1, protected: false, host: 'codex' },
        },
      },
    }
    fake.request.mockImplementation(async (op, args) => {
      if (op === 'detail') return args.id === 'fact' ? detail : chat
      if (op === 'graph_overview')
        return {
          ...page,
          nodes: [...page.nodes, { ...page.nodes[1], target: { kind: 'entity', id: 'other' } }],
        }
      return page
    })
    mount()
    await screen.findByRole('img', { name: '记忆关系图' })
    await selectNode(target)
    expect(await screen.findByText('未保存原文')).toBeTruthy()
    await expectCurrentMemory(statement)
    const review = screen.getByRole('region', { name: '当前记忆' })
    const frame = fake.draw.mock.lastCall?.[0]
    expect(frame.scene.nodes).toEqual(page.nodes)
    expect(frame.focus).toEqual(target)
    await user.click(within(review).getByRole('button', { name: '打开对话' }))
    const dialog = within(await screen.findByRole('dialog', { name: '来源对话' }))
    expect(await dialog.findByText('星河桌面端讨论')).toBeTruthy()
    expect(dialog.queryByRole('button', { name: '返回' })).toBeNull()
    expect(review.isConnected).toBe(true)
    expect(within(review).getByText(statement)).toBeTruthy()
    expect(fake.draw.mock.lastCall?.[0]).toMatchObject({
      focus: target,
      reviewMemory: frame.reviewMemory,
      request: frame.request,
      scene: frame.scene,
    })
    expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
    const close = dialog.getByRole('button', { name: /关闭/ })
    if (target.kind === 'entity') await user.click(close)
    else await user.keyboard('{Escape}')
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
    expect(screen.getByRole('region', { name: '当前记忆' })).toBe(review)
    expect(requestedDetails()).toEqual(['fact', 'chat'])
    if (target.kind === 'entity') await expectReview(target, 'fact', statement)
    else await expectSingle('fact', statement)
  },
)

test('a source dialog can be closed after a lookup error without dismissing the review', async () => {
  const user = userEvent.setup()
  const detail = sourcedDetail('fact', statement, 'event')
  const text = '星河选用 Tauri。'
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail' && args.id === 'chat') throw Error('对话读取失败')
    if (op === 'detail') return detail
    if (op === 'source') return { text, version: 'raw', availability: 'full', next: null }
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  const quote = await screen.findByText(text)
  await user.click(screen.getByRole('button', { name: '打开对话' }))
  const dialog = within(await screen.findByRole('dialog', { name: '来源对话' }))
  expect((await dialog.findByRole('alert')).textContent).toContain('对话读取失败')
  expect(dialog.getByRole('button', { name: '重试' })).toBeTruthy()
  await user.click(dialog.getByRole('button', { name: /关闭/ }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await expectReview(orion, 'fact', statement)
  expect(screen.getByText(text)).toBe(quote)
  expect(requestedDetails()).toEqual(['fact', 'chat'])
})

test('protecting from the entity panel confirms only the reviewed fact and its version', async () => {
  const user = userEvent.setup()
  const graph = { ...page, edges: [...page.edges, { ...page.edges[0], memory: 'second' }] }
  const text = '星河使用 Tauri 2'
  const second = memoryDetail('second', text)
  second.document.version = 'second-version'
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'detail') return args.id === 'second' ? second : memoryDetail(args.id, statement)
    if (op === 'protect') return 'new-version'
    return graph
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  await user.click(memoryStep('下一条记忆'))
  await expectReview(orion, 'second', text)
  async function openConfirmation() {
    await user.click(screen.getByRole('button', { name: '更多操作' }))
    await user.click(await screen.findByRole('menuitem', { name: '保护这条记忆' }))
    return screen.findByRole('dialog', { name: '保护这条记忆？' })
  }
  await openConfirmation()
  await user.keyboard('{Escape}')
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await expectReview(orion, 'second', text)
  const dialog = await openConfirmation()
  expect(fake.request.mock.calls.some(([op]) => op === 'protect')).toBe(false)
  await user.click(within(dialog).getByRole('button', { name: '保护' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(fake.request.mock.calls.filter(([op]) => op === 'protect')).toEqual([
    ['protect', { id: 'second', version: 'second-version', enabled: true }],
  ])
  await expectReview(orion, 'second', text)
})

test('graph pagination loads the next cursor even when only one group is visible', async () => {
  const user = userEvent.setup()
  const profile = { id: orion.id, fields: [], state: null }
  const edges = Array.from({ length: 7 }, (_, i) => ({ ...page.edges[0], memory: 'm' + i }))
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'graph_overview') return { ...page, edges: [edges[0]] }
    if (op === 'detail') return memoryDetail(input.id, statement + ' ' + input.id)
    if (op !== 'graph_neighbors') throw new Error('Unexpected operation ' + op)
    if (input.offset === 0) return { ...page, profile, edges: edges.slice(0, 6), next: 17 }
    return { ...page, profile, edges: edges.slice(6) }
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'm0', statement + ' m0')
  await user.click(screen.getByRole('button', { name: '节点详情' }))
  await user.click(screen.getByRole('button', { name: '下一组' }))
  await waitFor(() => expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(edges.slice(6)))
  expect(fake.request).toHaveBeenCalledWith('graph_neighbors', { focus: orion, offset: 17 })
  expect(requestedDetails()).toEqual(['m0'])
  await user.click(screen.getByRole('button', { name: '节点详情' }))
  await expectReview(orion, 'm6', statement + ' m6')
  expect(requestedDetails()).toEqual(['m0', 'm6'])
  await user.click(screen.getByRole('button', { name: '上一组' }))
  await expectReview(orion, 'm0', statement + ' m0')
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(edges.slice(0, 6))
  await user.click(screen.getByRole('button', { name: '下一组' }))
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(2)
})

test('new fields and edges fill the partial group before advancing', async () => {
  const user = userEvent.setup()
  const field = { kind: 'label', value: '开源项目', memory: 'source' }
  const edges = Array.from({ length: 7 }, (_, i) => ({ ...page.edges[0], memory: 'm' + i }))
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'graph_overview') return { ...page, edges: [edges[0]] }
    if (op === 'detail') return memoryDetail(input.id, statement + ' ' + input.id)
    const initial = input.offset === 0
    return {
      ...page,
      profile: { id: orion.id, fields: initial ? [] : [field], state: null },
      edges: initial ? edges.slice(0, 1) : edges.slice(1),
      next: initial ? 24 : null,
    }
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await user.click(screen.getByRole('button', { name: '下一组' }))
  expect(await screen.findByRole('button', { name: /开源项目/ })).toBeTruthy()
  await expectReview(orion, 'm0', statement + ' m0')
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(edges.slice(0, 6))
  await user.click(screen.getByRole('button', { name: '下一组' }))
  await expectReview(orion, 'm6', statement + ' m6')
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(edges.slice(6))
})

test('overview groups connected facts and preserves the current page on return', async () => {
  const user = userEvent.setup()
  const items = Array.from({ length: 6 }, (_, i) => ({
    ...page.nodes[1],
    target: { kind: 'entity' as const, id: 'n' + i },
    label: '工具' + i,
  }))
  const extra = { source: 'n0', target: 'n1', predicate: 'uses', memory: 'separate' }
  const edges = items.slice(2).map((point, i) => ({
    ...page.edges[0],
    target: point.target.id,
    memory: 'fact-' + i,
  }))
  const near = { ...page.edges[0], predicate: 'depends_on', memory: 'near' }
  const graph = {
    nodes: [...page.nodes, ...items],
    edges: [page.edges[0], extra, ...edges, near],
    next: null,
  }
  fake.request.mockImplementation(async (op, input) => {
    if (op === 'detail') return memoryDetail(input.id, '工具0 使用 工具1')
    return op === 'graph_overview'
      ? graph
      : { nodes: items.slice(0, 2), edges: [extra], next: null }
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([page.edges[0], ...edges, near])
  await user.click(screen.getByRole('button', { name: '下一组' }))
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([extra])
  await selectNode(items[0].target)
  await expectReview(items[0].target, extra.memory, '工具0 使用 工具1')
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('工具0')).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([extra])
  act(() => fake.actions!.clear())
  expect(fake.draw.mock.lastCall?.[0].focus).toBeUndefined()
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([extra])
  await user.click(screen.getByRole('button', { name: '上一组' }))
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toHaveLength(6)
})

test('the selected entity becomes a search scope only on demand and pages by ID', async () => {
  vi.spyOn(Element.prototype, 'clientHeight', 'get').mockReturnValue(330)
  const user = userEvent.setup()
  const pending: Item = { ...memoryRow('db', '星河使用 SQLite'), validity: 'candidate' }
  fake.request.mockImplementation(async (op, args) => {
    if (op === 'entity_memories')
      return args.offset === 0
        ? { items: [{ ...memoryRow('fact', statement), predicate: 'uses' }], next: 7 }
        : { items: [pending], next: null }
    if (op === 'detail')
      return args.id === pending.id
        ? memoryDetail(pending.id, pending.description, 'candidate')
        : memoryDetail(args.id, statement)
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  await selectNode(orion)
  await expectReview(orion, 'fact', statement)
  await user.click(screen.getByRole('button', { name: '筛选记忆' }))
  const scope = await screen.findByRole('menuitem', { name: '关于 星河' })
  expect(fake.request.mock.calls.some(([op]) => op === 'entity_memories')).toBe(false)
  await user.click(scope)
  const active = await screen.findByRole('option', { name: /星河使用 Tauri/ })
  expect(within(active).queryByText('使用')).toBeNull()
  await user.type(screen.getByRole('combobox', { name: '搜索记忆' }), 'sqlite')
  const result = await screen.findByRole('option', { name: /星河使用 SQLite.*还在确认/ })
  expect(screen.queryByRole('option', { name: /星河使用 Tauri/ })).toBeNull()
  expect(fake.request.mock.calls.filter(([op]) => op === 'entity_memories')).toEqual([
    ['entity_memories', { id: orion.id, offset: 0 }],
    ['entity_memories', { id: orion.id, offset: 7 }],
  ])
  expect(requestedDetails()).toEqual(['fact'])
  expect(fake.request.mock.calls.some(([op]) => op === 'source')).toBe(false)
  await user.click(result)
  expect(await screen.findByRole('heading', { name: pending.description })).toBeTruthy()
  expect(fake.request).toHaveBeenCalledWith('detail', { id: pending.id, offset: 0 })
  expect(screen.getByRole('img', { name: '还在确认' })).toBeTruthy()
})
