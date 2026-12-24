import type { Episode, Knowledge } from '../data/contracts'
import { time, titleKey, validity } from '../shared/format'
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
