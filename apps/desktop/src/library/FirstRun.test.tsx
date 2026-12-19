import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { QueryClient, QueryClientProvider } from '@tanstack/react-query'
import type { ModelStatus } from '../data/contracts'
import { FirstRun } from './FirstRun'

const session = vi.hoisted(() => ({
  api: { request: vi.fn(), connect: vi.fn(), cancelImport: vi.fn() },
  refresh: vi.fn(),
  pending: vi.fn(),
  status: { model: null as ModelStatus | null, system_one: 'https://judge.example' },
  library: {
    experiences: 0,
    memories: 0,
    installed_hosts: [] as string[],
    settings: {
      version: 'v1',
      values: {
        observe: true,
        keep_originals: true,
        external_analysis: true,
        hosts: [] as string[],
      },
    },
  },
}))
vi.mock('../data/library', () => ({ useLibrary: () => session, useGraphSearch: session.pending }))

const checked = {
  ticket: 'test-only',
  model: 'deepseek-flash',
  origin: 'https://api.deepseek.com',
  conversations: 3,
  messages: 7,
}
function mount() {
  const settings = vi.fn()
  const browse = vi.fn()
  render(
    <QueryClientProvider client={new QueryClient()}>
      <FirstRun settings={settings} browse={browse} />
    </QueryClientProvider>,
  )
  return { settings, browse }
}

beforeEach(() => {
  session.library.experiences = 0
  session.library.memories = 0
  session.library.installed_hosts = []
  Object.assign(session.library.settings.values, { hosts: [], observe: true, keep_originals: true })
  session.status.model = null
})
afterEach(() => {
  delete document.documentElement.dataset.preview
  cleanup()
  vi.resetAllMocks()
})

test.each(['codex', 'claude'])('connect %s in the card, only after confirmation', async (host) => {
  const user = userEvent.setup()
  mount()
  await user.click(screen.getByRole('button', { name: host === 'codex' ? 'Codex' : 'Claude Code' }))
  expect(session.api.connect).not.toHaveBeenCalled()
  await user.click(await screen.findByRole('button', { name: '允许接入' }))
  expect(session.api.connect).toHaveBeenCalledWith(session.library.settings, host, true)
  await waitFor(() => expect(session.refresh).toHaveBeenCalled())
})

test.each(['observe', 'keep_originals'])('does not grant %s implicitly', (field) => {
  Object.assign(session.library.settings.values, { [field]: false })
  const { settings } = mount()
  fireEvent.click(screen.getByRole('button', { name: '打开记忆权限' }))
  expect(settings).toHaveBeenCalledWith('privacy')
  expect(session.api.request).not.toHaveBeenCalled()
})

test('checks the installed host, not just the grant', () => {
  session.library.settings.values.hosts = ['codex']
  mount()
  expect(screen.getByRole('button', { name: '重连 Codex' })).toBeTruthy()
  expect(screen.queryByRole('button', { name: '管理接入' })).toBeNull()
})

test.each([false, true])(
  'feedback and recorded conversations do not skip model setup, history %s',
  async (history) => {
    session.library.experiences = 64
    session.library.settings.values.hosts = ['codex']
    session.library.installed_hosts = ['codex']
    const user = userEvent.setup()
    session.api.request.mockResolvedValueOnce(checked).mockResolvedValueOnce(null)
    const { browse } = mount()
    await user.click(screen.getByRole('button', { name: '查看对话' }))
    expect(browse).toHaveBeenCalledWith('experiences')
    await user.click(screen.getByRole('button', { name: '连接模型' }))
    expect(session.api.request).not.toHaveBeenCalled()
    const field = await screen.findByLabelText('API 密钥')
    expect(field.getAttribute('type')).toBe('password')
    await user.type(field, 'temporary-test')
    await user.click(screen.getByRole('button', { name: '测试连接' }))
    const choice = await screen.findByRole('switch', { name: '同时处理已有的 3 段对话' })
    expect(choice.getAttribute('aria-checked')).toBe('false')
    expect(screen.getByText(/包含 7 条/)).toBeTruthy()
    expect(session.api.request).toHaveBeenCalledTimes(1)
    expect(session.api.request).toHaveBeenCalledWith('check_model', {
      source: 'manual',
      url: 'https://api.deepseek.com/chat/completions',
      model: 'deepseek-flash',
      api_key: 'temporary-test',
    })
    if (history) await user.click(choice)
    await user.click(
      screen.getByRole('button', { name: history ? '启用并处理已有对话' : '仅处理新消息' }),
    )
    expect(session.api.request).toHaveBeenLastCalledWith('connect_model', {
      ticket: checked.ticket,
      include_history: history,
    })
    expect(session.refresh).toHaveBeenCalled()
    await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  },
)

