import { Channel, invoke } from '@tauri-apps/api/core'
import type {
  Account,
  Assessment,
  Collection,
  Detail,
  GraphMatches,
  GraphSlice,
  GraphTarget,
  Host,
  Id,
  IdentityEdit,
  IdentityResult,
  ImportReport,
  IndexStatus,
  Item,
  Meaning,
  ModelCheck,
  ModelSource,
  Page,
  Provided,
  Settings,
  SourcePage,
  Status,
  Subject,
  SyncStatus,
  Version,
} from './contracts'

type Change = { operation: 'revoke' | 'resume' } | { operation: 'correct'; meaning: Meaning }
interface Operations {
  graph_overview: [undefined, GraphSlice]
  graph_search: [
    { collection: Collection; text: string; offset: number; limit: number },
    GraphMatches,
  ]
  graph_neighbors: [{ focus: GraphTarget; offset: number }, GraphSlice]
  entities: [{ text: string; offset: number }, Page<Subject>]
  entity_memories: [{ id: Id; offset: number }, Page<Item>]
  resolve_identity: [IdentityEdit, IdentityResult]
  detail: [{ id: Id; offset: number }, Detail]
  provided: [{ recall: Id }, Provided[]]
  source: [{ event: Id; version: Id | null; offset: number }, SourcePage]
  change: [Version & { change: Change }, Id]
  protect: [Version & { enabled: boolean }, Id]
  release_originals: [Version, number]
  delete: [Version, null]
  capacity: [Version, Assessment]
  configure: [Settings, Settings]
  check_model: [ModelSource, ModelCheck]
  connect_model: [{ ticket: Id; include_history: boolean }, null]
  disconnect_model: [{ version: Id }, null]
  retry_extraction: [{ version: Id }, null]
  preview_history: [undefined, { snapshot: Id; conversations: number; messages: number }]
  process_history: [{ snapshot: Id }, null]
  sync: [undefined, SyncStatus]
  rebuild: [undefined, IndexStatus]
  logout: [undefined, boolean]
}

export function message(error: unknown) {
  if (
    typeof error === 'object' &&
    error &&
    'message' in error &&
    typeof error.message === 'string'
  ) {
    return error.message
  }
  return '操作未完成，请重试。如果问题持续，请重新打开 Clumsies。'
}

export function readStatus() {
  return invoke<Status>('memory', { request: { command: { op: 'status' } } })
}

export function startMemorySpace() {
  return invoke<void>('start_memory_space')
}

export type Provider = 'github' | 'google'
export type Methods = Record<Provider | 'email', boolean>

export function loginMethods() {
  return invoke<Methods>('memory', { request: { command: { op: 'login_methods' } } })
}

export function sendEmail(email: string) {
  return invoke<{ id: Id; resend_after: number }>('memory', {
    request: { command: { op: 'send_email', args: { email } } },
  })
}

export function verifyEmail(id: Id, code: string) {
  return invoke<Account>('memory', {
    request: { command: { op: 'verify_email', args: { id, code } } },
  })
}

export function openSignIn(provider: Provider) {
  return invoke<Id>('open_sign_in', { provider })
}

export function cancelSignIn(id: Id) {
  return invoke<void>('memory', { request: { command: { op: 'cancel_login', args: { id } } } })
}

export function checkSignIn(id: Id) {
  return invoke<Account | null>('memory', {
    request: { command: { op: 'complete_login', args: { id } } },
  })
}

export function desktop(library: Id) {
  return {
    request<Op extends keyof Operations>(
      op: Op,
      ...args: Operations[Op][0] extends undefined ? [] : [Operations[Op][0]]
    ) {
      const command = args.length ? { op, args: args[0] } : { op }
      return invoke<Operations[Op][1]>('memory', { request: { library, command } })
    },
    connect(settings: Settings, host: Host, enabled: boolean) {
      return invoke<{ file: string; settings: Settings; connected: boolean }>('connect_host', {
        library,
        host,
        enabled,
        settings,
      })
    },
    importSession(update: (report: ImportReport) => void) {
      const progress = new Channel<ImportReport>()
      progress.onmessage = update
      return invoke<ImportReport | null>('import_session', { library, progress })
    },
    cancelImport() {
      return invoke<void>('cancel_import', { library })
    },
  }
}
