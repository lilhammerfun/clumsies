import { ArrowRight, ChevronDown, ExternalLink } from 'lucide-react'
import { useEffect, useState, type FormEvent } from 'react'
import { authenticate, checkSignIn, openSignIn } from '../data/desktop'
import { Brand, Failure, Loading } from '../shared/controls'

export function SignIn({
  server: initial,
  done,
  notice,
}: {
  server: string
  done: () => Promise<void>
  notice: string
}) {
  const [server, setServer] = useState(initial)
  const [register, setRegister] = useState(false)
  const [challenge, setChallenge] = useState<string>()
  const [pending, setPending] = useState(false)
  const [error, setError] = useState<unknown>()
  const busy = pending || !!challenge

  useEffect(() => {
    if (!challenge) return
    let cancelled = false
    let timer: number
    const end = Date.now() + 300_000
    async function poll(id: string) {
      if (cancelled) return
      try {
        if (Date.now() >= end) throw Error('登录链接已过期。请重新选择「通过浏览器登录」。')
        const account = await checkSignIn(id)
        if (cancelled) return
        if (account) await done()
        else timer = window.setTimeout(() => void poll(id), 1800)
      } catch (e) {
        if (!cancelled) {
          setChallenge(undefined)
          setError(e)
        }
      }
    }
    timer = window.setTimeout(() => void poll(challenge), 1500)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
    }
  }, [challenge, done])

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy) return
    const data = new FormData(event.currentTarget)
    const username = String(data.get('username') ?? '').trim()
    const password = String(data.get('password') ?? '')
    setError(undefined)
    if (!/^[A-Za-z0-9][A-Za-z0-9_.-]{2,31}$/.test(username)) {
      setError(
        Error(
          '用户名应为 3 到 32 个字符。请用英文字母或数字开头，其他位置也可以用点、下划线和短横线。',
        ),
      )
      return
    }
    if (register && Array.from(password).length < 15) {
      setError(Error('请设置至少 15 个字符的密码。'))
      return
    }
    if (new TextEncoder().encode(password).length > 1024) {
      setError(Error('密码太长了。请将密码缩短到 1024 字节以内。'))
      return
    }
    setPending(true)
    try {
      await authenticate(server.trim(), register, username, password)
      await done()
    } catch (e) {
      setError(e)
    } finally {
      setPending(false)
    }
  }
  async function browser() {
    setPending(true)
    setError(undefined)
    try {
      setChallenge(await openSignIn(server.trim()))
    } catch (e) {
      setError(e)
    } finally {
      setPending(false)
    }
  }
  return (
    <main className="signin">
      <section className="welcome">
        <Brand />
        <div className="portrait-art">
          <img src="/portrait.webp" alt="" />
        </div>
        <h1>让智能体记住你的偏好</h1>
        <p>在 Codex 里说过的偏好，换到 Claude Code 也能沿用。</p>
      </section>
      <form className="auth" onSubmit={submit}>
        <h2>{register ? '创建个人账号' : '登录 Clumsies'}</h2>
        {notice && (
          <p className="notice" role="status">
            {notice}
          </p>
        )}
        <label className="field-label">
          用户名
          <input name="username" required autoComplete="username" maxLength={32} disabled={busy} />
        </label>
        <label className="field-label">
          密码
          <input
            key={String(register)}
            name="password"
            type="password"
            placeholder={register ? '至少 15 个字符' : undefined}
            required
            autoComplete={register ? 'new-password' : 'current-password'}
            disabled={busy}
          />
        </label>
        <details className="server-edit">
          <summary>
            <span>服务地址</span>
            <span className="ellipsize">{server}</span>
            <ChevronDown />
          </summary>
          <input
            aria-label="服务地址"
            inputMode="url"
            spellCheck={false}
            value={server}
            disabled={busy}
            onChange={(e) => setServer(e.target.value)}
          />
          <small>
            如果个人服务运行在这台电脑上，请使用本机地址。连接其他电脑时，请填写以 https://
            开头的地址。
          </small>
        </details>
        <Failure error={error} />
        {challenge ? (
          <div className="between">
            <Loading>请在浏览器中完成登录。</Loading>
            <button className="btn" type="button" onClick={() => setChallenge(undefined)}>
              取消
            </button>
          </div>
        ) : (
          <button className="btn primary" type="submit" disabled={busy || !server.trim()}>
            {pending
              ? register
                ? '正在创建账号…'
                : '正在登录…'
              : register
                ? '创建并登录'
                : '登录'}
            <ArrowRight />
          </button>
        )}
        {!register && (
          <button
            className="btn"
            type="button"
            onClick={() => void browser()}
            disabled={busy || !server.trim()}
          >
            <ExternalLink />
            通过浏览器登录
          </button>
        )}
        <button
          className="text"
          type="button"
          disabled={busy}
          onClick={() => {
            setError(undefined)
            setRegister(!register)
          }}
        >
          {register ? '已有账号，返回登录' : '创建个人账号'}
        </button>
      </form>
    </main>
  )
}
