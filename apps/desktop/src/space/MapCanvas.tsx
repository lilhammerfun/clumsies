import { IconFocus2, IconMinus, IconPlus } from '@tabler/icons-react'
import { useEffect, useEffectEvent, useRef, useState } from 'react'
import { useLibrary } from '../data/library'
import { useTheme } from '../shared/appearance'
import { IconButton, Failure } from '../shared/controls'
import { mountMap, type Frame, type MapActions } from './runtime'

type Props = Omit<Frame, 'theme'> & Pick<MapActions, 'select' | 'clear'> & { busy: boolean }

export default function MapCanvas({
  scene,
  focus,
  request,
  inspectorOpen,
  busy,
  select,
  clear,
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
    canvas.current?.draw({ scene, focus, request, inspectorOpen, theme })
  }, [scene, focus, request, inspectorOpen, theme, attempt, busy])
  return (
    <>
      <div ref={host} className="graph-host" role="img" aria-label="记忆关系图" />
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
