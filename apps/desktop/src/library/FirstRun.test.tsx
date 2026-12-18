import { cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import { FirstRun } from './FirstRun'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'

const values = vi.hoisted(() => ({ observe: false, hosts: [] as string[] }))
vi.mock('../data/library', () => ({
  useLibrary: () => ({
    api: { cancelImport: vi.fn() },
    library: { settings: { values }, memories: 0, experiences: 0 },
  }),
}))

afterEach(cleanup)

test.each([
  { observe: false, hosts: [], button: '打开记忆权限', section: 'privacy' },
  { observe: false, hosts: ['codex'], button: '打开记忆权限', section: 'privacy' },
  { observe: true, hosts: [], button: '开始接入', section: 'access' },
  { observe: true, hosts: ['codex'], button: '接入与导入', section: 'access' },
])('个人库为空时从「$button」打开 $section', ({ observe, hosts, button, section }) => {
  Object.assign(values, { observe, hosts })
  const settings = vi.fn()
  render(
    <QueryClientProvider client={new QueryClient()}>
      <FirstRun settings={settings} />
    </QueryClientProvider>,
  )
  fireEvent.click(screen.getByRole('button', { name: button }))
  expect(settings).toHaveBeenCalledWith(section)
  expect(values.observe).toBe(observe)
})
