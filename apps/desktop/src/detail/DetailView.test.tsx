import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import type { Detail, Item, Knowledge, Observed } from '../data/contracts'
import { fromItem, kindLabel } from '../space/model'
import { DetailView } from './DetailView'
import { summaryRows, usage } from './presentation'

const api = vi.hoisted(() => ({ useDetail: vi.fn(), useSource: vi.fn(), useProvided: vi.fn() }))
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

function show(page: Detail, hidden = false) {
  api.useDetail.mockReturnValue({ data: { pages: [page] } })
  const open = vi.fn()
  render(
    <DetailView
      id={page.document.id}
      source={open}
      hidden={hidden}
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

test('首屏直接核对记忆和原话，提供更正入口，匹配词按需展开', () => {
  const open = show(detail)
  const result = fromItem({ ...chat, kind: 'knowledge', predicate: 'requests', validity: 'active' })
  expect(screen.getByText(kindLabel(result))).toBeTruthy()
  expect(screen.getByRole('heading').textContent).toBe(statement)
  expect(screen.queryByText('相关对话')).toBeNull()
  expect(screen.getByRole('button', { name: '更正记忆' })).toBeTruthy()
  expect(screen.getByRole('img', { name: '生效中' })).toBeTruthy()
  expect(screen.getByText('当时的原话')).toBeTruthy()
  expect(screen.getByText('星河')).toBeTruthy()
  expect(screen.queryByText(/执行方式|口头/)).toBeNull()
  click('适用条件')
  expect(screen.getAllByText(statement)).toHaveLength(1)
  expect(screen.getByText('未指定')).toBeTruthy()
  expect(screen.queryByText(/口头/)).toBeNull()
  click('匹配词与例外')
  expect(screen.getByText('口头')).toBeTruthy()
  expect(api.useSource).toHaveBeenCalledWith(observation)
  fireEvent.click(screen.getByRole('button', { name: '打开对话' }))
  expect(open).toHaveBeenCalledWith('chat')
})

test('原文删除后显示原因，仍可打开对话且不发起原文请求', () => {
  const open = show({
    ...detail,
    observations: { items: [{ ...observation, availability: 'discarded' }], next: null },
  })
  expect(screen.getByText('原文已删除')).toBeTruthy()
  expect(screen.queryByRole('button', { name: '查看原话' })).toBeNull()
  expect(api.useSource).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: '打开对话' }))
  expect(open).toHaveBeenCalledWith('chat')
})

test('检索内容和当前版本完全相同时不再抄一遍，内容不同则保留原文', () => {
  const reference = { id: 'item', revision: 'v1', form: 'knowledge' as const }
  const record = {
    id: 'lookup',
    at: 1024,
    reason: 'sufficient' as const,
    response: 'normal' as const,
    allowance: { allowance_ms: 20, budget_ms: 30 },
    elapsed_us: 1800,
    offered: [reference],
    used: [reference],
  }
  const content = {
    text: statement,
    conditions: [],
    exceptions: [],
    partial: false,
    historical: false,
  }
  api.useProvided.mockReturnValue({ data: [{ reference, changed: false, content }] })
  show({ ...detail, recalls: { items: [record], next: null } })
  expect(api.useProvided).not.toHaveBeenCalled()
  click('检索记录')
  expect(screen.getByText('当时提供的内容与当前记忆一致')).toBeTruthy()
  expect(screen.getAllByText(statement)).toHaveLength(1)
  click('检索记录')
  api.useProvided.mockReturnValue({
    data: [{ reference, changed: false, content: { ...content, text: '当时提供的另一种表述' } }],
  })
  click('检索记录')
  expect(screen.getByText('当时提供的另一种表述')).toBeTruthy()
  expect(screen.queryByText('当时提供的内容与当前记忆一致')).toBeNull()
})

test('来源对话不带跳转，按需就地展开摘要与原文', () => {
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
  expect(screen.queryByRole('button', { name: '查看这条记忆' })).toBeNull()
  for (const label of ['对话摘要', '查看原话']) {
    const entry = screen.getByRole('button', { name: label })
    expect(entry.getAttribute('aria-expanded')).toBe('false')
  }
  expect(screen.queryByText('已列出对比表')).toBeNull()
  expect(api.useSource).not.toHaveBeenCalled()
  click('对话摘要')
  expect(screen.getByText('已列出对比表')).toBeTruthy()
  click('查看原话')
  expect(screen.getByText('当时的原话')).toBeTruthy()
  expect(open).not.toHaveBeenCalled()
})

test('限制与原话直接可见，面板不重复图谱上的关联或提供二级详情', () => {
  const item = { ...chat, id: 'other', title: '比较存储方案', kind: 'knowledge' as const }
  const current = { ...memory.current, meaning: { ...memory.current.meaning, only_here: true } }
  show({
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
    connections: [{ item, entity: project }],
  })
  expect(screen.getByText('仅限当时的对话')).toBeTruthy()
  expect(screen.getByText('当时的原话')).toBeTruthy()
  expect(screen.queryByText(item.title)).toBeNull()
  expect(screen.queryByRole('button', { name: /关联记忆|查看记忆详情|相关对话/ })).toBeNull()
  expect(api.useSource).toHaveBeenCalledWith(observation)
})

