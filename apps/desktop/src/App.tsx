import { useMutation, useQuery } from '@tanstack/react-query'
import { Component, lazy, Suspense, useCallback, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { message, readStatus, startMemorySpace } from './data/desktop'
import { Personal } from './data/library'
import { Brand, Failure, Loading } from './shared/controls'
import { SignIn } from './account/SignIn'
const Workspace = lazy(() => import('./Workspace').then(({ Workspace }) => ({ default: Workspace })))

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
          <Button onClick={() => window.location.reload()}>
            重新加载
          </Button>
        </section>
      )
    return this.props.children
  }
}

function Session() {
  const [notice, setNotice] = useState('')
  const update = useMutation({ mutationFn: startMemorySpace, networkMode: 'always' })
  const state = useQuery({
    queryKey: ['status'],
    queryFn: readStatus,
    enabled: !update.isPending,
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
  const restart = () => update.mutate(undefined, { onSuccess: refresh })
  if (!status.memory_space || (!('model' in status) && !status.model_restart_required))
    return (
      <section className="launch" aria-busy={update.isPending}>
        <Brand />
        <p className="max-w-sm px-4 text-center leading-6 text-muted-foreground">
          {status.memory_space
            ? '请先关闭旧版窗口，再重启本机服务以使用模型设置。'
            : '请先关闭旧版窗口。重启本机服务后，个人库将升级，今后需用新版打开。'}
        </p>
        {update.isError && <p role="alert">{message(update.error)}</p>}
        <Button
          disabled={update.isPending}
          onClick={restart}
        >
          {update.isPending ? '正在重启…' : '重启并继续'}
        </Button>
      </section>
    )
  const library = status.library
  if (!library) return <SignIn notice={notice} done={signedIn} />
  return (
    <Personal
      key={library.account.library}
      library={library}
      status={status}
      refresh={refresh}
      restart={
        status.model_restart_required
          ? { run: restart, busy: update.isPending, error: update.error, reset: update.reset }
          : undefined
      }
    >
      <Suspense
        fallback={
          <section className="launch">
            <Brand />
            <Loading>正在打开个人记忆库…</Loading>
          </section>
        }
      >
        <Workspace
          signedOut={(revoked) =>
            setNotice(
              revoked ? '' : '你已在这台电脑上退出登录。暂时无法确认云端会话是否已结束。',
            )
          }
        />
      </Suspense>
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
