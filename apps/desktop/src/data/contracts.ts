// Match the owner-facing replies in crates/bridge. Returning database rows
// here would expose fields that the desktop is not allowed to read.
export type Id = string
export type Host = 'codex' | 'claude'
export type Collection =
  | 'portrait'
  | 'activity'
  | 'memories'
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
  generation: number
  memories: number
  experiences: number
  sync: SyncStatus
  index: IndexStatus
}
export interface Status {
  version: string
  server: string
  system_one: string | null
  extractor: string | null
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
export type Origin = 'explicit' | 'corrected' | 'inferred' | 'principle'
export type Validity = 'active' | 'revoked' | 'candidate' | 'needs_clarification' | 'superseded'
export type Relation = 'supports' | 'contradicts' | 'qualifies'
export interface Item extends Version {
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
  id: Id
  at: number
  meaning: Meaning
  origin: Origin
  validity: Validity
  evidence: { experience: Id; observation: Id; relation: Relation; qualification: string | null }[]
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
  target: 'answer' | 'approach' | 'result' | 'external' | 'unknown'
  emotion: 'angry' | 'frustrated' | 'surprised' | 'pleased' | 'unknown'
  judge: 'local' | 'system_one' | 'user'
}
export interface Observed extends Version {
  availability: Availability
  original_version: Id | null
  observation: {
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
