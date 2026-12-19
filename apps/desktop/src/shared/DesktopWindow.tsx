import { IconMinus, IconSquare, IconSquares, IconX } from '@tabler/icons-react'
import { isTauri } from '@tauri-apps/api/core'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { useEffect, useState, type ReactNode } from 'react'
import { useAppearance } from './appearance'
import { IconButton } from './controls'

export function DesktopWindow({ children }: { children: ReactNode }) {
  const appearance = useAppearance()
  useEffect(() => {
    if (isTauri()) {
      void getCurrentWindow().setTheme(appearance === 'system' ? null : appearance).catch(() => {})
    }
  }, [appearance])
  const mac = isTauri() && navigator.platform.includes('Mac')
  const [desktop] = useState(() => (isTauri() && !mac ? getCurrentWindow() : null))
  const [custom, setCustom] = useState(false)
  const [maximized, setMaximized] = useState(false)

  useEffect(() => {
    if (!desktop) return
    const current = desktop
    let active = true
    let frame = 0
    function resize() {
      cancelAnimationFrame(frame)
      frame = requestAnimationFrame(() => {
        void current
          .isMaximized()
          .then((value) => {
            if (active) setMaximized(value)
          })
          .catch(() => {})
      })
    }
    // A desktop that cannot replace its native caption keeps its system buttons.
    async function attach() {
      const expanded = await current.isMaximized()
      if (!active) return
      await current.setDecorations(false)
      if (!active) return
      setMaximized(expanded)
      setCustom(true)
      window.addEventListener('resize', resize)
    }
    void attach().catch(() => {
      if (active) setCustom(false)
    })
    return () => {
      active = false
      cancelAnimationFrame(frame)
      window.removeEventListener('resize', resize)
    }
  }, [desktop])

  function operate(action: Promise<void>) {
    void action.catch(async () => {
      if (!desktop) return
      try {
        await desktop.setDecorations(true)
        setCustom(false)
      } catch {
        // Do not remove the only available controls if restoring the frame failed.
      }
    })
  }

  return (
    <div className="desktop-window" data-frame={mac ? 'mac' : custom ? 'custom' : 'system'}>
      <div className="window-grip" data-tauri-drag-region aria-hidden />
      {children}
      {desktop && custom && (
        <div className="window-controls" role="group" aria-label="窗口">
          <IconButton
            className="rounded-none"
            label="最小化"
            icon={IconMinus}
            onClick={() => operate(desktop.minimize())}
          />
          <IconButton
            className="rounded-none"
            label={maximized ? '还原' : '最大化'}
            icon={maximized ? IconSquares : IconSquare}
            onClick={() => operate(desktop.toggleMaximize())}
          />
          <IconButton
            className="rounded-none"
            label="关闭窗口"
            icon={IconX}
            onClick={() => operate(desktop.close())}
          />
        </div>
      )}
    </div>
  )
}
