import type { Claim, Entity, ProjectScope } from '../data/contracts'

export function projectLabel(e: Entity, identify = false) {
  return identify && e.identity ? e.name + '（' + e.identity.slice(0, 7) + '）' : e.name
}

export function projectScope(scope?: ProjectScope, full = false) {
  switch (scope?.status) {
    case 'all_projects':
      return '所有项目'
    case 'projects':
      return scope.projects.map((p) => projectLabel(p, full)).join('、')
    case 'unresolved':
      return full ? '“' + scope.cue + '”指向的项目待确认' : '项目待确认'
    case 'unspecified':
      if (scope.observed_in)
        return full
          ? '在 ' + projectLabel(scope.observed_in, true) + ' 提到，适用项目未指定'
          : '来自 ' + scope.observed_in.name
      return '未指定项目'
    default:
      return full ? '未记录适用项目' : ''
  }
}

const predicates: Record<string, string> = {
  object: '涉及',
  activity: '适用于',
  applies_to: '适用项目',
  purpose: '用途',
  time: '时间',
  action: '行动',
  source: '来源',
  context: '条件',
  location: '地点',
  uses: '使用',
  stopped_using: '不再使用',
  depends_on: '依赖',
  develops: '开发',
  maintains: '维护',
  responsible_for: '负责',
  works_for: '就职于',
  database_is: '数据库',
  led_by: '负责人',
  decided: '决定',
  assesses: '认为',
  also_known_as: '别名',
  has_label: '标签',
  has_property: '属性',
  founded: '创建',
  is_creator_of: '创建',
  founded_by: '创始人',
  has_founder: '创始人',
  states: '陈述',
  prefers: '偏好',
  requests: '要求',
  avoids: '避免',
  principle: '判断依据',
}

const instructions = new Map([
  ['prefers', '偏好'],
  ['requests', '要求'],
  ['avoids', '限制'],
  ['principle', '经验'],
])

export function memoryKind(predicate?: string) {
  if (predicate === 'has_label' || predicate === 'has_property' || predicate === 'also_known_as')
    return relationName(predicate)
  return predicate ? (instructions.get(predicate) ?? '事实') : '记忆'
}

export function descriptive(claim?: Claim): claim is Claim {
  return !!claim && !instructions.has(claim.predicate)
}

export function relationName(predicate: string) {
  return Object.hasOwn(predicates, predicate)
    ? predicates[predicate]
    : predicate.replaceAll('_', ' ')
}

const kinds: Record<string, string> = {
  date: '日期',
  assessment: '评价',
  event: '事件',
  concept: '概念',
  task: '任务',
  entity: '实体',
  person: '人物',
  project: '项目',
  technology: '技术',
  organization: '组织',
  activity: '活动',
  decision: '决定',
  format: '形式',
  alias: '别名',
  product: '产品',
  location: '地点',
  tool: '工具',
}
export function subjectKind(kind: string) {
  return Object.hasOwn(kinds, kind) ? kinds[kind] : kind.replaceAll('_', ' ')
}
