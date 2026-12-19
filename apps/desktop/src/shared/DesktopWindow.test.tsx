import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { DesktopWindow } from './DesktopWindow'
import { setAppearance } from './appearance'

const frame = vi.hoisted(() => ({
  isMaximized: vi.fn(),
  setDecorations: vi.fn(),
  setTheme: vi.fn(),
  minimize: vi.fn(),
  toggleMaximize: vi.fn(),
  close: vi.fn(),
}))
vi.mock('@tauri-apps/api/window', () => ({ getCurrentWindow: () => frame }))

beforeEach(() => {
  vi.stubGlobal('isTauri', true)
  frame.isMaximized.mockResolvedValue(false)
  frame.setDecorations.mockResolvedValue(undefined)
  frame.setTheme.mockResolvedValue(undefined)
  frame.minimize.mockResolvedValue(undefined)
  frame.toggleMaximize.mockResolvedValue(undefined)
  frame.close.mockResolvedValue(undefined)
})
afterEach(() => {
  cleanup()
  setAppearance('system')
  vi.restoreAllMocks()
  vi.resetAllMocks()
  vi.unstubAllGlobals()
})

function mount(platform: string) {
  vi.spyOn(navigator, 'platform', 'get').mockReturnValue(platform)
  const { container } = render(<DesktopWindow>记忆空间</DesktopWindow>)
  return container.firstElementChild!
}

test.each(['MacIntel', 'Win32', 'Linux x86_64'])('%s follows appearance changes', async (platform) => {
  mount(platform)
  expect(frame.setTheme).toHaveBeenLastCalledWith(null)
  for (const mode of ['dark', 'light', 'system'] as const) {
    await act(async () => setAppearance(mode))
    expect(frame.setTheme).toHaveBeenLastCalledWith(mode === 'system' ? null : mode)
    if (mode !== 'system') expect(document.documentElement.dataset.theme).toBe(mode)
  }
})

test('macOS uses the system traffic lights over the title bar', () => {
  expect(mount('MacIntel').getAttribute('data-frame')).toBe('mac')
  expect(frame.setDecorations).not.toHaveBeenCalled()
  expect(screen.queryByRole('group', { name: '窗口' })).toBeNull()
})

test.each(['Win32', 'Linux x86_64'])(
  '%s keeps window actions reachable with the integrated header',
  async (platform) => {
    const host = mount(platform)
    await screen.findByRole('group', { name: '窗口' })
    expect(host.getAttribute('data-frame')).toBe('custom')
    expect(frame.setDecorations).toHaveBeenCalledWith(false)
    fireEvent.click(screen.getByRole('button', { name: '最小化' }))
    fireEvent.click(screen.getByRole('button', { name: '最大化' }))
    expect(frame.minimize).toHaveBeenCalledOnce()
    expect(frame.toggleMaximize).toHaveBeenCalledOnce()
    frame.isMaximized.mockResolvedValue(true)
    fireEvent.resize(window)
    expect(await screen.findByRole('button', { name: '还原' })).toBeTruthy()
    fireEvent.click(screen.getByRole('button', { name: '关闭窗口' }))
    expect(frame.close).toHaveBeenCalledOnce()
  },
)

test('a failed window action restores native controls', async () => {
  frame.minimize.mockRejectedValueOnce(new Error('No window access'))
  const host = mount('Win32')
  fireEvent.click(await screen.findByRole('button', { name: '最小化' }))
  await waitFor(() => expect(frame.setDecorations).toHaveBeenLastCalledWith(true))
  expect(host.getAttribute('data-frame')).toBe('system')
  expect(screen.queryByRole('group', { name: '窗口' })).toBeNull()
})
