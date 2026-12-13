import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import type { Preferences } from '../data/contracts'
import { Budget } from './Recall'

afterEach(cleanup)
const values: Preferences = {
  budget_ms: 300,
  observe: true,
  recall: true,
  keep_originals: true,
  sync: true,
  hosts: [],
  sync_originals: false,
  quote_originals: false,
  local_models: false,
  external_analysis: false,
  auto_release: false,
}

test('拒绝越界和非整数上限，允许暂停检索且不更改自动清理开关', () => {
  const update = vi.fn()
  render(<Budget values={values} update={update} busy={false} />)
  const input = screen.getByRole('spinbutton', { name: '检索时间上限' })
  const save = screen.getByRole('button', { name: '保存上限' }) as HTMLButtonElement
  expect(save.disabled).toBe(true)
  for (const value of ['', '-1', '0.4', '60001']) {
    fireEvent.change(input, { target: { value } })
    expect(save.disabled).toBe(true)
    expect(screen.getByRole('alert').textContent).toContain('整数')
  }
  expect(update).not.toHaveBeenCalled()
  for (const value of ['0', '225', '60000']) {
    fireEvent.change(input, { target: { value } })
    fireEvent.click(save)
    expect(update).toHaveBeenLastCalledWith({ budget_ms: Number(value) })
  }
})
