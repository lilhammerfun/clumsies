import { Command, Fingerprint, History, Layers3, Search, Settings2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import { useLibrary } from './data/library'
import type { Id } from './data/contracts'
import { Brand, IconButton } from './shared/controls'
import { Portrait } from './library/Portrait'
import { Browse, SearchDialog } from './library/Browse'
import { Drawer } from './detail/Drawer'
import { Preferences, type Section } from './preferences/Preferences'

const tabs = [
  { name: '画像', icon: Fingerprint },
  { name: '记忆', icon: Layers3 },
  { name: '经历', icon: History },
] as const
type Tab = (typeof tabs)[number]['name']

export function Workspace({ signedOut }: { signedOut: (revoked: boolean) => void }) {
  const { library } = useLibrary()
  const [tab, setTab] = useState<Tab>('画像')
  const [detail, setDetail] = useState<Id>()
  const [preferences, setPreferences] = useState<Section>()
  const [searching, setSearching] = useState(false)
  const [notice, setNotice] = useState('')
  function navigate(page: Tab) {
    setTab(page)
    setSearching(false)
    setDetail(undefined)
  }

  useEffect(() => {
    function shortcut(event: KeyboardEvent) {
      if ((!event.metaKey && !event.ctrlKey) || event.altKey || event.isComposing) return
      if (detail || preferences || searching) return
      const key = event.key.toLowerCase()
      if (key === 'k') {
        event.preventDefault()
        setSearching(true)
      }
      if (key === ',') {
        event.preventDefault()
        setPreferences('account')
      }
      if (['1', '2', '3'].includes(key)) {
        event.preventDefault()
        navigate(tabs[Number(key) - 1].name)
      }
    }
    window.addEventListener('keydown', shortcut)
    return () => window.removeEventListener('keydown', shortcut)
  }, [detail, preferences, searching])
  useEffect(() => {
    if (!notice) return
    const timer = window.setTimeout(() => setNotice(''), 3600)
    return () => window.clearTimeout(timer)
  }, [notice])

  return (
    <div className="workspace">
      <header className="topbar">
        <Brand />
        <nav aria-label="主导航">
          {tabs.map(({ name, icon: Icon }) => (
            <button
              key={name}
              aria-current={tab === name ? 'page' : undefined}
              onClick={() => navigate(name)}
            >
              <Icon />
              {name}
            </button>
          ))}
        </nav>
        <div className="tools">
          <button
            className="quick"
            aria-label="搜索"
            title="搜索记忆和经历"
            onClick={() => setSearching(true)}
          >
            <Search />
            <kbd aria-hidden>{navigator.platform.includes('Mac') ? <Command /> : 'Ctrl + '}K</kbd>
          </button>
          <span className="settings-button">
            <IconButton label="设置" icon={Settings2} onClick={() => setPreferences('account')} />
            {(library.sync.last_error || library.index.last_error) && (
              <i aria-label="同步或搜索遇到问题，请打开设置查看" />
            )}
          </span>
        </div>
      </header>
      {tab === '画像' ? (
        <Portrait open={setDetail} settings={setPreferences} navigate={navigate} />
      ) : (
        <Browse key={tab} experiences={tab === '经历'} open={setDetail} />
      )}
      {preferences && (
        <Preferences
          initial={preferences}
          close={() => setPreferences(undefined)}
          signedOut={signedOut}
        />
      )}
      {searching && (
        <SearchDialog
          open={(id) => {
            setSearching(false)
            setDetail(id)
          }}
          close={() => setSearching(false)}
        />
      )}
      {detail && <Drawer initial={detail} close={() => setDetail(undefined)} notify={setNotice} />}
      {notice && (
        <div className="toast" role="status">
          {notice}
        </div>
      )}
    </div>
  )
}
