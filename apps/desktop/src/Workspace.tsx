import {
  createReactComponent,
  IconChevronLeft,
  IconChevronRight,
  IconLoader2,
} from '@tabler/icons-react'
import { lazy, Suspense, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import type { GraphTarget } from './data/contracts'
import { Brand, Failure, IconButton, Loading } from './shared/controls'
import { FirstRun } from './library/FirstRun'
import { Preferences, type Section } from './preferences/Preferences'
import { AccountMenu } from './account/AccountMenu'
import { Search, type SearchHandle } from './space/Search'
import { useSpace, type View } from './space/useSpace'
import { Inspector } from './detail/Inspector'

const MapCanvas = lazy(() => import('./space/MapCanvas'))

const IconNodeDetails = createReactComponent('outline', 'node-details', 'NodeDetails', [
  ['circle', { cx: '5.5', cy: '7', r: '2.75', key: 'top' }],
  ['circle', { cx: '5.5', cy: '17', r: '2.75', key: 'bottom' }],
  ['path', { d: 'M12 7h9.25M12 17h9.25', key: 'lines' }],
])

const overview: View = { page: 0, offsets: [] }

export function Workspace({ signedOut }: { signedOut: (revoked: boolean) => void }) {
  const input = useRef<HTMLInputElement>(null)
  const [preferences, setPreferences] = useState<Section>()
  const [notice, setNotice] = useState('')
  const search = useRef<SearchHandle>(null)
  const [trail, setTrail] = useState<View[]>([overview])
  const inspectorId = useId()
  const [collapsed, setCollapsed] = useState(false)
  const [request, locate] = useState(0)
  const focus = trail.at(-1)?.target
  // Reading the original conversation changes the panel only.
  const view = trail.findLast((v) => v.target?.kind !== 'experience')!
  const { scene, graphFocus, branch, busy, error, retry, next, page, count } = useSpace(view)

  function open(target: GraphTarget, follow = false) {
    setCollapsed(false)
    setTrail((current) => {
      const entry = { target, page: 0, offsets: [0] }
      if (!follow && target.kind !== 'experience') return [current[0], entry]
      const earlier = current.findIndex((v) => v.target?.id === target.id)
      return earlier < 0 ? [...current, entry] : current.slice(0, earlier + 1)
    })
    if (target.kind !== 'experience') locate((n) => n + 1)
  }
  function updateView(change: Partial<View>) {
    setTrail((current) => current.map((v) => (v === view ? { ...v, ...change } : v)))
    locate((n) => n + 1)
  }
  function close() {
    setTrail((current) => current.slice(0, 1))
  }
  function reset() {
    setTrail([overview])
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
        <Search ref={search} input={input} select={(item) => open(item.target)} clear={reset} />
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
                busy={busy}
                focus={graphFocus}
                inspectorOpen={!!focus && !collapsed}
                request={request}
                select={(target) => open(target, true)}
                clear={close}
              />
              {busy && (
                <IconLoader2
                  className="spin absolute bottom-8 left-8 text-muted-foreground"
                  aria-label="读取关联"
                />
              )}
              {!busy && count > 1 && (
                <div className="graph-pages" role="group" aria-label="图谱分页">
                  <IconButton
                    label="上一组"
                    icon={IconChevronLeft}
                    disabled={busy || page === 0}
                    onClick={() => updateView({ page: page - 1 })}
                  />
                  <span aria-live="polite">
                    {page + 1} / {count}
                  </span>
                  <IconButton
                    label="下一组"
                    icon={IconChevronRight}
                    disabled={busy || page + 1 === count}
                    onClick={() => updateView({ page: page + 1 })}
                  />
                </div>
              )}
            </Suspense>
          ) : busy ? (
            <Loading />
          ) : !error ? (
            <FirstRun
              settings={setPreferences}
              browse={(filter) => search.current?.browse(filter)}
            />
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
            more={next != null ? () => updateView({ offsets: [...view.offsets, next] }) : undefined}
            point={scene.nodes.find((n) => n.target.id === focus.id)}
            back={
              trail.length > 2
                ? () => {
                    setTrail((current) => current.slice(0, -1))
                    if (focus.kind !== 'experience') locate((n) => n + 1)
                  }
                : undefined
            }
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
