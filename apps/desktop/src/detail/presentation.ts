import type { Detail, Entity, Episode, Knowledge, Link } from '../data/contracts'
import { hostName, origins, time, titleKey, validity } from '../shared/format'
import { descriptive, projectScope } from '../shared/knowledge'

export type Attribute = { label: string; text: string }

function newInformation(title: string, fields: [string, string | null | undefined][]) {
  const seen = new Set([titleKey(title)])
  const rows: Attribute[] = []
  for (const [label, text] of fields) {
    if (!text?.trim() || seen.has(titleKey(text))) continue
    seen.add(titleKey(text))
    rows.push({ label, text })
  }
  return rows
}

export function usage({ current }: Knowledge) {
  const { meaning, validity: state, replaced, evidence, period } = current
  const { claim, statement, scope, only_here, rationale, guidance, conditions, exceptions } =
    meaning
  const project = claim?.application
  const instruction = !descriptive(claim)
  const conversations = new Set(evidence.map((e) => e.experience)).size
  const warning = replaced
    ? '已被后续陈述取代'
    : state === 'revoked'
      ? validity[state]
      : project?.status === 'unresolved'
        ? '适用项目待确认'
        : state !== 'active'
          ? validity[state]
          : ''
  const canNarrow =
    instruction &&
    state !== 'revoked' &&
    project?.status !== 'unresolved' &&
    !only_here &&
    conversations === 1

  // A project mentioned in the source does not establish the scope of a preference.
  let limit = ''
  let projectNote = ''
  if (instruction && only_here) limit = '仅限当时的对话'
  else if (instruction && project) {
    switch (project.status) {
      case 'projects': {
        const names = new Set(project.projects.map((p) => p.name))
        limit = '仅限 ' + projectScope(project, names.size !== project.projects.length)
        break
      }
      case 'all_projects':
        limit = '所有项目'
        break
      case 'unresolved':
        projectNote = projectScope(project, true)
        break
      case 'unspecified':
        projectNote = '未指定'
        break
    }
  }
  const scopeText =
    instruction && !only_here && !['通用', '相关实体', '所有任务'].includes(scope) ? scope : ''
  const details = newInformation(statement, [
    ['适用范围', scopeText],
    ['适用项目', projectNote],
    ['执行方式', instruction && state === 'active' ? guidance : null],
    ['理由', rationale],
    [
      '录入时间',
      period && period.recorded_at !== period.valid_at ? time(period.recorded_at, true) : null,
    ],
  ])
  const matchRules =
    instruction && (conditions.length || exceptions.length) ? { conditions, exceptions } : null
  return { warning, canNarrow, limit, details, instruction, matchRules }
}

export function summaryRows(goal: string, episode: Episode | null) {
  if (!episode) return []
  return newInformation(goal, [
    ['目标', episode.goal],
    ['行动', episode.action],
    ['结果', episode.outcome],
    ['反馈', episode.feedback],
  ])
}

export type RelatedItem = Link & { via?: Entity }

// A source already opens its conversation. Do not offer that same destination
// again via a shared entity, but keep distinct memories with identical titles.
export function relatedItems(pages: Detail[]) {
  const first = pages[0]
  const sources = new Set(
    pages.flatMap((p) => p.observations.items.map((e) => e.observation.experience)),
  )
  const unique = new Map<string, RelatedItem>()
  for (const page of pages) {
    for (const link of page.related.items) {
      const { id } = link.item
      if (!sources.has(id) && id !== first.document.id && !unique.has(id)) unique.set(id, link)
    }
  }
  for (const { item, entity } of first.connections ?? []) {
    if (sources.has(item.id) || item.id === first.document.id || unique.has(item.id)) continue
    unique.set(item.id, { item, relation: null, event: null, via: entity })
  }
  return Array.from(unique.values())
}

function preview({ item, relation }: RelatedItem) {
  const memory = item.kind === 'knowledge'
  const title = item.title || item.description
  const summary =
    item.description && titleKey(item.description) !== titleKey(title) ? item.description : ''
  const notes: string[] = []
  if (relation === 'contradicts') notes.push('与记忆不符')
  if (relation === 'qualifies') notes.push(item.origin === 'corrected' ? '记忆已更正' : '补充说明')
  if (item.validity && item.validity !== 'active') notes.push(validity[item.validity])
  else if (item.only_here) notes.push('仅限当时的对话')
  if (item.support > 1) notes.push(`${item.support} 段对话支持`)
  const origin = memory ? (item.origin ? origins[item.origin] : '') : hostName(item.topic)
  // Item.at records a document update for a memory, and the start for a conversation.
  const date = time(item.at, true) + (memory ? ' 更新' : '')
  return { item, title, summary, notes, origin, date }
}

export function relatedGroups(links: RelatedItem[]) {
  const groups = new Map<string, { via?: Entity; rows: ReturnType<typeof preview>[] }>()
  for (const link of links) {
    const { via } = link
    const key = via ? JSON.stringify([via.kind, via.identity, via.name]) : ''
    const group = groups.get(key) ?? { via, rows: [] }
    group.rows.push(preview(link))
    groups.set(key, group)
  }
  return Array.from(groups, ([key, { via, rows }]) => {
    const common = (field: 'origin' | 'date') =>
      rows.length > 1 && rows.every((row) => row[field] === rows[0][field]) ? rows[0][field] : ''
    return { key, via, rows, origin: common('origin'), date: common('date') }
  })
}
