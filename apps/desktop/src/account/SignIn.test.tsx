import { afterEach, expect, test, vi } from 'vitest'
import { cleanup, render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { invoke } from '@tauri-apps/api/core'
import { SignIn } from './SignIn'

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }))
const request = vi.mocked(invoke)
const methods = { email: true, github: true, google: true }
afterEach(() => {
  cleanup()
  vi.resetAllMocks()
  vi.unstubAllGlobals()
})

test('验证码首登，输错后保留邮箱，重试成功后才打开个人库', async () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  const user = userEvent.setup()
  const done = vi.fn().mockResolvedValue(undefined)
  request
    .mockResolvedValueOnce(methods)
    .mockResolvedValueOnce({ id: 'first', resend_after: 60 })
    .mockRejectedValueOnce({ message: '验证码有误' })
    .mockResolvedValueOnce({})
  render(<SignIn notice="" done={done} />)
  const email = await screen.findByLabelText('邮箱')
  await user.type(email, 'user@example.org')
  await user.click(screen.getByRole('button', { name: '发送验证码' }))
  expect(request).toHaveBeenLastCalledWith('memory', {
    request: { command: { op: 'send_email', args: { email: 'user@example.org' } } },
  })
  const otp = await screen.findByLabelText('验证码')
  expect(document.activeElement).toBe(otp)
  expect(screen.getByRole('button', { name: /秒后重发/ }).hasAttribute('disabled')).toBe(true)
  await user.paste('012345')
  await user.click(screen.getByRole('button', { name: '登录' }))
  expect((await screen.findByRole('alert')).textContent).toContain('验证码有误')
  expect(done).not.toHaveBeenCalled()
  expect((email as HTMLInputElement).value).toBe('user@example.org')
  await user.type(otp, '135790')
  await user.click(screen.getByRole('button', { name: '登录' }))
  expect(request).toHaveBeenLastCalledWith('memory', {
    request: { command: { op: 'verify_email', args: { id: 'first', code: '135790' } } },
  })
  await waitFor(() => expect(done).toHaveBeenCalledOnce())
})

test('更换邮箱丢弃之前的验证码，未配置的登录方式不展示', async () => {
  vi.stubGlobal(
    'ResizeObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    },
  )
  const user = userEvent.setup()
  request
    .mockResolvedValueOnce({ ...methods, github: false })
    .mockResolvedValueOnce({ id: 'before', resend_after: 60 })
  render(<SignIn notice="" done={vi.fn()} />)
  const email = await screen.findByLabelText('邮箱')
  expect(screen.queryByText(/GitHub/)).toBeNull()
  await user.type(email, 'one@example.org')
  await user.click(screen.getByText('发送验证码'))
  expect(await screen.findByLabelText('验证码')).toBeTruthy()
  await user.clear(email)
  expect(screen.queryByLabelText('验证码')).toBeNull()
  expect(screen.getByText('发送验证码')).toBeTruthy()
})

test('获取登录方式失败可以重试，授权可取消并改用另一渠道', async () => {
  const user = userEvent.setup()
  request
    .mockRejectedValueOnce({ message: '网络忙' })
    .mockResolvedValueOnce(methods)
    .mockResolvedValueOnce('id')
    .mockResolvedValueOnce(null)
    .mockResolvedValueOnce('second')
    .mockResolvedValue(null)
  render(<SignIn notice="" done={vi.fn()} />)
  await user.click(await screen.findByText('重试'))
  await user.click(await screen.findByText('使用 GitHub 登录'))
  expect(request).toHaveBeenLastCalledWith('open_sign_in', { provider: 'github' })
  await user.click(await screen.findByText('取消授权'))
  expect(request).toHaveBeenLastCalledWith('memory', {
    request: { command: { op: 'cancel_login', args: { id: 'id' } } },
  })
  await user.click(screen.getByText('使用 Google 登录'))
  expect(request).toHaveBeenLastCalledWith('open_sign_in', { provider: 'google' })
})
