import userEvent from '@testing-library/user-event'
import { act, cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Detail, GraphSlice, Library, Status } from './data/contracts'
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
      values: { hosts: [], observe: true, keep_originals: true, sync: true, sync_originals: false, ...access },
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
  fake.request.mockReset().mockImplementation(async (op: string) => {
    if (['graph_overview', 'graph_neighbors'].includes(op)) return page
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
  act(() => fake.actions!.select(orion))
  const panel = await screen.findByRole('complementary', { name: '详情' })
  expect(await within(panel).findByRole('button', { name: 'Tauri' })).toBeTruthy()
  expect(within(panel).getAllByText('星河')).toHaveLength(1)
  expect(within(panel).getByText('使用')).toBeTruthy()
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
  fireEvent.keyDown(window, { key: 'k', ctrlKey: true })
  expect(document.activeElement).toBe(field)
  act(() => fake.actions!.clear())
  expect(screen.queryByRole('complementary')).toBeNull()
  expect(fake.destroy).not.toHaveBeenCalled()
  expect(new Set(fake.request.mock.calls.map(([op]) => op))).toEqual(
    new Set(['graph_overview', 'graph_neighbors']),
  )
  view.unmount()
  expect(fake.destroy).toHaveBeenCalledOnce()
})

test('toggling details preserves the graph view, selection and navigation history', async () => {
  const user = userEvent.setup()
  mount()
  const map = await screen.findByRole('img', { name: '记忆关系图' })
  const bar = within(screen.getByRole('banner'))
  expect(bar.queryByRole('button', { name: '节点详情' })).toBeNull()
  act(() => fake.actions!.select(orion))
  await user.click(await screen.findByRole('button', { name: 'Tauri' }))
  const panel = await screen.findByRole('complementary', { name: '详情' })
  const current = within(panel).getByRole('region', { name: '当前节点' })
  expect(within(current).getByText('Tauri')).toBeTruthy()
  expect(within(current).getByText('技术')).toBeTruthy()
  expect(within(panel).queryByRole('button', { name: '关闭详情' })).toBeNull()
  const toggle = bar.getByRole('button', { name: '节点详情', expanded: true })
  expect(toggle.getAttribute('aria-controls')).toBe(panel.id)
  expect(toggle.classList.contains('rounded-full')).toBe(true)
  expect(toggle.classList.contains('rounded-control')).toBe(false)
  expect(toggle.closest('[data-tauri-drag-region]')?.getAttribute('data-tauri-drag-region')).toBe(
    'false',
  )
  const calls = fake.request.mock.calls.length
  const focusRequest = fake.draw.mock.lastCall?.[0].request
  expect(focusRequest).toBeGreaterThan(0)
  await user.click(toggle)
  expect(screen.queryByRole('complementary')).toBeNull()
  expect(toggle.getAttribute('aria-expanded')).toBe('false')
  expect(fake.draw.mock.lastCall?.[0].focus).toEqual(page.nodes[1].target)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(focusRequest)
  await user.keyboard('{Enter}')
  expect(screen.getByRole('complementary')).toBe(panel)
  expect(screen.getByRole('img', { name: '记忆关系图' })).toBe(map)
  expect(fake.draw.mock.lastCall?.[0].request).toBe(focusRequest)
  expect(fake.request.mock.calls).toHaveLength(calls)
  await user.click(screen.getByRole('button', { name: '返回' }))
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('星河')).toBeTruthy()
  await user.click(toggle)
  act(() => fake.actions!.select(page.nodes[1].target))
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  expect(within(screen.getByRole('region', { name: '当前节点' })).getByText('Tauri')).toBeTruthy()
})

