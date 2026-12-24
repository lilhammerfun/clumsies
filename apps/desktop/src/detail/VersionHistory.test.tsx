import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import type { Revision } from '../data/contracts'
import { time } from '../shared/format'
import { VersionHistory } from './VersionHistory'

afterEach(cleanup)

const revision: Revision = {
  id: 'one',
  at: 1000,
  origin: 'explicit',
  validity: 'superseded',
  evidence: [],
  meaning: {
    title: '星河的数据库',
    topic: '技术关系',
    statement: '星河的数据库是 SQLite',
    guidance: '星河的数据库是 SQLite',
    rationale: '',
    scope: '相关实体',
    only_here: false,
    conditions: [],
    exceptions: [],
    claim: {
      predicate: 'database_is',
      participants: [
        { role: 'subject', entity: { kind: 'project', name: '星河' } },
        { role: 'object', entity: { kind: 'technology', name: 'SQLite' } },
      ],
      application: { status: 'projects', projects: [{ kind: 'project', name: '星河' }] },
    },
  },
}

test('补录历史能看到旧结束时间和补录日期，不会把旧区间当成当前版本', () => {
  const previous = { valid_at: 1000, recorded_at: 2000, invalid_at: 300000, expired_at: 400000 }
  const now = { ...previous, invalid_at: 120000, expired_at: 520000 }
  render(<VersionHistory revisions={[{ ...revision, period: now, earlier_periods: [previous] }]} />)
  fireEvent.click(screen.getByRole('button', { name: '版本记录' }))
  expect(screen.getByText('星河')).toBeTruthy()
  expect(screen.getByText(/生效于/).textContent).toContain(time(now.invalid_at, true))
  const before = screen.getByText(/此前记录的结束时间/).textContent
  expect(before).toContain(time(previous.invalid_at, true))
  expect(before).toContain(time(now.expired_at, true))
})

test('没有时间信息的旧库不显示推测的结束时间', () => {
  render(<VersionHistory revisions={[revision]} />)
  expect(screen.queryByText(revision.meaning.statement)).toBeNull()
  fireEvent.click(screen.getByRole('button', { name: '版本记录' }))
  expect(screen.getByText(revision.meaning.statement)).toBeTruthy()
  expect(screen.queryByText(/生效于|结束时间/)).toBeNull()
})

test('区分后续事实取代与本人撤销', () => {
  const period = { valid_at: 1000, recorded_at: 2000, invalid_at: 300000, expired_at: 400000 }
  const before = { ...revision, period, validity: 'revoked' as const }
  render(<VersionHistory revisions={[before, { ...before, id: 'two', replaced: true }]} />)
  fireEvent.click(screen.getByRole('button', { name: '版本记录' }))
  expect(screen.getByText('已被后续陈述取代')).toBeTruthy()
  expect(screen.getByText(/失效于/).textContent).toContain(time(period.valid_at, true))
  expect(screen.getByText(/撤销于/).textContent).toContain(time(period.valid_at, true))
})

test('同一分钟内更正不显示相同的起止时间', () => {
  const period = { valid_at: 1000, recorded_at: 1000, invalid_at: 2000, expired_at: null }
  render(<VersionHistory revisions={[{ ...revision, period }]} />)
  fireEvent.click(screen.getByRole('button', { name: '版本记录' }))
  expect(screen.getByText(/生效于/).textContent).toContain('不足 1 分钟')
})
