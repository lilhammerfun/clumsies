import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { Portrait } from './Portrait'

const values = vi.hoisted(() => ({ observe: false, hosts: [] as string[] }))
vi.mock('../data/library', () => ({
  useLibrary: () => ({ library: { settings: { values }, experiences: 0 } }),
  usePreview: () => ({ data: { items: [] } }),
}))

afterEach(cleanup)

test.each([
  { observe: false, hosts: [], button: '打开记忆权限', section: 'privacy' },
  { observe: false, hosts: ['codex'], button: '打开记忆权限', section: 'privacy' },
  { observe: true, hosts: [], button: '开始接入', section: 'access' },
  { observe: true, hosts: ['codex'], button: '接入与导入', section: 'access' },
])('画像为空时从「$button」打开 $section', ({ observe, hosts, button, section }) => {
  Object.assign(values, { observe, hosts })
  const settings = vi.fn()
  render(<Portrait open={vi.fn()} navigate={vi.fn()} settings={settings} />)
  fireEvent.click(screen.getByRole('button', { name: button }))
  expect(settings).toHaveBeenCalledWith(section)
  expect(values.observe).toBe(observe)
})
