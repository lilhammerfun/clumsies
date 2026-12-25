import { useEffect, useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { Button } from '@/components/ui/button'
import { useLibrary } from '../data/library'
import { CloseButton, Confirm, Failure, Loading, Overlay } from '../shared/controls'
import { ModelDialog } from './ModelDialog'
import { Setting } from './Setting'

export function ExtractionProgress() {
  const { status, library, api, refresh } = useLibrary()
  const retry = useMutation({
    mutationFn: () => api.request('retry_extraction', { version: library.settings.version }),
    onSettled: refresh,
  })
  const info = status.model
  if (!info?.connected || !(info.pending || info.failed)) return null
  return (
    <div className="extraction-state" role="status">
      {info.pending > 0 && <p className="tabular-nums">正在提取知识，还剩 {info.pending} 条消息</p>}
      {info.failed > 0 && (
        <div className="row">
          <span>{info.failed} 条消息提取失败</span>
          <Button
            size="link"
            variant="link"
            disabled={retry.isPending}
            onClick={() => retry.mutate()}
          >
            重试
          </Button>
        </div>
      )}
      <Failure error={retry.error} />
    </div>
  )
}

export function HistoryDialog({ close }: { close: () => void }) {
  const { api, status, library, refresh } = useLibrary()
  const preview = useQuery({
    queryKey: ['preview_history', library.settings.version],
    queryFn: () => api.request('preview_history'),
  })
  const process = useMutation({
    mutationFn: (snapshot: string) => api.request('process_history', { snapshot }),
    onSuccess: close,
    onSettled: refresh,
  })
  const history = preview.data
  return (
    <Overlay title="处理已有对话" close={close} busy={process.isPending}>
      <div className="between">
        <h2>处理已有对话</h2>
        {!process.isPending && <CloseButton />}
      </div>
      {preview.isPending && <Loading />}
      <Failure
        error={preview.error ?? process.error}
        retry={() => {
          process.reset()
          void preview.refetch()
        }}
      />
      {history && !preview.isError && (
        <p className="explain">
          {history.messages
            ? `将把 ${history.conversations} 段对话中的 ${history.messages} 条用户消息片段发送给 ${status.model?.model}（${status.model?.origin}）。模型服务商可能会收取费用。`
            : '没有可处理的历史消息。'}
        </p>
      )}
      <div className="actions">
        <Button variant="outline" disabled={process.isPending} onClick={close}>
          {history?.messages ? '取消' : '关闭'}
        </Button>
        {history && history.messages > 0 && (
          <Button
            disabled={preview.isFetching || preview.isError || process.isPending || process.isError}
            onClick={() => process.mutate(history.snapshot)}
          >
            开始处理
          </Button>
        )}
      </div>
    </Overlay>
  )
}

export function LanguageModel({ privacy }: { privacy: () => void }) {
  const { library, status, api, refresh } = useLibrary()
  useEffect(() => {
    void refresh()
  }, [refresh])
  const { settings } = library
  const { observe, keep_originals } = settings.values
  const info = status.model
  const [dialog, open] = useState<'connect' | 'disconnect' | 'replace' | 'history'>()
  const disconnect = useMutation({
    mutationFn: () => api.request('disconnect_model', { version: settings.version }),
    onSuccess: () => open(undefined),
    onSettled: refresh,
  })
  const permitted = observe && keep_originals
  return (
    <>
      <Setting
        label={info?.model ?? '语言模型'}
        description={
          info
            ? info.origin
            : settings.extraction
              ? '无法读取已保存的连接。'
              : '从对话中识别对象和关系。'
        }
      >
        <div className="row">
          {permitted && (
            <Button variant="outline" onClick={() => open(info?.connected ? 'replace' : 'connect')}>
              {info?.connected ? '更换模型' : info ? '测试连接' : '连接模型'}
            </Button>
          )}
          {settings.extraction && (
            <Button
              variant="outline"
              onClick={() => {
                disconnect.reset()
                open('disconnect')
              }}
            >
              断开
            </Button>
          )}
        </div>
      </Setting>
      {!permitted ? (
        <Setting label="知识提取已暂停" description="需要开启「记录新对话」和「保留对话原文」。">
          <Button variant="outline" onClick={privacy}>
            记忆权限
          </Button>
        </Setting>
      ) : info?.connected ? (
        <>
          <Setting
            label="已启用知识提取"
            description="新消息片段会发送给以上模型。导入的对话只在你选择处理已有对话时发送。"
          >
            {library.experiences > 0 && (
              <Button variant="outline" onClick={() => open('history')}>
                处理已有对话
              </Button>
            )}
          </Setting>
          <ExtractionProgress />
        </>
      ) : (
        info && <small>通过提取测试并授权后，模型才会收到对话片段。</small>
      )}
      {(dialog === 'connect' || dialog === 'replace') && (
        <ModelDialog replace={dialog === 'replace'} close={() => open(undefined)} />
      )}
      {dialog === 'history' && <HistoryDialog close={() => open(undefined)} />}
      {dialog === 'disconnect' && (
        <Confirm
          title="断开语言模型？"
          action="断开"
          busy={disconnect.isPending}
          error={disconnect.error}
          description={
            <>
              停止发送新消息并取消待处理任务。
              {settings.extraction?.credential && '本机保存的模型密钥将被移除。'}
              已有记忆和对话会保留。
            </>
          }
          onCancel={() => open(undefined)}
          onConfirm={() => disconnect.mutate()}
        />
      )}
    </>
  )
}
