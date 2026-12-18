import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Detail, Item, Knowledge, Observed } from '../data/contracts'
import { fromItem, kindLabel } from '../space/model'
import { DetailView } from './DetailView'
import { relatedItems, summaryRows, usage } from './presentation'

const api = vi.hoisted(() => ({ useDetail: vi.fn(), useSource: vi.fn() }))
vi.mock('../data/library', () => api)

const project = { name: '星河', kind: 'project' }
const statement = '比较方案时先给出对比表'
const memory: Knowledge = {
  retention: { protected: false },
  history: [],
  current: {
    id: 'v1',
    at: 1000,
    origin: 'explicit',
    validity: 'active',
    evidence: [
      { experience: 'chat', observation: 'obs', relation: 'supports', qualification: null },
    ],
    meaning: {
      statement,
      guidance: '先列出对比表，再说明差异。',
      title: statement,
      topic: '表达方式',
      rationale: statement + '。',
      only_here: false,
      scope: '比较方案',
      conditions: [['比较', '对比']],
      exceptions: ['口头'],
      claim: {
        predicate: 'requests',
        participants: [],
        application: { status: 'unspecified', observed_in: project },
      },
    },
  },
}
const observation: Observed = {
  id: 'obs',
  version: '1',
  availability: 'full',
  original_version: 'raw',
  observation: {
    actor: 'user',
    source: { host: 'codex' },
    experience: 'chat',
    seen_at: 1000,
    occurred_at: null,
    feedback: [],
    observed_in: project,
  },
}
const chat: Item = {
  id: 'chat',
  version: '1',
  kind: 'experience',
  title: statement,
  at: 1000,
  topic: 'codex',
  description: '',
  previous: null,
  scope: null,
  only_here: false,
  protected: false,
  support: 0,
  origin: null,
  validity: null,
}
const detail: Detail = {
  document: {
    id: 'item',
    version: '1',
    changed_at: 1000,
    fact: { kind: 'knowledge', data: memory },
  },
  episode: null,
  related: { items: [{ item: chat, relation: 'supports', event: 'obs' }], next: null },
  observations: { items: [observation], next: null },
  recalls: { items: [], next: null },
}

function show(page: Detail) {
  api.useDetail.mockReturnValue({ data: { pages: [page] } })
  const open = vi.fn()
  render(
    <DetailView
      id={page.document.id}
      open={open}
      previous={null}
      saved={vi.fn()}
      removed={vi.fn()}
    />,
  )
  return open
}
function click(name: string) {
  const button = screen.getByRole('button', { name })
  expect(button.classList.contains('rounded-item')).toBe(true)
  fireEvent.click(button)
}

beforeEach(() => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      disconnect() {}
    },
  )
  api.useSource.mockReturnValue({ data: { pages: [{ text: '当时的原话', availability: 'full' }] } })
})
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

test('首屏只保留记忆内容和必要限制，来源和匹配词各自按需展开', () => {
  const open = show(detail)
  const result = fromItem({ ...chat, kind: 'knowledge', predicate: 'requests', validity: 'active' })
  expect(screen.getByText(kindLabel(result))).toBeTruthy()
  expect(screen.getByRole('heading').textContent).toBe(statement)
  expect(screen.queryByText('相关对话')).toBeNull()
  expect(screen.queryByText(/星河|执行方式|口头/)).toBeNull()
  click('适用条件')
  expect(screen.getAllByText(statement)).toHaveLength(1)
  expect(screen.getByText('未指定')).toBeTruthy()
  expect(screen.queryByText(/口头/)).toBeNull()
  click('匹配词与例外')
  expect(screen.getByText('口头')).toBeTruthy()
  expect(api.useSource).not.toHaveBeenCalled()
  click('查看原话')
  expect(api.useSource).toHaveBeenCalledWith(observation)
  expect(screen.getByText('当时的原话')).toBeTruthy()
  click('打开对话')
  expect(open).toHaveBeenCalledWith('chat', 'experience')
})

test('原文删除后显示原因，仍可打开对话且不发起原文请求', () => {
  const open = show({
    ...detail,
    observations: { items: [{ ...observation, availability: 'discarded' }], next: null },
  })
  expect(screen.getByText('原文已删除')).toBeTruthy()
  expect(screen.queryByRole('button', { name: '查看原话' })).toBeNull()
  expect(api.useSource).not.toHaveBeenCalled()
  click('打开对话')
  expect(open).toHaveBeenCalledWith('chat', 'experience')
})

test('对话只显示一次标题，先给出关联记忆，再按需查看摘要和原文', () => {
  const item = { ...chat, id: 'fact', kind: 'knowledge' as const }
  const open = show({
    ...detail,
    document: {
      ...detail.document,
      id: chat.id,
      fact: {
        kind: 'experience',
        data: { goal: statement, host: 'codex', started_at: 1000, protected: false },
      },
    },
    episode: { goal: statement, action: null, outcome: '已列出对比表', feedback: null },
    related: { items: [{ item, relation: 'supports', event: 'obs' }], next: null },
  })
  expect(screen.getByRole('heading', { level: 2 }).textContent).toBe(statement)
  expect(screen.getAllByText(statement)).toHaveLength(1)
  const buttons = screen.getAllByRole('button')
  const related = screen.getByRole('button', { name: '查看这条记忆' })
  for (const label of ['对话摘要', '查看原话']) {
    const entry = screen.getByRole('button', { name: label })
    expect(buttons.indexOf(related)).toBeLessThan(buttons.indexOf(entry))
    expect(entry.getAttribute('aria-expanded')).toBe('false')
  }
  expect(screen.queryByText('已列出对比表')).toBeNull()
  expect(api.useSource).not.toHaveBeenCalled()
  click('查看这条记忆')
  expect(open).toHaveBeenCalledWith('fact', 'knowledge')
})

