import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import { SignIn } from './SignIn'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
})

test('注册前检查密码，拒绝后允许保留用户名重试', async () => {
  const user = userEvent.setup()
  const server = 'http://127.0.0.1:8080'
  const done = vi.fn().mockResolvedValue(undefined)
  const request = vi.mocked(invoke)
  request.mockRejectedValueOnce({ message: '暂时无法访问服务器' }).mockResolvedValueOnce({})
  render(<SignIn server={server} notice="" done={done} />)
  await user.click(screen.getByRole('button', { name: '创建个人账号' }))
  await user.type(screen.getByLabelText('用户名'), 'alice')
  const password = screen.getByLabelText('密码')
  const submit = () => user.click(screen.getByRole('button', { name: '创建并登录' }))
  await user.type(password, 'short')
  await submit()
  expect(screen.getByRole('alert').textContent).toContain('15')
  expect(request).not.toHaveBeenCalled()
  await user.type(password, '-longer-password')
  await submit()
  expect((await screen.findByRole('alert')).textContent).toContain('暂时无法访问服务器')
  expect(done).not.toHaveBeenCalled()
  await submit()
  expect(request).toHaveBeenLastCalledWith('memory', {
    request: {
      command: {
        op: 'authenticate',
        args: {
          server,
          register: true,
          credentials: { username: 'alice', password: 'short-longer-password' },
        },
      },
    },
  })
  await waitFor(() => expect(done).toHaveBeenCalledTimes(1))
  expect(screen.queryByRole('alert')).toBeNull()
})

test('切换登录和注册时丢弃上一步填写的密码', async () => {
  const user = userEvent.setup()
  render(<SignIn server="https://memory.example" notice="" done={vi.fn()} />)
  await user.type(screen.getByLabelText('密码'), 'do not reuse')
  await user.click(screen.getByRole('button', { name: '创建个人账号' }))
  expect(screen.queryByDisplayValue('do not reuse')).toBeNull()
})