test('one relationship control opens its memories and keeps both node links available', async () => {
  const user = userEvent.setup()
  const tool = page.nodes[1].target
  const other = { kind: 'entity', id: 'other' } as const
  const branch = {
    nodes: [...page.nodes, { target: other, category: 'project', label: '晨光', validity: null }],
    edges: [
      ...page.edges,
      { source: other.id, target: tool.id, predicate: 'uses', memory: 'next' },
      { source: other.id, target: tool.id, predicate: 'uses', memory: 'fact' },
    ],
    next: null,
  }
  fake.request.mockImplementation(async (op, input) =>
    op === 'detail'
      ? memoryDetail(input.id, input.id === 'fact' ? '星河使用 Tauri' : '晨光使用 Tauri')
      : branch,
  )
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  act(() => fake.actions!.select(tool))
  const group = await screen.findByRole('list', { name: /使用.*关联节点指向当前节点/ })
  const heading = screen.getByRole('heading', { name: /使用/ })
  const toggle = within(heading).getByRole('button', { expanded: false })
  expect(within(group).getAllByRole('button')).toHaveLength(2)
  await user.click(toggle)
  for (const name of ['星河', '晨光']) {
    expect(within(group).getByRole('button', { name })).toBeTruthy()
    expect(await screen.findByRole('button', { name: `${name}使用 Tauri` })).toBeTruthy()
  }
  expect(fake.request.mock.calls.filter(([op]) => op === 'detail')).toHaveLength(2)
})

test('attribute sources open on demand and retain their own memory history', async () => {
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
  fake.request.mockImplementation(async (op) => {
    if (op === 'graph_neighbors') return { ...page, profile }
    if (op === 'detail')
      return {
        ...memoryDetail('channel', '星河的发布渠道是内测'),
        state: { ...state, observations: 1, strength: 0.19 },
      }
    return page
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  act(() => fake.actions!.select(orion))
  const property = await screen.findByRole('button', { name: /发布渠道.*内测/ })
  expect(
    within(screen.getByRole('region', { name: '当前节点' })).getByText('开源项目'),
  ).toBeTruthy()
  expect(screen.getByText('3 次经历')).toBeTruthy()
  expect(screen.queryByText('84%')).toBeNull()
  await user.click(screen.getByRole('button', { name: '记忆历程' }))
  expect(screen.getByText('84%')).toBeTruthy()
  expect(screen.queryByText('显著性')).toBeNull()
  expect(screen.queryByText('本机召回')).toBeNull()
  expect(fake.request.mock.calls.some(([op]) => op === 'detail')).toBe(false)
  await user.click(property)
  expect(await screen.findByText('星河的发布渠道是内测')).toBeTruthy()
  expect(fake.request).toHaveBeenCalledWith('detail', { id: 'channel', offset: 0 })
  expect(screen.getByText('1 次经历')).toBeTruthy()
  await user.click(screen.getByRole('button', { name: '记忆历程' }))
  expect(screen.getByText('19%')).toBeTruthy()
  expect(screen.queryByText('84%')).toBeNull()
  await user.click(screen.getByRole('button', { name: '返回' }))
  expect(await screen.findByText('3 次经历')).toBeTruthy()
})

function memoryDetail(id: string, statement: string): Detail {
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
            validity: 'active',
            evidence: [],
            meaning: {
              title: statement,
              statement,
              topic: '',
              scope: '',
              guidance: '',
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

test('a relationship expands in place and only its statement opens the full memory', async () => {
  const user = userEvent.setup()
  const statement = '星河使用 Tauri'
  const detail = memoryDetail('fact', statement)
  fake.request.mockImplementation(async (op) => (op === 'detail' ? detail : page))
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  act(() => fake.actions!.select(orion))
  const node = await screen.findByRole('button', { name: 'Tauri' })
  const toggle = screen.getByRole('button', { name: /使用.*当前节点指向关联节点/, expanded: false })
  expect(fake.request.mock.calls.some(([op]) => op === 'detail')).toBe(false)
  const request = fake.draw.mock.lastCall?.[0].request
  node.focus()
  await user.tab({ shift: true })
  expect(document.activeElement).toBe(toggle)
  await user.keyboard('{Enter}')
  const memory = await screen.findByRole('button', { name: statement })
  expect(fake.request).toHaveBeenCalledWith('detail', { id: 'fact', offset: 0 })
  expect(fake.draw.mock.lastCall?.[0]).toMatchObject({ focus: orion, request })
  expect(toggle.getAttribute('aria-expanded')).toBe('true')
  expect(screen.queryByRole('button', { name: '返回' })).toBeNull()
  await user.click(memory)
  expect(await screen.findByRole('heading', { name: statement })).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].focus).toEqual({ kind: 'knowledge', id: 'fact' })
  await user.click(screen.getByRole('button', { name: '返回' }))
  expect(await screen.findByRole('button', { name: 'Tauri' })).toBeTruthy()
})

test('a failed relationship lookup can be closed without blocking node navigation', async () => {
  const user = userEvent.setup()
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  act(() => fake.actions!.select(orion))
  const toggle = await screen.findByRole('button', { name: /使用.*当前节点指向关联节点/ })
  fake.request.mockRejectedValueOnce(new Error('读取失败'))
  await user.click(toggle)
  expect((await screen.findByRole('alert')).textContent).toContain('读取失败')
  expect(screen.getByRole('button', { name: '重试' })).toBeTruthy()
  await user.click(toggle)
  expect(screen.queryByRole('alert')).toBeNull()
  await user.click(screen.getByRole('button', { name: 'Tauri' }))
  expect(await screen.findByRole('button', { name: '星河' })).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0].focus).toEqual(page.nodes[1].target)
})

