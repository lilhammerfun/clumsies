import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import type { MemoryState } from '../data/contracts'
import { MemoryHistory } from './Memory'

afterEach(cleanup)

function inspect(fields: Partial<MemoryState> = {}, entityName?: string) {
  const state: MemoryState = {
    first_observed_at: 0,
    last_observed_at: 120000,
    last_recalled_at: 60000,
    observations: 2,
    strength: 0.83,
    half_life_days: 19,
    salience: 0.61,
    ...fields,
  }
  render(<MemoryHistory state={state} entityName={entityName} />)
}

test('recall is ordered by time and stays distinct from observed experiences', () => {
  inspect()
  expect(screen.getByRole('heading', { name: '记忆历程' })).toBeTruthy()
  expect(screen.queryByRole('button')).toBeNull()
  const timeline = screen.getByRole('list', { name: '提及与召回' })
  expect(
    within(timeline)
      .getAllByRole('listitem')
      .map((item) => item.firstChild?.textContent),
  ).toEqual(['最近提及', '本机召回', '首次提及'])
  for (const value of ['2 次经历', '83%', '61%', '19 天'])
    expect(screen.getByText(value)).toBeTruthy()
})

test('the entity heading identifies its timeline and metrics when the name is truncated', () => {
  const name = 'React Native Desktop Components and Accessibility Guidelines'
  inspect({}, name)
  const region = within(screen.getByRole('region', { name: name + ' 的记忆历程' }))
  expect(region.getByRole('heading', { name: name + ' 的记忆历程' })).toBeTruthy()
  expect(region.getByTitle(name).textContent).toBe(name)
  expect(region.getByText('2 次经历')).toBeTruthy()
  expect(region.getByRole('list', { name: '提及与召回' })).toBeTruthy()
  expect(region.getByText('83%')).toBeTruthy()
})

test('each history ring references its own themed gradient', () => {
  inspect()
  inspect({}, '星河')
  const ids = new Set<string>()
  for (const [value, colors] of [
    ['83%', ['cyan', 'blue']],
    ['61%', ['violet', 'pink']],
  ] as const) {
    for (const metric of screen.getAllByText(value)) {
      const gradient = metric.querySelector('linearGradient')!
      ids.add(gradient.id)
      expect(metric.querySelector('circle[stroke-dasharray]')?.getAttribute('stroke')).toBe(
        `url(#${gradient.id})`,
      )
      expect(
        Array.from(gradient.querySelectorAll('stop'), (stop) => stop.getAttribute('stop-color')),
      ).toEqual(colors.map((color) => `var(--flow-${color})`))
    }
  }
  expect(ids.size).toBe(4)
})

test('one displayed minute uses one mention, and measured zero stays visible', () => {
  inspect({ last_observed_at: 10, last_recalled_at: null, salience: 0, half_life_days: 0.01 })
  expect(screen.queryByText('首次提及')).toBeNull()
  expect(screen.getByText('最近提及')).toBeTruthy()
  expect(screen.queryByText('本机召回')).toBeNull()
  expect(screen.getByText('0%').querySelector('circle[stroke-dasharray]')).toBeNull()
  expect(screen.getByText('14.4 分钟')).toBeTruthy()
})

test('a state without observations still shows strength and half-life', () => {
  inspect({
    observations: 0,
    first_observed_at: null,
    last_observed_at: null,
    last_recalled_at: null,
    salience: null,
    half_life_days: 0.5,
  })
  expect(screen.queryByRole('list')).toBeNull()
  expect(screen.queryByText('显著性')).toBeNull()
  expect(screen.getByText('83%')).toBeTruthy()
  expect(screen.getByText('12 小时')).toBeTruthy()
})

test('the same retrieval timestamp appears only in the receipt, other recalls stay visible', () => {
  const state = {
    first_observed_at: null,
    last_observed_at: 1000,
    last_recalled_at: 5000,
    strength: 0.5,
    half_life_days: 3,
    observations: 1,
    salience: null,
  }
  const view = render(<MemoryHistory state={state} shownRecall={5000} />)
  expect(screen.queryByText('本机召回')).toBeNull()
  expect(screen.getByText('最近提及')).toBeTruthy()
  view.rerender(<MemoryHistory state={state} shownRecall={2000} />)
  expect(screen.getByText('本机召回')).toBeTruthy()
})