test('选择同一条记忆时从节点切到单条，原文和更正入口只保留一份', () => {
  api.useDetail.mockReturnValue({ data: { pages: [detail] } })
  const props = { id: detail.document.id, source: vi.fn(), saved: vi.fn(), removed: vi.fn() }
  const point = {
    target: { kind: 'entity' as const, id: 'p' },
    category: 'project',
    label: '星河',
    validity: null,
  }
  const instance = render(<DetailView {...props} node={{ point, choose: vi.fn() }} />)
  const evidence = screen.getByRole('blockquote')
  const action = screen.getByRole('button', { name: '更正记忆' })
  expect(screen.getByRole('region', { name: '当前节点' })).toBeTruthy()
  expect(screen.getAllByText(statement)).toHaveLength(1)
  instance.rerender(<DetailView {...props} />)
  expect(screen.getByRole('blockquote')).toBe(evidence)
  expect(screen.getByRole('button', { name: '更正记忆' })).toBe(action)
  expect(screen.queryByRole('region', { name: '当前节点' })).toBeNull()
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
  expect(screen.getByText('更正前的原话')).toBeTruthy()
  expect(screen.getByText('当时的原话')).toBeTruthy()
})

test('多条来源按需读取，仅请求正在核对的原文', () => {
  const second = { ...observation, id: 'second', availability: 'partial' as const }
  show({ ...detail, observations: { items: [observation, second], next: null } })
  expect(api.useSource).toHaveBeenCalledWith(observation)
  expect(api.useSource).not.toHaveBeenCalledWith(second)
  fireEvent.click(screen.getByRole('button', { name: '下一条来源' }))
  expect(api.useSource).toHaveBeenLastCalledWith(second)
  fireEvent.click(screen.getByRole('button', { name: '上一条来源' }))
  expect(api.useSource).toHaveBeenLastCalledWith(observation)
})

test('同一对话有不同说法时优先展示矛盾的那句话，按 Unicode 码点标出证据', () => {
  const second = { ...observation, id: 'second' }
  const current: Knowledge['current'] = {
    ...memory.current,
    validity: 'needs_clarification',
    evidence: [
      ...memory.current.evidence,
      {
        ...memory.current.evidence[0],
        observation: second.id,
        relation: 'contradicts',
        mentions: [{ participant: 0, start: 1, end: 6 }],
      },
    ],
  }
  api.useSource.mockReturnValue({
    data: { pages: [{ text: '📌React 只用在桌面端', availability: 'full' }] },
  })
  show({
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
    observations: { items: [observation, second], next: null },
  })
  expect(api.useSource).toHaveBeenCalledWith(second)
  expect(api.useSource).not.toHaveBeenCalledWith(observation)
  expect(screen.getByRole('img', { name: '有不同说法' })).toBeTruthy()
  expect(screen.getByText('与记忆不符')).toBeTruthy()
  expect(screen.getByText('React', { selector: 'mark' })).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: '上一条来源' }))
  expect(screen.queryByText('与记忆不符')).toBeNull()
  expect(screen.getByText('你的原话')).toBeTruthy()
})

test('长原话先定位到实际提及处，可展开完整上下文，部分保留的内容不套用原文坐标', () => {
  const lead = '开头\n' + '无关内容。\n'.repeat(35)
  const text = lead + 'React 只用在桌面端。'
  const current = {
    ...memory.current,
    evidence: [
      {
        ...memory.current.evidence[0],
        mentions: [{ participant: 0, start: lead.length, end: lead.length + 5 }],
      },
    ],
  }
  const page: Detail = {
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
  }
  api.useSource.mockReturnValue({ data: { pages: [{ text, availability: 'full' }] } })
  show(page)
  expect(screen.getByText('React', { selector: 'mark' })).toBeTruthy()
  expect(screen.queryByText(/开头/)).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: '展开原文' }))
  expect(screen.getByRole('blockquote').textContent).toBe(text)
  cleanup()
  api.useSource.mockReturnValue({ data: { pages: [{ text, availability: 'partial' }] } })
  show({
    ...page,
    observations: { items: [{ ...observation, availability: 'partial' }], next: null },
  })
  fireEvent.click(screen.getByRole('button', { name: '展开原文' }))
  expect(screen.getByRole('blockquote').textContent).toBe(text)
  expect(screen.queryByText('React', { selector: 'mark' })).toBeNull()
  expect(screen.getByText('只保留了部分内容。')).toBeTruthy()
})

test('收起详情时不读取原话，工具记录也需主动展开', () => {
  show(detail, true)
  expect(api.useSource).not.toHaveBeenCalled()
  cleanup()
  const event = {
    ...observation,
    observation: { ...observation.observation, actor: 'tool' as const },
  }
  show({ ...detail, observations: { items: [event], next: null } })
  expect(api.useSource).not.toHaveBeenCalled()
  click('查看工具记录')
  expect(api.useSource).toHaveBeenCalledWith(event)
})

test('撤销后可恢复，不能直接更正', () => {
  const current = { ...memory.current, validity: 'revoked' as const }
  show({
    ...detail,
    document: { ...detail.document, fact: { kind: 'knowledge', data: { ...memory, current } } },
  })
  expect(screen.getByRole('img', { name: '已撤销' })).toBeTruthy()
  expect(screen.getByRole('button', { name: '恢复使用' })).toBeTruthy()
  expect(screen.queryByRole('button', { name: '更正记忆' })).toBeNull()
})