test('a new type uses the same metadata in the list and current node section, with the original predicate in both directions', async () => {
  const movie = { kind: 'entity', id: 'movie' } as const
  fake.request.mockResolvedValue({
    nodes: [page.nodes[0], { target: movie, category: '电影', label: '远山', validity: null }],
    edges: [{ source: 'project', target: 'movie', predicate: '改编自', memory: 'first' }],
    next: null,
  })
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  act(() => fake.actions!.select(orion))
  const link = await screen.findByRole('button', { name: '远山', description: /类型：\s*电影/ })
  expect(screen.getByRole('heading', { name: /改编自\s*当前节点指向关联节点/ })).toBeTruthy()
  fireEvent.click(link)
  const current = within(await screen.findByRole('region', { name: '当前节点' }))
  expect(await current.findByText('远山')).toBeTruthy()
  expect(current.getByText('电影')).toBeTruthy()
  expect(screen.queryByRole('heading', { name: '远山' })).toBeNull()
  expect(
    await screen.findByRole('button', { name: '星河', description: /类型：\s*项目/ }),
  ).toBeTruthy()
  expect(screen.getByRole('heading', { name: /改编自\s*关联节点指向当前节点/ })).toBeTruthy()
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
  expect(await screen.findByRole('button', { name: 'Tauri' })).toBeTruthy()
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
  act(() => fake.actions!.select(orion))
  const link = await screen.findByRole('button', { name: 'Tauri' })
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
  expect(await screen.findByRole('button', { name: 'Tauri' })).toBe(link)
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

test('opening an edge source keeps its endpoints and focus, with no conversation graph request', async () => {
  const user = userEvent.setup()
  const edge = { kind: 'knowledge', id: 'fact' } as const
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
        data: { goal: '来源对话', started_at: 1, protected: false, host: 'codex' },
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
  act(() => fake.actions!.select(edge))
  expect(await screen.findByText('未保存原文')).toBeTruthy()
  const frame = fake.draw.mock.lastCall?.[0]
  expect(frame.scene.nodes).toEqual(page.nodes)
  expect(frame.focus).toEqual(edge)
  await user.click(await screen.findByRole('button', { name: '打开对话' }))
  expect(await screen.findByRole('heading', { name: '来源对话' })).toBeTruthy()
  expect(fake.draw.mock.lastCall?.[0]).toMatchObject({
    focus: edge,
    request: frame.request,
    scene: frame.scene,
  })
  expect(fake.request.mock.calls.filter(([op]) => op === 'graph_neighbors')).toHaveLength(1)
  await user.click(screen.getByRole('button', { name: '返回' }))
  expect(await screen.findByRole('heading', { name: '星河使用 Tauri' })).toBeTruthy()
})

test('overview groups connected facts and preserves the current page on return', async () => {
  const user = userEvent.setup()
  const items = Array.from({ length: 6 }, (_, i) => ({
    ...page.nodes[1],
    target: { kind: 'entity', id: 'n' + i },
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
  fake.request.mockImplementation(async (op) => (op === 'graph_overview' ? graph : page))
  mount()
  await screen.findByRole('img', { name: '记忆关系图' })
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([page.edges[0], ...edges, near])
  await user.click(screen.getByRole('button', { name: '下一组' }))
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([extra])
  act(() => fake.actions!.select(orion))
  await screen.findByRole('button', { name: 'Tauri' })
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual(page.edges)
  act(() => fake.actions!.clear())
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toEqual([extra])
  await user.click(screen.getByRole('button', { name: '上一组' }))
  expect(fake.draw.mock.lastCall?.[0].scene.edges).toHaveLength(6)
})
