import { useCallback, useRef, useState, type FormEvent } from 'react'
import { IconCheck, IconLoader2 } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { SelectField } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import type { ModelCheck, ModelSource } from '../data/contracts'
import { message } from '../data/desktop'
import { useLibrary } from '../data/library'
import { CloseButton, Confirm, Failure, Overlay } from '../shared/controls'

const providers = [
  {
    value: 'deepseek',
    label: 'DeepSeek',
    url: 'https://api.deepseek.com/chat/completions',
    model: 'deepseek-flash',
  },
  {
    value: 'openai',
    label: 'OpenAI',
    url: 'https://api.openai.com/v1/chat/completions',
    model: 'gpt-4.1-mini',
  },
  { value: 'custom', label: '自定义（兼容 OpenAI）', url: '', model: '' },
]

type Props = { close: () => void; replace?: boolean }

// The daemon validates the address independently before making any request.
function destination(raw: string) {
  try {
    const { origin, protocol, hostname, username, password } = new URL(raw)
    if (username || password || /[?#]/.test(raw)) return null
    if (protocol === 'https:') return { origin, privateHttp: false }
    if (protocol !== 'http:') return null
    if (hostname === 'localhost' || hostname === '[::1]' || /^127\.\d+\.\d+\.\d+$/.test(hostname))
      return { origin, privateHttp: false }
    if (
      /^(?:10\.\d+|172\.(?:1[6-9]|2\d|3[01])|192\.168)\.\d+\.\d+$/.test(hostname) ||
      /^\[f[cd][\da-f]{2}:/.test(hostname)
    )
      return { origin, privateHttp: true }
  } catch {
    // The user can still be typing an incomplete URL.
  }
  return null
}

export function ModelDialog(props: Props) {
  const { restart } = useLibrary()
  if (!restart) return <ConnectionForm {...props} />
  return (
    <Confirm
      title="重启记忆服务？"
      description={
        <>
          连接模型需要重启本机服务。已保存的对话和接入设置会保留。
          {navigator.platform.includes('Mac') &&
            '如果 macOS 提示访问钥匙串，请允许 clumsiesd 读取登录凭据。'}
        </>
      }
      action="重启并继续"
      busy={restart.busy}
      error={restart.error}
      onCancel={() => {
        restart.reset()
        props.close()
      }}
      onConfirm={restart.run}
    />
  )
}

function ConnectionForm({ close, replace = false }: Props) {
  const { api, refresh, status, library } = useLibrary()
  const current = status.model
  // Pin the selected connection while the dialog is open. A status refresh
  // must not silently substitute a different credential.
  const [saved] = useState(() => {
    if (!current) return null
    if (replace) {
      const credential = library.settings.extraction?.credential
      if (!credential || current.environment) return null
      return { value: 'saved_model', label: current.origin, credential, model: current.model }
    }
    return {
      value: current.environment ? 'environment' : 'saved',
      label: current.environment ? '使用本机配置' : '使用已保存的连接',
    }
  })
  const [provider, select] = useState(saved?.value ?? providers[0].value)
  const [customUrl, setCustomUrl] = useState('')
  const [models, setModels] = useState<Record<string, string>>({})
  const [checked, setChecked] = useState<ModelCheck>()
  const [include, includeHistory] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  // Unsubmitted keys belong to one provider in this dialog only. They never enter
  // a query cache, the saved model status or an input's HTML value attribute.
  const keys = useRef(new Map<string, { value: string; origin?: string }>())
  const restoreKey = useCallback(
    (field: HTMLInputElement | null) => {
      if (field) field.value = keys.current.get(provider)?.value ?? ''
    },
    [provider],
  )
  const [confirmation, setConfirmation] = useState<{
    origin: string
    privateHttp: boolean
    hasKey: boolean
  }>()
  const approvedHttp = useRef<string | undefined>(undefined)
  const preset = providers.find((value) => value.value === provider)
  const editing = provider === 'saved_model' ? saved : null
  const model = models[provider] ?? preset?.model ?? editing?.model ?? ''
  const preview = document.documentElement.dataset.preview === 'true'
  const url = preset?.url || customUrl.trim()
  const target = destination(url)
  const urlError =
    preset?.url === '' &&
    typeof error === 'object' &&
    error &&
    'code' in error &&
    error.code === 'model_url'

  function check(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy || preview) return
    setError(undefined)
    if (preset && !target) {
      setError({
        code: 'model_url',
        message: /[?#]|:\/\/[^/]*@/.test(url)
          ? '请移除地址中的账号、密码、查询参数和片段。'
          : '请使用完整的 HTTPS 地址。HTTP 仅限本机或内网 IP。',
      })
      return
    }
    const key = keys.current.get(provider)
    if (
      preset &&
      target &&
      ((key && key.origin !== target.origin) ||
        (target.privateHttp && approvedHttp.current !== target.origin))
    ) {
      setConfirmation({ ...target, hasKey: !!key })
      return
    }
    void testConnection()
  }

  async function testConnection() {
    if (busy || preview) return
    const key = keys.current.get(provider)
    if (confirmation) {
      if (confirmation.origin !== target?.origin) return
      if (key) key.origin = confirmation.origin
      if (confirmation.privateHttp) approvedHttp.current = confirmation.origin
      setConfirmation(undefined)
    }
    let input: ModelSource
    if (preset) {
      input = {
        source: 'manual',
        url,
        model: model.trim(),
        api_key: key?.value.trim() ?? '',
        ...(target?.privateHttp && { private_http_origin: approvedHttp.current }),
      }
    } else if (editing?.credential) {
      input = { source: 'saved_model', credential: editing.credential, model: model.trim() }
    } else {
      input = { source: provider === 'environment' ? 'environment' : 'saved' }
    }
    setBusy(true)
    try {
      const result = await api.request('check_model', input)
      includeHistory(false)
      setChecked(result)
    } catch (failure) {
      setError(failure)
    } finally {
      setBusy(false)
    }
  }

  async function enable() {
    if (!checked || busy) return
    setBusy(true)
    setError(undefined)
    try {
      await api.request('connect_model', { ticket: checked.ticket, include_history: include })
      await refresh()
      close()
    } catch (failure) {
      setError(failure)
      setChecked(undefined)
      await refresh()
    } finally {
      setBusy(false)
    }
  }

  if (confirmation) {
    return (
      <Confirm
        title={confirmation.privateHttp ? '通过 HTTP 连接内网模型？' : '将密钥发送到新地址？'}
        description={
          <>
            <strong className="block mb-2 break-all">{confirmation.origin}</strong>
            {confirmation.privateHttp
              ? `此连接未加密。测试时会发送${confirmation.hasKey ? ' API 密钥和' : ''}虚构示例，启用后会发送对话片段。仅在可信网络中使用。`
              : '接口地址已更改。测试时会将当前 API 密钥发送到以上地址。'}
          </>
        }
        action="允许并测试"
        onCancel={() => setConfirmation(undefined)}
        onConfirm={() => void testConnection()}
        busy={busy}
      />
    )
  }

  const heading = checked ? '启用知识提取' : replace ? '更换语言模型' : '连接语言模型'
  return (
    <Overlay title={heading} close={close} busy={busy && !!checked}>
      <div className="between">
        <h2>{heading}</h2>
        {!(busy && checked) && <CloseButton />}
      </div>
      {checked ? (
        <div className="model-permission">
          <div className="row">
            <IconCheck size={18} aria-hidden />
            <div>
              <strong>{checked.model}</strong>
              <small>{checked.origin}</small>
            </div>
          </div>
          <p role="status">
            提取测试通过。启用后，你在已接入应用中发送的新消息会以片段形式发给该模型，用于识别对象和关系。服务商可能按用量收费。
          </p>
          {checked.messages > 0 && (
            <div className="between border-t pt-4">
              <div>
                <strong id="model-history">同时处理已有的 {checked.conversations} 段对话</strong>
                <small id="model-history-count">
                  包含 {checked.messages} 条保留了原文的用户消息
                </small>
              </div>
              <Switch
                aria-labelledby="model-history"
                aria-describedby="model-history-count"
                checked={include}
                disabled={busy}
                onCheckedChange={includeHistory}
              />
            </div>
          )}
          {library.settings.extraction?.enabled && (
            <small>启用后会替换原连接，并停止原有的提取任务。已有记忆会保留。</small>
          )}
          <div className="actions">
            <Button variant="outline" disabled={busy} onClick={() => setChecked(undefined)}>
              返回
            </Button>
            <Button disabled={busy} onClick={() => void enable()}>
              {busy ? '正在启用…' : include ? '启用并处理已有对话' : '仅处理新消息'}
            </Button>
          </div>
        </div>
      ) : (
        <form
          className="model-form"
          onSubmit={check}
          onChange={() => setError(undefined)}
          autoComplete="off"
        >
          <fieldset disabled={busy} className="grid min-w-0 gap-4">
            <SelectField
              label="服务商"
              name="provider"
              value={provider}
              options={saved ? [saved, ...providers] : providers}
              onChange={(value) => {
                select(value)
                setError(undefined)
              }}
            />
            {preset || editing ? (
              <div key={provider} className="grid gap-4">
                {preset && !preset.url && (
                  <div>
                    <label className="field-label">
                      接口地址
                      <Input
                        name="endpoint"
                        value={customUrl}
                        type="url"
                        required
                        maxLength={1024}
                        spellCheck={false}
                        aria-invalid={!!urlError}
                        aria-describedby={urlError ? 'model-url-error' : undefined}
                        onChange={(event) => setCustomUrl(event.currentTarget.value)}
                        placeholder="https://api.example.com/v1"
                      />
                    </label>
                    {urlError && (
                      <p
                        role="alert"
                        id="model-url-error"
                        className="mt-1 text-sm text-destructive"
                      >
                        {message(error)}
                      </p>
                    )}
                  </div>
                )}
                <label className="field-label">
                  模型名称
                  <Input
                    name="model"
                    required
                    maxLength={192}
                    value={model}
                    onChange={(event) =>
                      setModels({ ...models, [provider]: event.currentTarget.value })
                    }
                    spellCheck={false}
                    placeholder="输入模型 ID"
                  />
                </label>
                {preset && (
                  <label className="field-label">
                    API 密钥
                    <Input
                      ref={restoreKey}
                      onChange={(event) => {
                        const value = event.currentTarget.value
                        if (!value.trim()) keys.current.delete(provider)
                        else
                          keys.current.set(provider, {
                            value,
                            origin: keys.current.get(provider)?.origin ?? target?.origin,
                          })
                      }}
                      type="password"
                      disabled={preview}
                      required={!!preset.url}
                      maxLength={1024}
                      autoComplete="new-password"
                      spellCheck={false}
                      placeholder={preset.url ? '输入 API 密钥' : '服务无需认证时可留空'}
                    />
                  </label>
                )}
              </div>
            ) : (
              <div className="model-endpoint">
                <strong>{current?.model}</strong>
                <small>{current?.origin}</small>
              </div>
            )}
          </fieldset>
          <small>
            {preview
              ? '请在桌面客户端中输入密钥并测试连接。'
              : '测试只发送虚构示例。模型服务商可能会收取费用。'}
          </small>
          {!urlError && <Failure error={error} />}
          <div className="actions">
            <Button type="button" variant="outline" onClick={close}>
              取消
            </Button>
            <Button
              type="submit"
              disabled={busy || preview || (!!editing && model.trim() === editing.model)}
            >
              {busy && <IconLoader2 aria-hidden className="spin" />}
              {busy ? '正在测试提取…' : '测试连接'}
            </Button>
          </div>
        </form>
      )}
    </Overlay>
  )
}
