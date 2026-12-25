// Match the owner-facing replies in crates/bridge. Returning database rows
// here would expose fields that the desktop is not allowed to read.
export type Id = string
export type Host = 'codex' | 'claude'
export type Collection =
  | 'about_me'
  | 'activity'
  | 'memories'
  | 'facts'
  | 'instructions'
  | 'pending'
  | 'explicit'
  | 'inferred'
  | 'revoked'
  | 'experiences'
  | 'search'

export interface Preferences {
  budget_ms: number
  hosts: string[]
  observe: boolean
  recall: boolean
  keep_originals: boolean
  quote_originals: boolean
  sync: boolean
  sync_originals: boolean
  local_models: boolean
  external_analysis: boolean
  auto_release: boolean
}
export interface Settings {
  version: Id
  values: Preferences
  extraction?: { enabled: boolean; scope: Id; credential: Id | null }
}
export type ModelSource =
  | { source: 'environment' | 'saved' }
  | { source: 'saved_model'; credential: Id; model: string }
  | { source: 'manual'; url: string; model: string; api_key: string; private_http_origin?: string }
export interface ModelCheck {
  ticket: Id
  origin: string
  model: string
  conversations: number
  messages: number
}
export interface ModelStatus {
  origin: string
  model: string
  environment: boolean
  connected: boolean
  pending: number
  failed: number
}
export interface Account {
  id: Id
  library: Id
  device: Id
  server: string
  username: string
  expires_at: number
}
export interface SyncStatus {
  last_success: number | null
  last_error: string | null
  pending: number
  pending_devices: number
  devices: number
  deletions: number
  in_progress: boolean
}
export interface IndexStatus {
  ready: boolean
  models_ready: boolean
  last_error: string | null
  pending: number
}
export interface Library {
  account: Account
  settings: Settings
  installed_hosts?: string[]
  generation: number
  memories: number
  experiences: number
  sync: SyncStatus
  index: IndexStatus
}
export interface Status {
  version: string
  memory_space?: boolean
  model_restart_required?: boolean
  server: string
  system_one: string | null
  system_one_mode?: 'inline' | 'background' | null
  extractor: string | null
  model?: ModelStatus | null
  library: Library | null
}
export interface Page<T> {
  items: T[]
  next: number | null
}
export interface Version {
  id: Id
  version: Id
}
export interface IdentityEdit {
  from: Id
  action:
    | { op: 'split' | 'undo' }
    | { op: 'merge'; into: Id }
    | { op: 'rename'; name: string; kind?: string }
  statements: Version[]
}
export interface IdentityResult {
  node: Id
  statements: Version[]
}
export type GraphTarget = { kind: 'entity' | 'knowledge' | 'experience'; id: Id }
export interface GraphPoint {
  target: GraphTarget
  label: string
  category: string
  validity: Validity | null
}
export interface GraphEdge {
  source: Id
  target: Id
  predicate: string
  memory: Id
}
export interface MemoryState {
  first_observed_at: number | null
  last_observed_at: number | null
  last_recalled_at: number | null
  observations: number
  strength: number
  half_life_days: number
  salience: number | null
}

type NodeAttribute =
  { kind: 'label'; value: string } | { kind: 'property'; name: string; value: string }

export type NodeField = { memory: Id } & (NodeAttribute | { kind: 'alias'; value: string })

export interface NodeProfile {
  id: Id
  fields: NodeField[]
  state: MemoryState | null
}
export interface GraphSlice {
  profile?: NodeProfile
  nodes: GraphPoint[]
  edges: GraphEdge[]
  next: number | null
}
export interface GraphMatches {
  names: Page<Subject>
  results: Page<Item>
}

export type Origin = 'explicit' | 'corrected' | 'inferred' | 'principle'
export type Validity = 'active' | 'revoked' | 'candidate' | 'needs_clarification' | 'superseded'
export type Relation = 'supports' | 'contradicts' | 'qualifies'
export interface Entity {
  kind: string
  name: string
  identity?: Id
  anchor?: Id
  aliases?: string[]
}
export interface Subject {
  id: Id
  kind: string
  name: string
}
export type ProjectScope =
  | { status: 'unspecified'; observed_in?: Entity }
  | { status: 'projects'; projects: Entity[] }
  | { status: 'all_projects' }
  | { status: 'unresolved'; cue: string }
