import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { InputOTP, InputOTPGroup, InputOTPSlot } from '@/components/ui/input-otp'
import { Woodcut } from '../shared/Woodcut'
import { REGEXP_ONLY_DIGITS } from 'input-otp'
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
          <Input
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
                <Button variant="link" size="link" disabled={busy || remaining > 0} type="button" onClick={() => void send()}>
                  {remaining > 0 ? remaining + ' 秒后重发' : '重发验证码'}
                </Button>
              </div>
              <InputOTP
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
              >
                <InputOTPGroup aria-hidden="true">
                  {Array.from({length:6}, (_,index)=><InputOTPSlot index={index} key={index} />)}
                </InputOTPGroup>
              </InputOTP>
              <small role="status">验证码已发送，10 分钟内有效。</small>
            </>
          )}
          <Button
            type="submit" size="lg" className="w-full"
            disabled={busy || !email.trim() || (!!challenge && code.length !== 6)}
          >
            {pending === 'send'
              ? '正在发送…'
              : pending === 'verify'
                ? '正在登录…'
                : challenge
                  ? '登录'
                  : '发送验证码'}
          </Button>
        </form>
      )}
      {methods.email && enabled.length > 0 && <div className="login-divider">或</div>}
      {enabled.map(({ name, id, mark }) => (
        <Button key={id} variant="outline" size="lg" data-provider={id} disabled={busy} onClick={() => void authorize(id)}>
          <img src={mark} alt="" width="18" height="18" />
          {pending === id ? '正在打开浏览器…' : '使用 ' + name + ' 登录'}
        </Button>
      ))}
      {browser && (
        <div className="between">
          <Loading>请在浏览器中完成授权</Loading>
          <Button variant="link" size="link" onClick={() => setBrowser(undefined)}>
            取消授权
          </Button>
        </div>
      )}
      <Failure error={error} />
      <small>首次登录将创建账号。各登录方式的记忆独立保存。</small>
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
      <Woodcut />
      <Brand />
      <section className="auth" aria-labelledby="signin-title">
        <h1 id="signin-title">登录</h1>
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
