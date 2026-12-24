import { IconFocus2, IconMinus, IconPlus } from '@tabler/icons-react'
import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { useLibrary } from '../data/library'
import { useTheme } from '../shared/appearance'
import { IconButton, Failure } from '../shared/controls'
import { mountMap, type Frame, type MapActions } from './runtime'

type Props = Omit<Frame, 'theme'> &
  Pick<MapActions, 'select' | 'clear'> & {
    busy: boolean
    toggleFocus?: () => void
  }

export default function MapCanvas({
  scene,
  focus,
  reviewMemory,
  pulse,
  request,
  inspectorOpen,
  busy,
  select,
  clear,
  toggleFocus,
}: Props) {
  const host = useRef<HTMLDivElement>(null)
  const canvas = useRef<ReturnType<typeof mountMap> | null>(null)
  const {
    library: { account },
  } = useLibrary()
  const theme = useTheme()
  const [attempt, retry] = useState(0)
  const [error, failed] = useState(false)
  const onSelect = useEffectEvent(select)
  const onClear = useEffectEvent(clear)
  useEffect(() => {
    function fail(reason: unknown) {
      if (import.meta.env.DEV) console.error(reason)
      failed(true)
    }
    try {
      const instance = mountMap(host.current!, account.library, {
        select: onSelect,
        clear: onClear,
        failed: fail,
      })
      canvas.current = instance
      return () => {
        canvas.current = null
        instance.destroy()
      }
    } catch (reason) {
      fail(reason)
    }
  }, [account.library, attempt])
  useEffect(() => {
    // Keep the last frame during navigation instead of flashing the overview.
    if (busy) return
    canvas.current?.draw({ scene, focus, reviewMemory, pulse, request, inspectorOpen, theme })
  }, [scene, focus, reviewMemory, pulse, request, inspectorOpen, theme, attempt, busy])
  return (
    <>
      <div
        ref={host}
        className="graph-host"
        role="img"
        aria-label="记忆关系图"
        tabIndex={focus ? 0 : undefined}
        aria-keyshortcuts={toggleFocus ? 'Enter Escape' : undefined}
        aria-description={
          toggleFocus &&
          (focus?.kind === 'knowledge'
            ? '当前为单条记忆，按回车或退出键展开关联'
            : '当前为关联图，按回车核对当前记忆')
        }
        onKeyDown={(event) => {
          if (busy || event.repeat || event.nativeEvent.isComposing) return
          if (event.key === 'Enter' && toggleFocus) {
            event.preventDefault()
            toggleFocus()
          } else if (event.key === 'Escape') {
            event.preventDefault()
            if (focus?.kind === 'knowledge' && toggleFocus) toggleFocus()
            else clear()
          }
        }}
      />
      {error ? (
        <div className="graph-error">
          <Failure
            error={{ message: '无法显示关系图。' }}
            retry={() => {
              failed(false)
              retry((n) => n + 1)
            }}
          />
        </div>
      ) : (
        <div role="group" aria-label="视图" className="map-controls">
          <IconButton
            label="缩小"
            icon={IconMinus}
            onClick={() => canvas.current?.zoom(1 / 1.25)}
          />
          <IconButton label="放大" icon={IconPlus} onClick={() => canvas.current?.zoom(1.25)} />
          <IconButton label="适应窗口" icon={IconFocus2} onClick={() => canvas.current?.fit()} />
        </div>
      )}
    </>
  )
}
