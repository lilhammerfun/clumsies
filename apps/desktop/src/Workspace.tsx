import { createReactComponent, IconLoader2 } from '@tabler/icons-react'
import { lazy, Suspense, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import type { GraphTarget } from './data/contracts'
import { Brand, Failure, Loading } from './shared/controls'
import { FirstRun } from './library/FirstRun'
import { Preferences, type Section } from './preferences/Preferences'
import { AccountMenu } from './account/AccountMenu'
import { Search } from './space/Search'
import { extend, type Neighborhood } from './space/model'
import { useSpace } from './space/useSpace'
import { Inspector } from './detail/Inspector'

const MapCanvas = lazy(() => import('./space/MapCanvas'))

const IconNodeDetails = createReactComponent('outline', 'node-details', 'NodeDetails', [
  ['circle', { cx: '5.5', cy: '7', r: '2.75', key: 'top' }],
  ['circle', { cx: '5.5', cy: '17', r: '2.75', key: 'bottom' }],
  ['path', { d: 'M12 7h9.25M12 17h9.25', key: 'lines' }],
])

export function Workspace({ signedOut }: { signedOut: (revoked: boolean) => void }) {
  const input = useRef<HTMLInputElement>(null)
  const [preferences, setPreferences] = useState<Section>()
  const [notice, setNotice] = useState('')
  const [trail, setTrail] = useState<GraphTarget[]>([])
  const inspectorId = useId()
  const [collapsed, setCollapsed] = useState(false)
  const [windows, setWindows] = useState<Neighborhood[]>([])
  const [request, locate] = useState(0)
  const focus = trail[trail.length - 1]
  const { scene, branch, empty, busy, error, retry, next } = useSpace(windows)

  function open(target: GraphTarget, follow = false) {
    setCollapsed(false)
    setTrail((current) => {
      if (!follow) return [target]
      const earlier = current.findIndex((t) => t.id === target.id)
      return earlier < 0 ? [...current, target] : current.slice(0, earlier + 1)
    })
    setWindows((w) => extend(w, target))
    locate((n) => n + 1)
  }
  function close() {
    setWindows((w) => w.slice(-3))
    setTrail([])
  }
  function reset() {
    setTrail([])
    setWindows([])
    locate((n) => n + 1)
  }
  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if (
        event.defaultPrevented ||
        event.isComposing ||
        event.altKey ||
        preferences ||
        document.querySelector('[role="dialog"],[role="menu"]')
      )
        return
      if (event.key === 'Escape') {
        if (event.target !== input.current && !document.querySelector('[role="listbox"]')) close()
      } else if (event.metaKey || event.ctrlKey) {
        const key = event.key.toLowerCase()
        if (key === 'k') {
          event.preventDefault()
          input.current?.focus()
          input.current?.select()
        } else if (key === ',') {
          event.preventDefault()
          setPreferences('account')
        }
      }
    }
    // Base UI can unmount a popup before the same Escape reaches the bubble phase.
    window.addEventListener('keydown', shortcut, true)
    return () => window.removeEventListener('keydown', shortcut, true)
  }, [preferences])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 3600)
    return () => window.clearTimeout(timer)
  }, [notice])

  return (
    <div className="workspace">
      <header className="topbar" data-tauri-drag-region="deep">
        <Brand />
        <Search input={input} select={(item) => open(item.target)} clear={reset} />
        <div className="workspace-actions" data-tauri-drag-region="false">
          {focus && (
            <Button
              className="inspector-toggle rounded-full"
              variant="ghost"
              size="icon"
              aria-label="节点详情"
              aria-controls={inspectorId}
              aria-expanded={!collapsed}
              title={collapsed ? '展开详情' : '收起详情'}
              onClick={() => setCollapsed((value) => !value)}
            >
              <IconNodeDetails aria-hidden />
            </Button>
          )}
          <AccountMenu settings={setPreferences} signedOut={signedOut} />
        </div>
      </header>
      <div className="space">
        <section aria-label="记忆空间" className="map" aria-busy={busy}>
          {scene.nodes.length ? (
            <Suspense fallback={<Loading />}>
              <MapCanvas
                scene={scene}
                focus={focus}
                request={request}
                select={open}
                clear={close}
              />
              {busy && (
                <IconLoader2
                  className="spin absolute bottom-8 left-8 text-muted-foreground"
                  aria-label="读取关联"
                />
              )}
              {focus?.kind === 'experience' && next != null && (
                <Button
                  className="more-links"
                  variant="outline"
                  size="sm"
                  disabled={busy}
                  onClick={() => setWindows((w) => extend(w, focus, next))}
                >
                  显示更多关联
                </Button>
              )}
            </Suspense>
          ) : busy ? (
            <Loading />
          ) : empty && !error ? (
            <FirstRun settings={setPreferences} />
          ) : null}
          {error && (
            <div className="graph-error">
              <Failure error={error} retry={retry} />
            </div>
          )}
        </section>
        {focus && (
          <Inspector
            key={focus.id}
            id={inspectorId}
            hidden={collapsed}
            target={focus}
            branch={branch}
            busy={busy}
            more={next != null ? () => setWindows((w) => extend(w, focus, next)) : undefined}
            point={scene.nodes.find((n) => n.target.id === focus.id)}
            back={trail.length > 1 ? () => open(trail[trail.length - 2], true) : undefined}
            follow={(next) => open(next, true)}
            saved={setNotice}
            removed={(message) => {
              reset()
              setNotice(message)
            }}
          />
        )}
      </div>
      {preferences && <Preferences initial={preferences} close={() => setPreferences(undefined)} />}
      {notice && (
        <div className="toast" role="status">
          {notice}
        </div>
      )}
    </div>
  )
}
