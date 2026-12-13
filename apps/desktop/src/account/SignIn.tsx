import { OTPInput, REGEXP_ONLY_DIGITS } from 'input-otp'
import { useEffect, useRef, useState, type FormEvent } from 'react'
import {
  cancelSignIn,
  checkSignIn,
  loginMethods,
  openSignIn,
  sendEmail,
  verifyEmail,
  type Methods,
  type Provider,
} from '../data/desktop'
import { Brand, Failure, Loading } from '../shared/controls'

const providers = [
  { id: 'github', name: 'GitHub', mark: '/github-mark.svg' },
  { id: 'google', name: 'Google', mark: '/google-mark.png' },
] as const

function Options({ done, methods }: { done: () => Promise<void>; methods: Methods }) {
  const [email, setEmail] = useState('')
  const [challenge, setChallenge] = useState<string>()
  const [code, setCode] = useState('')
  const [remaining, setRemaining] = useState(0)
  const field = useRef<HTMLInputElement>(null)
  const [pending, setPending] = useState<'send' | 'verify' | Provider>()
  const [browser, setBrowser] = useState<string>()
  const [error, setError] = useState<unknown>()
  const busy = !!pending || !!browser

  useEffect(() => {
    if (!challenge) return
    field.current?.focus()
    const timer = window.setInterval(() => setRemaining((value) => Math.max(0, value - 1)), 1000)
    return () => window.clearInterval(timer)
  }, [challenge])

  useEffect(() => {
    if (!browser) return
    let cancelled = false
    let timer: number
    const end = Date.now() + 300_000
    async function poll(id: string) {
      if (cancelled) return
      try {
        if (Date.now() >= end) throw Error('授权已超时，请重新登录。')
        const account = await checkSignIn(id)
        if (cancelled) return
        if (account) await done()
        else timer = window.setTimeout(() => void poll(id), 1500)
      } catch (e) {
        if (!cancelled) {
          setBrowser(undefined)
          setError(e)
        }
      }
    }
    timer = window.setTimeout(() => void poll(browser), 1000)
    return () => {
      cancelled = true
      window.clearTimeout(timer)
      void cancelSignIn(browser).catch(() => {})
    }
  }, [browser, done])

  async function send() {
    if (busy || remaining > 0) return
    setError(undefined)
    setPending('send')
    try {
      const result = await sendEmail(email.trim())
      setCode('')
      setChallenge(result.id)
      setRemaining(result.resend_after)
    } catch (e) {
      setError(e)
    } finally {
      setPending(undefined)
    }
  }

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy) return
    if (!challenge) return send()
    if (code.length !== 6) return
    setPending('verify')
    setError(undefined)
    try {
      await verifyEmail(challenge, code)
      await done()
    } catch (e) {
      setError(e)
      setCode('')
      window.requestAnimationFrame(() => field.current?.focus())
    } finally {
      setPending(undefined)
    }
  }

  async function authorize(provider: Provider) {
    if (busy) return
    setPending(provider)
    setError(undefined)
    try {
      setBrowser(await openSignIn(provider))
    } catch (e) {
      setError(e)
    } finally {
      setPending(undefined)
    }
  }
  const enabled = providers.filter(({ id }) => methods[id])
  return (
    <>
      {methods.email && (
        <form onSubmit={submit} aria-busy={!!pending}>
          <label htmlFor="signin-email" className="field-label">
            邮箱
          </label>
          <input
            id="signin-email"
            type="email"
            autoComplete="email"
            placeholder="you@example.com"
            required
            maxLength={254}
            disabled={busy}
            value={email}
            onChange={(e) => {
              setEmail(e.target.value)
              setChallenge(undefined)
              setCode('')
              setRemaining(0)
              setError(undefined)
            }}
          />
          {challenge && (
            <>
              <div className="code-header">
                <label className="field-label" htmlFor="signin-code">
                  验证码
                </label>
                <button disabled={busy || remaining > 0} type="button" onClick={() => void send()}>
                  {remaining > 0 ? remaining + ' 秒后重发' : '重发验证码'}
                </button>
              </div>
              <OTPInput
                pushPasswordManagerStrategy="none"
                id="signin-code"
                autoComplete="one-time-code"
                inputMode="numeric"
                ref={field}
                required
                maxLength={6}
                minLength={6}
                pattern={REGEXP_ONLY_DIGITS}
                disabled={busy}
                value={code}
                onChange={(value) => {
                  setCode(value)
                  setError(undefined)
                }}
                render={({ slots }) => (
                  <div className="code-slots" aria-hidden="true">
                    {slots.map((slot, i) => (
                      <span key={i} className={slot.isActive ? 'active' : ''}>
                        {slot.char}
                      </span>
                    ))}
                  </div>
                )}
              />
              <small role="status">验证码已发送，10 分钟内有效。</small>
            </>
          )}
          <button
            className="btn primary"
            disabled={busy || !email.trim() || (!!challenge && code.length !== 6)}
          >
            {pending === 'send'
              ? '正在发送…'
              : pending === 'verify'
                ? '正在登录…'
                : challenge
                  ? '登录'
                  : '发送验证码'}
          </button>
        </form>
      )}
      {methods.email && enabled.length > 0 && <div className="login-divider">或</div>}
      {enabled.map(({ name, id, mark }) => (
        <button key={id} className="btn" disabled={busy} onClick={() => void authorize(id)}>
          <img src={mark} alt="" width="18" height="18" />
          {pending === id ? '正在打开浏览器…' : '使用 ' + name + ' 登录'}
        </button>
      ))}
      {browser && (
        <div className="between">
          <Loading>请在浏览器中完成授权</Loading>
          <button className="text" onClick={() => setBrowser(undefined)}>
            取消授权
          </button>
        </div>
      )}
      <Failure error={error} />
      <small>首次登录自动注册。不同登录方式的记忆相互独立。</small>
    </>
  )
}

export function SignIn({ done, notice }: { done: () => Promise<void>; notice: string }) {
  const [attempt, setAttempt] = useState(0)
  const [methods, setMethods] = useState<Methods>()
  const [failure, setFailure] = useState<unknown>()
  useEffect(() => {
    let active = true
    loginMethods()
      .then((value) => {
        if (!value.email && !value.google && !value.github) throw Error('登录服务暂时不可用。')
        if (active) setMethods(value)
      })
      .catch((e) => {
        if (active) setFailure(e)
      })
    return () => {
      active = false
    }
  }, [attempt])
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
      <section className="auth" aria-labelledby="signin-title">
        <h2 id="signin-title">
          <img src="/mark.svg" width="32" height="32" alt="" />
          登录 Clumsies
        </h2>
        {notice && (
          <p className="notice" role="status">
            {notice}
          </p>
        )}
        {methods ? (
          <Options done={done} methods={methods} />
        ) : failure ? (
          <Failure
            error={failure}
            retry={() => {
              setFailure(undefined)
              setAttempt((n) => n + 1)
            }}
          />
        ) : (
          <div className="login-channels" role="status" aria-label="正在加载登录方式">
            {[1, 2, 3, 4].map((n) => (
              <div key={n} className="login-skeleton" />
            ))}
          </div>
        )}
      </section>
    </main>
  )
}