test('记忆的使用限制直接可见，关联和原话各自展开', () => {
  const item = { ...chat, id: 'other', title: '比较存储方案', kind: 'knowledge' as const }
  const current = { ...memory.current, meaning: { ...memory.current.meaning, only_here: true } }
  show({
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
    connections: [{ item, entity: project }],
  })
  expect(screen.getByText('仅限当时的对话')).toBeTruthy()
  expect(screen.queryByText(item.title)).toBeNull()
  click('关联记忆')
  expect(screen.getByText('星河')).toBeTruthy()
  expect(screen.getByRole('button', { name: item.title })).toBeTruthy()
  expect(api.useSource).not.toHaveBeenCalled()
})

test('展开关联即可读到共同对象、不同的摘要、来源和状态，不请求额外详情', () => {
  const item = {
    ...chat,
    id: 'other',
    kind: 'knowledge' as const,
    origin: 'inferred' as const,
    title: '存储方案',
    description: '星河使用本机数据库',
    support: 2,
  }
  const other = {
    ...item,
    id: 'second',
    title: '星河已切换数据库',
    description: '星河已切换数据库。',
    validity: 'superseded' as const,
    support: 1,
  }
  const open = show({
    ...detail,
    connections: [
      { item, entity: project },
      { item: other, entity: project },
    ],
  })
  click('关联记忆')
  expect(screen.getAllByText('星河')).toHaveLength(1)
  expect(screen.getAllByText('根据对话推断')).toHaveLength(1)
  expect(screen.getAllByText(/更新$/)).toHaveLength(1)
  expect(screen.getByText(item.description)).toBeTruthy()
  expect(screen.getByText('2 段对话支持')).toBeTruthy()
  expect(screen.getByText('旧版本')).toBeTruthy()
  expect(screen.queryByText(other.description)).toBeNull()
  expect(open).not.toHaveBeenCalled()
  expect(api.useSource).not.toHaveBeenCalled()
  click(other.title)
  expect(open).toHaveBeenCalledWith(other.id, 'knowledge')
})

test('有项目来源的要求不会被标成仅限该项目，撤销或限定后隐藏缩小范围操作', () => {
  expect(usage(memory)).toMatchObject({ limit: '', canNarrow: true })
  const current = memory.current
  const narrowed = { ...current, meaning: { ...current.meaning, only_here: true } }
  expect(usage({ ...memory, current: narrowed })).toMatchObject({
    limit: '仅限当时的对话',
    canNarrow: false,
  })
  expect(usage({ ...memory, current: { ...current, validity: 'revoked' } })).toMatchObject({
    warning: '已撤销',
    canNarrow: false,
  })
  const claim = {
    predicate: 'prefers',
    participants: [],
    application: { status: 'projects' as const, projects: [project] },
  }
  const bound = { ...current, meaning: { ...current.meaning, claim } }
  expect(usage({ ...memory, current: bound }).limit).toBe('仅限 星河')
})

test('关联按记录标识去重，保留同名记忆，隐藏自己和已有来源', () => {
  const item = { ...chat, kind: 'knowledge' as const, id: 'other' }
  const connections = [chat, item, { ...item, id: 'same-name' }, { ...item, id: 'item' }].map(
    (item) => ({ item, entity: project }),
  )
  const explicit = { item, event: 'obs', relation: 'qualifies' as const }
  const page = { ...detail, connections }
  const next = { ...detail, related: { items: [explicit], next: null } }
  const links = relatedItems([page, next])
  expect(links.map((l) => l.item.id)).toEqual(['other', 'same-name'])
  expect(links[0]).toEqual(explicit)
})

test('对话摘要略过已作为标题的目标和重复结果', () => {
  expect(
    summaryRows('选哪一个？', {
      goal: '选哪一个？',
      action: '比较两个方案',
      outcome: '选择方案 A。',
      feedback: '选择方案 A',
    }),
  ).toEqual([
    { label: '行动', text: '比较两个方案' },
    { label: '结果', text: '选择方案 A。' },
  ])
})

test('更正前的原话继续可查，不作为当前陈述的直接证据', () => {
  const current = { ...memory.current, origin: 'corrected' as const, at: 2000 }
  show({
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
    related: { items: [{ item: chat, relation: 'qualifies', event: 'obs' }], next: null },
  })
  click('查看原话')
  expect(screen.getByText('更正前的原话')).toBeTruthy()
  expect(screen.getByText('当时的原话')).toBeTruthy()
})

test('多条来源按需读取，尚未展开的原文不查询', () => {
  const second = { ...observation, id: 'second', availability: 'partial' as const }
  show({ ...detail, observations: { items: [observation, second], next: null } })
  click('记忆来源')
  expect(api.useSource).not.toHaveBeenCalled()
  click('查看保留的片段')
  expect(api.useSource).toHaveBeenCalledWith(second)
  expect(api.useSource).not.toHaveBeenCalledWith(observation)
})
