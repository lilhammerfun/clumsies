import { Button } from '@/components/ui/button'
import { useMutation } from '@tanstack/react-query'
import { IconFileImport } from '@tabler/icons-react'
import { useState } from 'react'
import type { ImportReport } from '../data/contracts'
import { useLibrary } from '../data/library'
import { CloseButton, Failure, Overlay } from '../shared/controls'

export function ImportSession({ compact = false }: { compact?: boolean }) {
  const { api, library, refresh, status } = useLibrary()
  const preferences = library.settings.values
  const [open, setOpen] = useState(false)
  const [progress, setProgress] = useState<ImportReport>()
  const cancel = useMutation({ mutationFn: api.cancelImport })
  const load = useMutation({
    mutationFn: () => {
      setProgress(undefined)
      cancel.reset()
      return api.importSession(setProgress)
    },
    onSettled: refresh,
  })
  const report = load.data
  const running = load.isPending && !!progress
  const stopping = cancel.isPending || cancel.isSuccess
  return (
    <>
      <Button
        variant={compact ? 'ghost' : 'outline'}
        size={compact ? 'sm' : 'default'}
        onClick={() => {
          load.reset()
          setOpen(true)
        }}
      >
        <IconFileImport />
        导入会话
      </Button>
      {open && (
        <Overlay title="导入会话" close={() => setOpen(false)} busy={load.isPending}>
          <div className="between">
            <h2>{report?.stopped ? '已停止导入' : report ? '已完成导入' : '导入会话'}</h2>
            {!load.isPending && <CloseButton />}
          </div>
          {running ? (
            <div className="explain" role="status">
              <p>
                已读取 {progress.lines} 行，导入 {progress.imported} 条记录。
              </p>
              <p>停止后会保留已导入的内容。下次导入同一个文件时会跳过重复记录。</p>
              <Failure error={cancel.error} />
            </div>
          ) : report ? (
            <div className="explain" role="status">
              <p>
                已导入 {report.imported} 条记录，跳过 {report.duplicates} 条重复记录。
              </p>
              {report.skipped > 0 && <p>另有 {report.skipped} 项内容已跳过。</p>}
              {report.invalid > 0 && <p>有 {report.invalid} 项内容格式不正确，未能导入。</p>}
              {report.partial > 0 && <p>有 {report.partial} 条记录只保留了片段。</p>}
              {report.first_invalid_line !== null && (
                <p>请从文件第 {report.first_invalid_line} 行开始检查。</p>
              )}
            </div>
          ) : !preferences.observe ? (
            <p className="explain">请先在「设置 → 记忆权限」中开启「记录新对话」，再导入会话。</p>
          ) : (
            <div className="explain">
              <p>
                选择一份 Codex 或 Claude Code 的 JSONL 会话文件。Clumsies
                会从对话中提取记忆。对于工具调用，只保留工具名和运行状态，不导入参数和输出。
              </p>
              <p>
                {preferences.keep_originals
                  ? '这台电脑会保存对话原文。'
                  : '这台电脑不会保存对话原文。'}
                {preferences.sync
                  ? preferences.sync_originals && preferences.keep_originals
                    ? '原文、记忆和摘要会同步到你的个人服务。'
                    : '记忆和摘要会同步到你的个人服务。摘要可能包含部分原话。'
                  : '同步已暂停。'}
                {preferences.external_analysis &&
                  status.system_one_mode === 'inline' &&
                  '反馈分析服务会收到相关片段。'}
                {status.model?.connected &&
                  '如需用语言模型处理导入的对话，请在「语言模型」中选择「处理已有对话」。'}
              </p>
            </div>
          )}
          <Failure error={load.error} />
          {load.error && <small>已导入的记录会保留。重试时会跳过重复记录。</small>}
          <div className="actions">
            {!load.isPending && (
              <Button variant="outline" onClick={() => setOpen(false)}>
                {report ? '完成' : '关闭'}
              </Button>
            )}
            {running ? (
              <Button variant="outline" disabled={stopping} onClick={() => cancel.mutate()}>
                {stopping ? '正在停止…' : '停止导入'}
              </Button>
            ) : (
              !report &&
              preferences.observe && (
                <Button variant="default" disabled={load.isPending} onClick={() => load.mutate()}>
                  {load.isPending ? '正在导入…' : '选择 JSONL 文件'}
                </Button>
              )
            )}
          </div>
        </Overlay>
      )}
    </>
  )
}
