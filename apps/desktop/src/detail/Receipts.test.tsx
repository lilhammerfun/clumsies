import { cleanup, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import type { Recall, Reference } from '../data/contracts'
import { Receipts } from './Receipts'

afterEach(cleanup)

const item: Reference = { id: 'memory', revision: 'first', form: 'knowledge' }
const record: Recall = {
  id: 'request',
  at: 1000,
  response: 'normal',
  reason: 'sufficient',
  allowance: { allowance_ms: 30, budget_ms: 200 },
  elapsed_us: 1500,
  offered: [item],
  used: null,
}

test.each([
  { used: null, outcome: '应用尚未说明是否采用。' },
  { used: [], outcome: '应用没有采用这些内容。' },
  { used: [item], outcome: '应用采用了其中 1 条。' },
])('检索记录区分提供与采用情况 · $outcome', ({ used, outcome }) => {
  render(<Receipts records={[{ ...record, used }]} current={item.id} open={vi.fn()} />)
  expect(screen.getByRole('article').querySelector('p')?.textContent).toBe(
    '已向智能体提供 1 条内容。' + outcome,
  )
  expect(screen.getByText('检索用时 1.5 毫秒').closest('details')?.open).toBe(false)
})

test('没有提供任何内容时说明原因', () => {
  const empty: Recall = { ...record, offered: [], reason: 'deadline' }
  render(<Receipts records={[empty]} current={item.id} open={vi.fn()} />)
  expect(screen.getByText('这次查找已到时限。')).toBeTruthy()
  expect(screen.queryByRole('button', { name: '查看具体内容' })).toBeNull()
  expect(screen.getByRole('article').textContent).not.toContain('采用')
})
