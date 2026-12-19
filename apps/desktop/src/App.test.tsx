import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { readStatus, startMemorySpace } from './data/desktop'
import type { Library } from './data/contracts'
import { App } from './App'

vi.mock('./account/SignIn', () => ({ SignIn: () => <p>登录</p> }))
vi.mock('./Workspace', async () => {
  const { FirstRun } = await import('./library/FirstRun')
  return { Workspace: () => <FirstRun settings={vi.fn()} browse={vi.fn()} /> }
})
vi.mock('./data/desktop', async (original) => ({
  ...(await original<Record<string, unknown>>()),
  readStatus: vi.fn(),
  startMemorySpace: vi.fn(),
}))

const legacy = { version: '0.21.1', server: '', system_one: null, extractor: null, library: null }
const current = { ...legacy, memory_space: true, model: null }

function launch() {
  const client = new QueryClient({ defaultOptions: { queries: { retry: false } } })
  render(
    <QueryClientProvider client={client}>
      <App />
    </QueryClientProvider>,
  )
}

afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

test('a current service goes straight to the account without a restart', async () => {
  vi.mocked(readStatus).mockResolvedValue(current)
  launch()
  await screen.findByText('登录')
  expect(startMemorySpace).not.toHaveBeenCalled()
  expect(screen.queryByRole('button', { name: '重启并继续' })).toBeNull()
})

test('an older build at the same version waits for the owner and checks status again', async () => {
  const user = userEvent.setup()
  let ready = false
  vi.mocked(readStatus).mockImplementation(async () => (ready ? current : legacy))
  vi.mocked(startMemorySpace)
    .mockRejectedValueOnce({ message: '服务仍在使用中。' })
    .mockImplementation(async () => {
      ready = true
    })
  launch()
  const button = await screen.findByRole('button', { name: '重启并继续' })
  expect(screen.getByText(/个人库将升级/)).toBeTruthy()
  expect(startMemorySpace).not.toHaveBeenCalled()
  await user.click(button)
  expect((await screen.findByRole('alert')).textContent).toBe('服务仍在使用中。')
  expect(screen.queryByText('登录')).toBeNull()
  await user.click(button)
  await screen.findByText('登录')
  expect(startMemorySpace).toHaveBeenCalledTimes(2)
})

test('a compatible service keeps working until the owner continues with model setup', async () => {
  const user = userEvent.setup()
  const library = {
    account: { library: 'owner' },
    installed_hosts: ['codex'],
    experiences: 64,
    memories: 0,
    settings: { values: { hosts: ['codex'], observe: true, keep_originals: true } },
  } as unknown as Library
  const previous = { ...legacy, memory_space: true, model_restart_required: true, library }
  let switched = false
  vi.mocked(readStatus).mockImplementation(async () =>
    switched ? { ...current, library } : previous,
  )
  vi.mocked(startMemorySpace).mockImplementation(async () => {
    switched = true
  })
  launch()
  await screen.findByText('查看 64 段对话')
  expect(screen.getByText('Codex')).toBeTruthy()
  expect(screen.queryByRole('button', { name: '重启并继续' })).toBeNull()
  await user.click(screen.getByRole('button', { name: '连接模型' }))
  expect(screen.queryByLabelText('API 密钥')).toBeNull()
  await user.click(await screen.findByRole('button', { name: '取消' }))
  expect(startMemorySpace).not.toHaveBeenCalled()
  await user.click(screen.getByRole('button', { name: '连接模型' }))
  await user.click(await screen.findByRole('button', { name: '重启并继续' }))
  await screen.findByLabelText('API 密钥')
  expect(startMemorySpace).toHaveBeenCalledTimes(1)
})
