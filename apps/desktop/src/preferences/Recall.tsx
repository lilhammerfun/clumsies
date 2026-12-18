import { itemVariants } from '@/components/ui/item'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { useMutation } from '@tanstack/react-query'
import { useState } from 'react'
import { useLibrary } from '../data/library'
import { Confirm, Failure } from '../shared/controls'
import type { SettingsProps } from './Preferences'
import { Setting, Toggle } from './Setting'

export function Recall(props: SettingsProps) {
  const { api, refresh, library } = useLibrary()
  const { values, busy, update } = props
  const [confirm, setConfirm] = useState(false)
  const { index } = library
  const rebuild = useMutation({ mutationFn: () => api.request('rebuild'), onSettled: refresh })
  const state = index.last_error ? '索引暂不可用' : index.ready ? '索引已就绪' : '正在构建索引'
  return (
    <>
      <Budget key={values.budget_ms} {...props} />
      <Toggle
        label="自动清理长期找不到的内容"
        description={
          !values.observe || !values.recall || !values.budget_ms
            ? '只有开启对话记录和记忆检索，并把时间上限设为大于 0 时，才能自动清理。'
            : values.sync
              ? '只清理反复查找仍未找到的内容。受保护的记忆和对话会保留。使用多台设备时暂停清理。'
              : '请先开启同步，确认这个账号只在一台设备上使用。'
        }
        checked={values.auto_release}
        disabled={
          busy ||
          (!values.auto_release &&
            (!values.sync || !values.observe || !values.recall || !values.budget_ms))
        }
        change={(enabled) => (enabled ? setConfirm(true) : update({ auto_release: false }))}
      />
      <Toggle
        label="按意思查找记忆"
        description={
          values.local_models
            ? index.models_ready
              ? '即使用词不同，也可以在这台电脑上找到意思相近的记忆。'
              : '正在准备搜索模型。你仍可以用关键词查找记忆。'
            : '首次开启会下载约 412 MiB 的模型。搜索在这台电脑上完成。'
        }
        checked={values.local_models}
        disabled={busy}
        change={(local_models) => update({ local_models })}
      />
      <Setting
        label={state}
        description={
          index.pending > 0
            ? index.pending + ' 条记录待处理'
            : '如果搜索结果有遗漏，可以重建索引。已有记忆和原文会保留。'
        }
      >
        <Button
          variant="outline"
          disabled={busy || rebuild.isPending}
          onClick={() => rebuild.mutate()}
        >
          重建索引
        </Button>
      </Setting>
      {rebuild.isSuccess && <small role="status">已安排重建索引。</small>}
      <Failure error={rebuild.error} />
      {confirm && (
        <Confirm
          title="开启自动清理？"
          description={
            <>
              <p>
                Clumsies
                会分别检查原文、摘要和记忆。用不同线索多次查找都没找到的内容，可能会被永久删除。
              </p>
              <p>
                已保护的内容和仍然生效的明确要求会保留。多台设备使用同一账号时，自动清理会暂停。
              </p>
            </>
          }
          busy={busy}
          danger
          action="开启自动清理"
          onCancel={() => setConfirm(false)}
          onConfirm={() => {
            update({ auto_release: true })
            setConfirm(false)
          }}
        />
      )}
    </>
  )
}

export function Budget({ values, busy, update }: SettingsProps) {
  const [limit, setLimit] = useState(String(values.budget_ms))
  const amount = Number(limit)
  const valid = limit !== '' && Number.isInteger(amount) && amount >= 0 && amount <= 60000
  return (
    <form
      className={itemVariants({ variant: 'record', className: 'budget' })}
      onSubmit={(event) => {
        event.preventDefault()
        if (valid) update({ budget_ms: amount })
      }}
    >
      <label htmlFor="budget">检索时间上限</label>
      <p>找到相关记忆就会提前结束。如果你指出回答有遗漏，Clumsies 可以在这个时限内扩大查找范围。</p>
      <div className="row">
        <Input
          id="budget"
          type="number"
          min="0"
          max="60000"
          step="1"
          required
          value={limit}
          onChange={(e) => setLimit(e.target.value)}
        />
        毫秒
        <Button
          variant="outline"
          type="submit"
          disabled={busy || !valid || amount === values.budget_ms}
        >
          保存上限
        </Button>
      </div>
      {!valid ? (
        <small role="alert" className="red">
          请输入 0 到 60000 之间的整数。
        </small>
      ) : (
        <small>设为 0 会暂停检索和自动清理。修改上限后，Clumsies 会按新的时限重新检查。</small>
      )}
    </form>
  )
}
