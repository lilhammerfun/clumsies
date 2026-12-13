import { useQuery } from '@tanstack/react-query'
import { Component, useCallback, useState, type ReactNode } from 'react'
import { readStatus } from './data/desktop'
import { Personal } from './data/library'
import { Brand, Failure, Loading } from './shared/controls'
import { SignIn } from './account/SignIn'
import { Workspace } from './Workspace'

class WindowBoundary extends Component<{ children: ReactNode }, { failed: boolean }> {
  state = { failed: false }
  static getDerivedStateFromError() {
    return { failed: true }
  }
  render() {
    if (this.state.failed)
      return (
        <section className="launch">
          <Brand />
          <p>记忆加载失败。请重新加载。</p>
          <button className="btn" onClick={() => window.location.reload()}>
            重新加载
          </button>
        </section>
      )
    return this.props.children
  }
}

function Session() {
  const [notice, setNotice] = useState('')
  const state = useQuery({
    queryKey: ['status'],
    queryFn: readStatus,
    refetchInterval: 5000,
    refetchOnWindowFocus: 'always',
    networkMode: 'always',
  })
  const { refetch } = state
  const refresh = useCallback(async () => {
    await refetch()
  }, [refetch])
  const signedIn = useCallback(async () => {
    setNotice('')
    await refresh()
  }, [refresh])
  if (state.isPending)
    return (
      <section className="launch">
        <Brand />
        <Loading>正在打开 Clumsies…</Loading>
      </section>
    )
  if (state.isError)
    return (
      <section className="launch">
        <Brand />
        <Failure error={state.error} retry={() => void state.refetch()} />
      </section>
    )
  const status = state.data
  const library = status.library
  if (!library) return <SignIn server={status.server} notice={notice} done={signedIn} />
  return (
    <Personal key={library.account.library} library={library} status={status} refresh={refresh}>
      <Workspace
        signedOut={(revoked) =>
          setNotice(
            revoked ? '' : '你已在这台电脑上退出登录。暂时无法确认个人服务是否已结束这次登录。',
          )
        }
      />
    </Personal>
  )
}

export function App() {
  return (
    <WindowBoundary>
      <Session />
    </WindowBoundary>
  )
}
