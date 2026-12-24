import { useMutation } from '@tanstack/react-query'
import type { ReactNode } from 'react'
import type { Assessment, Detail, Meaning } from '../data/contracts'
import { useLibrary } from '../data/library'
import { Confirm } from '../shared/controls'
import { Edit } from './Edit'

export type Action =
  'edit' | 'narrow' | 'resume' | 'revoke' | 'protect' | 'delete' | 'release' | 'capacity'
interface Props {
  evidence?: ReactNode
  action: Action
  document: Detail['document']
  projects?: Detail['projects']
  close: () => void
  saved: (s: string) => void
  removed: (s: string) => void
}

function summary(result: Assessment) {
  const subject = { original: '原文', summary: '这段摘要', understanding: '这条记忆' }[result.form]
  const reason = {
    protected: '已受保护，自动清理时会保留。',
    keep: '在时限内找到过，会继续保留。',
    insufficient_evidence: '会暂时保留。现有的查找记录不足以判断是否清理。',
    release: '已符合自动清理条件。这次检查没有删除它。',
  }[result.decision]
  if (!result.budget_ms) return '检索已暂停。请先在「检索与保留」里设置大于 0 的时间上限。'
  const counts = [
    result.success > 0 && '找到 ' + result.success + ' 次',
    result.misses > 0 && '未找到 ' + result.misses + ' 次',
    result.inconclusive > 0 && '无法判断 ' + result.inconclusive + ' 次',
  ].filter(Boolean)
  return (
    subject +
    reason +
    '近 30 天内，按 ' +
    result.budget_ms +
    ' 毫秒的时限检查，' +
    counts.join('，') +
    '。'
  )
}

export function Manage({ action, document: doc, projects, close, saved, removed, evidence }: Props) {
  const { api, library, refresh } = useLibrary()
  // Use the reviewed version so a concurrent edit from another device makes
  // the confirmation stale instead of silently changing the newer record.
  const identity = { id: doc.id, version: doc.version }
  const knowledge = doc.fact.kind === 'knowledge'
  const protectedItem =
    doc.fact.kind === 'knowledge' ? doc.fact.data.retention.protected : doc.fact.data.protected
  const sync = library.settings.values.sync
    ? '这项变更将同步到同一账号的其他设备。'
    : '同步已暂停。恢复后，其他设备会收到这项更改。'
  const mutation = useMutation({
    mutationFn: async (edit: Meaning | undefined) => {
      switch (action) {
        case 'edit':
        case 'narrow': {
          if (doc.fact.kind !== 'knowledge') throw Error('请选择一条记忆。')
          const meaning = edit ?? {
            ...doc.fact.data.current.meaning,
            scope: '只限这次',
            only_here: true,
            conditions: [],
          }
          await api.request('change', { ...identity, change: { operation: 'correct', meaning } })
          return {
            notice:
              action === 'narrow'
                ? '这条要求只在本次对话中生效。'
                : '已更新记忆，原来的对话没有改动。',
          }
        }
        case 'revoke':
        case 'resume':
          await api.request('change', { ...identity, change: { operation: action } })
          return {
            notice:
              action === 'revoke'
                ? '已撤销。你可以在「筛选记忆 → 已撤销」中恢复。'
                : '已恢复使用。',
          }
        case 'protect':
          await api.request('protect', { ...identity, enabled: !protectedItem })
          return { notice: protectedItem ? '已取消保护。' : '已保护，自动清理时会保留。' }
        case 'release': {
          const count = await api.request('release_originals', identity)
          return {
            notice: count
              ? '已删除 ' + count + ' 条原文，摘要已保留。'
              : '这段对话没有可删除的原文。',
          }
        }
        case 'capacity': {
          const result = await api.request('capacity', identity)
          return { notice: summary(result) }
        }
        case 'delete':
          await api.request('delete', identity)
          return { notice: (knowledge ? '记忆' : '对话') + '已删除。' + sync, removed: true }
      }
    },
    onSuccess: async (result) => {
      if (result.removed) removed(result.notice)
      else saved(result.notice)
      await refresh()
    },
  })
  const common = { busy: mutation.isPending, error: mutation.error }
  if (action === 'edit' && doc.fact.kind === 'knowledge')
    return (
      <Edit
        evidence={evidence}
        projects={projects}
        initial={doc.fact.data.current.meaning}
        {...common}
        close={close}
        save={(meaning) => mutation.mutate(meaning)}
      />
    )
  const descriptions = {
    edit: ['更正记忆', '', '更正'],
    narrow: [
      '这条要求只适用于这次对话吗？',
      '这条记忆会保留在这次对话中。以后处理其他任务时，Clumsies 不再沿用这条要求。',
      '只限这次',
    ],
    revoke: [
      '撤销这条记忆？',
      'Clumsies 将停止提供这条记忆。对话和更正记录会保留，你可以随时恢复。',
      '撤销记忆',
    ],
    resume: [
      '恢复使用这条记忆？',
      '下次遇到符合条件的问题，Clumsies 可以再次把这条记忆发给智能体。',
      '恢复使用',
    ],
    protect: protectedItem
      ? [
          '取消保护？',
          '取消后，这条记录将遵循自动清理设置。你明确提出的长期要求仍会保留。',
          '取消保护',
        ]
      : ['保护这' + (knowledge ? '条记忆' : '段对话') + '？', '自动清理时将保留这条记录。', '保护'],
    delete: knowledge
      ? ['删除这条记忆？', '这条记忆的所有版本都会永久删除。相关对话会保留。' + sync, '删除记忆']
      : [
          '删除这段对话？',
          '这段对话的原文、摘要和检索记录都会永久删除。Clumsies 会根据其他对话重新判断相关记忆是否仍然适用。' +
            sync,
          '删除对话',
        ],
    release: [
      '只删除这段对话的原文？',
      '摘要和相关记忆会保留。原文删除后无法恢复，也不能再逐字引用。' + sync,
      '删除原文',
    ],
    capacity: [
      '检查能否找回？',
      'Clumsies 会在你设置的时间内尝试找回' +
        (knowledge ? '这条记忆' : '对话摘要') +
        '。这次检查不会删除任何内容。',
      '开始检查',
    ],
  }
  const [title, description, label] = descriptions[action]
  return (
    <Confirm
      title={title}
      description={description}
      action={label}
      {...common}
      danger={['delete', 'release'].includes(action)}
      onCancel={close}
      onConfirm={() => mutation.mutate(undefined)}
    />
  )
}