test('a failed test never enables a provider', async () => {
  const user = userEvent.setup()
  session.api.request.mockRejectedValueOnce({ message: '模型未返回有效关系' })
  mount()
  await user.click(screen.getByRole('button', { name: '连接模型' }))
  await user.type(await screen.findByLabelText('API 密钥'), 'example')
  await user.click(screen.getByRole('button', { name: '测试连接' }))
  expect((await screen.findByRole('alert')).textContent).toContain('模型未返回有效关系')
  expect(screen.queryByRole('switch')).toBeNull()
  expect(session.api.request).toHaveBeenCalledTimes(1)
})

test('progress and retry remain available before the first active fact', async () => {
  session.library.installed_hosts = ['codex']
  session.status.model = {
    origin: 'http://localhost',
    model: 'local',
    environment: false,
    connected: true,
    pending: 2,
    failed: 1,
  }
  const { settings } = mount()
  expect(screen.getByText(/还剩 2 条/)).toBeTruthy()
  fireEvent.click(screen.getByRole('button', { name: '管理模型' }))
  expect(settings).toHaveBeenCalledWith('model')
  fireEvent.click(screen.getByRole('button', { name: '重试' }))
  await waitFor(() =>
    expect(session.api.request).toHaveBeenCalledWith('retry_extraction', { version: 'v1' }),
  )
})

function ready() {
  session.library.experiences = 3
  session.library.installed_hosts = ['codex']
  session.status.model = {
    origin: 'http://127.0.0.1:8081',
    model: 'local',
    environment: false,
    connected: true,
    pending: 0,
    failed: 0,
  }
}

test('the first pending suggestion can be inspected without inventing an edge', async () => {
  ready()
  session.library.memories = 1
  session.pending.mockReturnValue({ data: { pages: [{ results: { items: [{ id: 'one' }] } }] } })
  const { browse } = mount()
  await userEvent.click(screen.getByRole('button', { name: '查看待确认的记忆' }))
  expect(session.pending).toHaveBeenCalledWith('', 'pending', true)
  expect(browse).toHaveBeenCalledWith('pending')
})

test('a later history request must preview the scope and confirm the latest snapshot', async () => {
  ready()
  const user = userEvent.setup()
  session.api.request
    .mockResolvedValueOnce({ conversations: 3, messages: 6, snapshot: 'old' })
    .mockRejectedValueOnce({ message: '请重新确认' })
    .mockResolvedValueOnce({ conversations: 2, messages: 4, snapshot: 'new' })
    .mockResolvedValueOnce(null)
  mount()
  expect(session.api.request).not.toHaveBeenCalled()
  await user.click(screen.getByRole('button', { name: '处理已有对话' }))
  expect(await screen.findByText(/3 段对话中的 6 条/)).toBeTruthy()
  expect(session.api.request).toHaveBeenCalledTimes(1)
  expect(session.api.request).toHaveBeenCalledWith('preview_history')
  await user.click(screen.getByRole('button', { name: '开始处理' }))
  expect((await screen.findByRole('alert')).textContent).toContain('请重新确认')
  expect(screen.getByRole('button', { name: '开始处理' }).hasAttribute('disabled')).toBe(true)
  await user.click(screen.getByRole('button', { name: '重试' }))
  expect(await screen.findByText(/2 段对话中的 4 条/)).toBeTruthy()
  expect(session.api.request).toHaveBeenCalledTimes(3)
  await user.click(screen.getByRole('button', { name: '开始处理' }))
  expect(session.api.request).toHaveBeenLastCalledWith('process_history', { snapshot: 'new' })
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
})

test('returning from the test preserves the model name but clears the key and consent', async () => {
  const user = userEvent.setup()
  session.api.request.mockResolvedValueOnce(checked)
  mount()
  await user.click(screen.getByRole('button', { name: '连接模型' }))
  const model = await screen.findByLabelText('模型名称')
  await user.clear(model)
  await user.type(model, 'custom-model')
  await user.type(screen.getByLabelText('API 密钥'), 'temporary')
  await user.click(screen.getByRole('button', { name: '测试连接' }))
  await user.click(await screen.findByRole('switch'))
  await user.click(screen.getByRole('button', { name: '返回' }))
  expect((await screen.findByLabelText<HTMLInputElement>('模型名称')).value).toBe('custom-model')
  expect(screen.getByLabelText<HTMLInputElement>('API 密钥').value).toBe('')
  await user.click(screen.getByRole('button', { name: '取消' }))
  expect(session.api.request).toHaveBeenCalledTimes(1)
})

test('browser previews cannot accept credentials or start model requests', async () => {
  document.documentElement.dataset.preview = 'true'
  mount()
  await userEvent.click(screen.getByRole('button', { name: '连接模型' }))
  expect((await screen.findByLabelText<HTMLInputElement>('API 密钥')).disabled).toBe(true)
  const submit = screen.getByRole<HTMLButtonElement>('button', { name: '测试连接' })
  expect(submit.disabled).toBe(true)
  fireEvent.submit(submit.form!)
  expect(session.api.request).not.toHaveBeenCalled()
})
