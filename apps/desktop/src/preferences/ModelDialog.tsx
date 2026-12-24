import { useRef, useState, type FormEvent } from 'react'
import { IconCheck, IconLoader2 } from '@tabler/icons-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { SelectField } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import type { ModelCheck, ModelSource } from '../data/contracts'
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
  const saved =
    current && !replace
      ? {
          value: current.environment ? 'environment' : 'saved',
          label: current.environment ? '使用本机配置' : '使用已保存的连接',
        }
      : null
  const [provider, select] = useState(saved?.value ?? providers[0].value)
  const [details, setDetails] = useState<{ model: string; url: string }>()
  const [checked, setChecked] = useState<ModelCheck>()
  const [include, includeHistory] = useState(false)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<unknown>()
  const secret = useRef<HTMLInputElement>(null)
  const preset = providers.find((value) => value.value === provider)
  const preview = document.documentElement.dataset.preview === 'true'

  async function check(event: FormEvent<HTMLFormElement>) {
    event.preventDefault()
    if (busy || preview) return
    const fields = new FormData(event.currentTarget)
    const input: ModelSource = preset
      ? {
          source: 'manual',
          url: preset.url || String(fields.get('endpoint') ?? '').trim(),
          model: String(fields.get('model') ?? '').trim(),
          api_key: secret.current?.value.trim() ?? '',
        }
      : { source: provider === 'environment' ? 'environment' : 'saved' }
    setError(undefined)
    if (input.source === 'manual') setDetails({ model: input.model, url: input.url })
    setBusy(true)
    try {
      const result = await api.request('check_model', input)
      if (secret.current) secret.current.value = ''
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
        <form className="model-form" onSubmit={(e) => void check(e)} autoComplete="off">
          <fieldset disabled={busy} className="grid min-w-0 gap-4">
            <SelectField
              label="服务商"
              name="provider"
              value={provider}
              options={saved ? [saved, ...providers] : providers}
              onChange={(value) => {
                select(value)
                setDetails(undefined)
                setError(undefined)
              }}
            />
            {preset ? (
              <div key={provider} className="grid gap-4">
                {!preset.url && (
                  <label className="field-label">
                    接口地址
                    <Input
                      name="endpoint"
                      defaultValue={details?.url}
                      type="url"
                      required
                      maxLength={1024}
                      spellCheck={false}
                      onChange={() => {
                        if (secret.current) secret.current.value = ''
                      }}
                      placeholder="http://127.0.0.1:8080/v1/chat/completions"
                    />
                  </label>
                )}
                <label className="field-label">
                  模型名称
                  <Input
                    name="model"
                    required
                    maxLength={192}
                    defaultValue={details?.model ?? preset.model}
                    spellCheck={false}
                    placeholder="输入模型 ID"
                  />
                </label>
                <label className="field-label">
                  API 密钥
                  <Input
                    key={provider}
                    ref={secret}
                    type="password"
                    disabled={preview}
                    required={!!preset.url}
                    maxLength={1024}
                    autoComplete="new-password"
                    spellCheck={false}
                    placeholder={preset.url ? '输入 API 密钥' : '服务无需认证时可留空'}
                  />
                </label>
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
          <Failure error={error} />
          <div className="actions">
            <Button type="button" variant="outline" onClick={close}>
              取消
            </Button>
            <Button type="submit" disabled={busy || preview}>
              {busy && <IconLoader2 aria-hidden className="spin" />}
              {busy ? '正在测试提取…' : '测试连接'}
            </Button>
          </div>
        </form>
      )}
    </Overlay>
  )
}
