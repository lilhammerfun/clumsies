import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, render, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { readStatus, startMemorySpace } from './data/desktop'
import { App } from './App'

vi.mock('./account/SignIn', () => ({ SignIn: () => <p>登录</p> }))
vi.mock('./data/desktop', async (original) => ({
  ...(await original<Record<string, unknown>>()),
  readStatus: vi.fn(),
  startMemorySpace: vi.fn(),
}))

const legacy = { version: '0.21.1', server: '', system_one: null, extractor: null, library: null }
const current = { ...legacy, memory_space: true }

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