export interface Claim {
  attribute?: NodeAttribute
  predicate: string
  application: ProjectScope
  participants: { role: string; entity: Entity }[]
}
export interface Period {
  valid_at: number
  invalid_at: number | null
  recorded_at: number
  expired_at: number | null
}
export interface Item extends Version {
  application?: ProjectScope
  predicate?: string
  kind: 'knowledge' | 'experience'
  at: number
  topic: string
  title: string
  description: string
  previous: string | null
  scope: string | null
  only_here: boolean
  protected: boolean
  support: number
  origin: Origin | null
  validity: Validity | null
}
export interface Meaning {
  claim?: Claim
  topic: string
  title: string
  statement: string
  scope: string
  guidance: string
  rationale: string
  only_here: boolean
  conditions: string[][]
  exceptions: string[]
}
export interface Revision {
  identified_by?: Id
  bindings?: {
    previous: Id
    from: Id
    to: Id
    former_names?: string[]
    observation?: Id
  }[]
  period?: Period
  earlier_periods?: Period[]
  replaced?: boolean
  id: Id
  at: number
  meaning: Meaning
  origin: Origin
  validity: Validity
  evidence: {
    experience: Id
    observation: Id
    relation: Relation
    qualification: string | null
    recorded_at?: number
    // Half-open offsets in Unicode code points of the original observation.
    mentions?: { participant: number; start: number; end: number }[]
  }[]
}
export interface Knowledge {
  current: Revision
  history: Revision[]
  retention: { protected: boolean }
}
export interface Experience {
  goal: string
  host: string
  started_at: number
  protected: boolean
}
export type Fact = { kind: 'knowledge'; data: Knowledge } | { kind: 'experience'; data: Experience }
export interface Episode {
  observed_in?: Entity
  mixed_projects?: boolean
  goal: string
  action: string | null
  feedback: string | null
  outcome: string | null
}
export interface Link {
  item: Item
  relation: Relation | null
  event: Id | null
}
export type Availability =
  'full' | 'partial' | 'not_collected' | 'discarded' | 'not_on_device' | 'damaged'
export type Actor = 'user' | 'assistant' | 'tool' | 'result' | 'expectation'
export interface Feedback {
  assessment:
    | 'rejected'
    | 'accepted'
    | 'clarification'
    | 'new_goal'
    | 'stop'
    | 'correction'
    | 'execution_error'
    | 'external'
    | 'unknown'
  target: 'action' | 'answer' | 'approach' | 'result' | 'external' | 'unknown'
  emotion: 'angry' | 'frustrated' | 'surprised' | 'pleased' | 'unknown'
  judge: 'local' | 'system_one' | 'user'
}
export interface Observed extends Version {
  availability: Availability
  original_version: Id | null
  observation: {
    experience: Id
    observed_in?: Entity
    mentions?: Entity[]
    ambiguous?: boolean
    actor: Actor
    source: { host: string }
    occurred_at: number | null
    seen_at: number
    feedback: Feedback[]
  }
}
export interface SourcePage {
  version: Id | null
  text: string | null
  next: number | null
  availability: Availability
}
export interface Reference {
  id: Id
  revision: Id
  form: 'knowledge' | 'episode' | 'original'
}
export interface Provided {
  reference: Reference
  item: Item | null
  content?: {
    text: string
    historical: boolean
    partial: boolean
    scope: string | null
    application: ProjectScope | null
    only_here: boolean
    conditions: string[][]
    exceptions: string[]
    via: Reference | null
  } | null
  changed: boolean
  adopted: boolean | null
}
export interface Recall {
  id: Id
  at: number
  reason:
    | 'sufficient'
    | 'no_match'
    | 'deadline'
    | 'unavailable'
    | 'stopped'
    | 'correction'
    | 'execution_error'
    | 'no_consent'
  response: 'normal' | 'expand' | 'apply_correction' | 'stop' | 'fix_execution'
  allowance: { allowance_ms: number; budget_ms: number }
  elapsed_us: number
  offered: Reference[]
  used: Reference[] | null
}
export interface Detail {
  state?: MemoryState
  participants?: { role: string; subject: Subject }[]
  projects?: Entity[]
  connections?: { entity: Entity; item: Item }[]
  document: Version & { fact: Fact; changed_at: number }
  episode: Episode | null
  related: Page<Link>
  observations: Page<Observed>
  recalls: Page<Recall>
}
export interface ImportReport {
  stopped: boolean
  lines: number
  imported: number
  duplicates: number
  skipped: number
  partial: number
  invalid: number
  first_invalid_line: number | null
}
export interface Assessment {
  form: 'original' | 'summary' | 'understanding'
  budget_ms: number
  decision: 'protected' | 'keep' | 'insufficient_evidence' | 'release'
  success: number
  misses: number
  inconclusive: number
  released: boolean
}
