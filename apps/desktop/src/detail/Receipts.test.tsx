import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import type { Provided, Recall, Reference } from '../data/contracts'
import { time } from '../shared/format'
import { Receipts } from './Receipts'

const { provided } = vi.hoisted(() => ({ provided: vi.fn() }))
vi.mock('../data/library', () => ({ useProvided: provided }))
afterEach(() => {
  cleanup()
  provided.mockReset()
})

const item: Reference = { id: 'memory', revision: 'first', form: 'knowledge' }
const other: Reference = { id: 'other', revision: 'other-version', form: 'knowledge' }
const record: Recall = {
  id: 'request',
  at: 1000,
  response: 'normal',
  reason: 'sufficient',
  allowance: { allowance_ms: 30, budget_ms: 200 },
  elapsed_us: 1500,
  offered: [other, item],
  used: null,
}

const updated: Provided = {
  reference: item,
  changed: true,
  adopted: null,
  item: {
    id: item.id,
    version: 'now',
    kind: 'knowledge',
    at: 1001,
    topic: '技术关系',
    title: '星河使用 PostgreSQL',
    description: '',
    previous: null,
    scope: null,
    only_here: false,
    protected: false,
    support: 1,
    origin: 'corrected',
    validity: 'active',
  },
  content: {
    text: '星河使用 HawDB',
    historical: false,
    partial: false,
    conditions: [],
    exceptions: [],
    application: null,
    scope: null,
    only_here: false,
    via: null,
  },
}

function latest() {
  return screen.getByRole('button', { name: '检索记录' })
}

test.each([
  { used: null, outcome: '采用情况未知' },
  { used: [], outcome: '未采用' },
  { used: [other], outcome: '未采用' },
  { used: [{ ...item, revision: 'now' }], outcome: '未采用' },
  { used: [item], outcome: '已采用' },
])('首行仅按当时提供的当前记忆版本判断采用情况 $outcome', ({ used, outcome }) => {
  render(<Receipts records={[{ ...record, used }]} current={item.id} />)
  expect(latest().textContent).toContain(outcome)
  expect(latest().textContent).toContain(time(record.at, true))
  expect(latest().getAttribute('aria-expanded')).toBe('false')
  expect(provided).not.toHaveBeenCalled()
})

test('对话只统计提供条数，避免将摘要的采用状态套到对话上', () => {
  const episode: Reference = { ...item, form: 'episode' }
  render(
    <Receipts
      records={[{ ...record, offered: [episode, other], used: [episode] }]}
      current={item.id}
    />,
  )
  expect(latest().textContent).toContain('提供 2 条')
  expect(latest().textContent).not.toContain('采用')
})

test('同一条检索关联另一条记忆时，切换记忆仍需重新展开', () => {
  provided.mockReturnValue({ data: [updated] })
  const view = render(<Receipts records={[record]} current={item.id} />)
  fireEvent.click(latest())
  expect(screen.getByText('星河使用 HawDB')).toBeTruthy()
  provided.mockClear()
  view.rerender(<Receipts records={[record]} current={other.id} />)
  expect(latest().getAttribute('aria-expanded')).toBe('false')
  expect(screen.queryByText('星河使用 HawDB')).toBeNull()
  expect(provided).not.toHaveBeenCalled()
})

test('未提供时显示原因，核对检索时间不读取内容', () => {
  const empty: Recall = { ...record, offered: [], reason: 'deadline' }
  render(<Receipts records={[empty]} current={item.id} />)
  expect(latest().textContent).toContain('检索超时')
  expect(latest().textContent).not.toContain('采用')
  fireEvent.click(latest())
  for (const value of ['本机用时 1.5 毫秒', '分配 30 毫秒', '上限 200 毫秒'])
    expect(screen.getByText(value)).toBeTruthy()
  expect(provided).not.toHaveBeenCalled()
})

test.each([
  { content: updated.content, label: '星河使用 HawDB' },
  { content: null, label: '无法核对当时提供的版本。' },
])('直接展开当时提供的内容，不替换为后来更正的版本 $label', ({ content, label }) => {
  provided.mockReturnValue({ data: [{ ...updated, content }] })
  render(<Receipts records={[record]} current={item.id} />)
  fireEvent.click(latest())
  expect(provided).toHaveBeenCalledWith(record.id)
  expect(screen.getByText(label)).toBeTruthy()
  expect(screen.getByText('之后已更新')).toBeTruthy()
  expect(screen.queryByText('星河使用 PostgreSQL')).toBeNull()
  expect(screen.getAllByRole('button')).toHaveLength(1)
  fireEvent.click(latest())
  expect(screen.queryByText(label)).toBeNull()
})

test('优先核对当前记忆，保留片段、项目、匹配条件和例外', () => {
  const content = {
    ...updated.content!,
    partial: true,
    historical: true,
    application: { status: 'projects', projects: [{ name: '星河', kind: 'project' }] },
    conditions: [['数据库', '存储']],
    exceptions: ['演示'],
  }
  provided.mockReturnValue({
    data: [
      { ...updated, reference: other, content: { ...updated.content, text: '其他记忆' } },
      { ...updated, content },
    ],
  })
  render(<Receipts records={[{ ...record, used: [other] }]} current={item.id} />)
  fireEvent.click(latest())
  expect(screen.getAllByRole('blockquote').map((quote) => quote.textContent)).toEqual([
    '星河使用 HawDB',
    '其他记忆',
  ])
  for (const value of ['历史版本', '片段', '适用项目 星河', '需包含“数据库”或“存储”', '不适用于 演示'])
    expect(screen.getByText(value)).toBeTruthy()
})

test('按需加载更早记录，只读取单独展开的回执，隐藏时卸载', () => {
  const older = { ...record, id: 'prior', at: 0 }
  const props = { records: [record, older], current: item.id, more: <button>再加载一页</button> }
  provided.mockReturnValue({ data: [updated] })
  const view = render(<Receipts {...props} />)
  fireEvent.click(screen.getByRole('button', { name: '更早的检索记录' }))
  expect(screen.getByRole('button', { name: '再加载一页' })).toBeTruthy()
  expect(provided).not.toHaveBeenCalled()
  fireEvent.click(screen.getByRole('button', { name: '检索记录 ' + time(older.at, true) }))
  expect(provided).toHaveBeenCalledWith(older.id)
  expect(provided).not.toHaveBeenCalledWith(record.id)
  expect(screen.getByText('星河使用 HawDB')).toBeTruthy()
  view.rerender(<Receipts {...props} hidden />)
  expect(screen.queryByText('星河使用 HawDB')).toBeNull()
})
