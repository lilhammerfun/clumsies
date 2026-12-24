import {
  createReactComponent,
  IconChevronLeft,
  IconChevronRight,
  IconLoader2,
} from '@tabler/icons-react'
import { lazy, Suspense, useEffect, useId, useRef, useState } from 'react'
import { Button } from '@/components/ui/button'
import type { Id } from './data/contracts'
import { Brand, Failure, IconButton, Loading } from './shared/controls'
import { FirstRun } from './library/FirstRun'
import { Preferences, type Section } from './preferences/Preferences'
import { AccountMenu } from './account/AccountMenu'
import { Search, type SearchHandle } from './space/Search'
import { useGraphSelection } from './space/useGraphSelection'
import { Inspector, Conversation } from './detail/Inspector'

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
  const search = useRef<SearchHandle>(null)
  const [conversation, setConversation] = useState<Id>()
  const inspectorId = useId()
  const [collapsed, setCollapsed] = useState(false)
  const graph = useGraphSelection()
  const {
    scene,
    focus,
    graphFocus,
    point,
    request,
    reviewMemory,
    busy,
    error,
    retry,
    hasMore,
    forward,
    page,
    pager,
    count,
    reset,
    clear: close,
  } = graph
  function removed(message: string) {
    setConversation(undefined)
    reset()
    setNotice(message)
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
        if (event.target instanceof Element && event.target.closest('.graph-host')) return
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
  }, [preferences, close])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 3600)
    return () => window.clearTimeout(timer)
  }, [notice])

  return (
    <div className="workspace">
      <header className="topbar" data-tauri-drag-region="deep">
        <Brand />
        <Search
          ref={search}
          input={input}
          select={({ target }) => {
            if (target.kind === 'experience') return setConversation(target.id)
            setCollapsed(false)
            graph.show(target)
          }}
          clear={reset}
          subject={
            focus?.kind === 'entity' && point ? { id: focus.id, name: point.label } : undefined
          }
        />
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
                reviewMemory={reviewMemory}
                pulse={graph.pulse}
                inspectorOpen={!!focus && !collapsed}
                request={request}
                toggleFocus={graph.single ? graph.associations : graph.isolate}
                select={(target) => {
                  setCollapsed(false)
                  graph.inspect(target)
                }}
                clear={close}
              />
              {pager && !busy && (
                <div className="memory-pager" role="group" aria-label="切换记忆">
                  <IconButton
                    label="上一条记忆"
                    icon={IconChevronLeft}
                    disabled={pager.index === 0}
                    onClick={() => pager.select(pager.index - 1)}
                  />
                  <span aria-live="polite">
                    {pager.index + 1} / {pager.count}
                  </span>
                  <IconButton
                    label="下一条记忆"
                    icon={IconChevronRight}
                    disabled={pager.index + 1 === pager.count}
                    onClick={() => pager.select(pager.index + 1)}
                  />
                </div>
              )}
              {busy && (
                <IconLoader2
                  className="spin absolute bottom-8 left-8 text-muted-foreground"
                  aria-label="读取关联"
                />
              )}
              {!busy && !graph.single && (count > 1 || hasMore) && (
                <div className="graph-pages" role="group" aria-label="图谱分页">
                  <IconButton
                    label="上一组"
                    icon={IconChevronLeft}
                    disabled={busy || page === 0}
                    onClick={() => graph.nextPage({ page: page - 1 })}
                  />
                  <span aria-live="polite">
                    {page + 1} / {count}
                    {hasMore && '+'}
                  </span>
                  <IconButton
                    label="下一组"
                    icon={IconChevronRight}
                    disabled={!forward}
                    onClick={() => forward && graph.nextPage(forward)}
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
            id={inspectorId}
            busy={busy}
            hidden={collapsed}
            target={focus}
            memory={reviewMemory}
            profile={graph.profile}
            point={point}
            choose={graph.choose}
            source={setConversation}
            saved={setNotice}
            removed={removed}
          />
        )}
      </div>
      {conversation && (
        <Conversation
          id={conversation}
          close={() => setConversation(undefined)}
          saved={setNotice}
          removed={removed}
        />
      )}
      {preferences && <Preferences initial={preferences} close={() => setPreferences(undefined)} />}
      {notice && (
        <div className="toast" role="status">
          {notice}
        </div>
      )}
    </div>
  )
}
