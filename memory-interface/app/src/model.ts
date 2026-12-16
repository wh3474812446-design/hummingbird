// Tauri 序列化字段与 src-tauri/src/model.rs 一一对应。
export type Snapshot = Partial<Omit<Scene & Item, 'replaces'> & Stage & Person & Block>
export interface ImportRow {
  line?: number
  index?: number
  status?: string
  reason?: string
  id?: string
  text?: string
  error?: string
}
export interface Scene {
  id: string
  scene: string
  judgment: string
  kind: string
  scope: string
  basis: string
  decided_by: string
  people: string[]
  occurred: string
  stated_at: string
  created_at: string
  timezone: string
  supports: string[]
  contradicts: string[]
  replaces: string
  session_title: string
  agent: string
  session: string
  batch: string
  spec: string
  status: string
}
export interface Item {
  id: string
  text: string
  part: string
  person: string
  basis: string
  scenes: string[]
  confirms: string[]
  contradicts: string[]
  derived: string[]
  changed: boolean
  people: string[]
  date: string
  yearly: boolean
  expires_at: string
  replaces: string[]
  pinned: boolean
  order: number
  status: string
  user_at: string
  agent: string
  session: string
  batch: string
  created_at: string
  updated_at: string
  stated_at: string
  spec: string
  reads: number
}
export interface Part {
  blocked: boolean
  limit: number
}
export interface Stage {
  id: string
  name: string
  start: string
  end: string
  background: string
  scenes: string[]
  agent: string
  session: string
  batch: string
  user_at: string
  created_at: string
  updated_at: string
  updated_by: string
  ended_by: string
  status: string
}
export interface Person {
  id: string
  name: string
  aliases: string[]
  relation: string
  created_at: string
  status: string
  merged_into: string
}
export interface Block {
  id: string
  section: string
  text: string
  based_on: string[]
  status: string
  agent: string
  updated_at: string
  spec: string
}
export interface Line {
  text: string
  ids: string[]
}
export interface Batch {
  id: string
  kind: string
  source: string
  scene: string
  agent: string
  session: string
  created_at: string
  rows: ImportRow[]
  status: string
}
export interface Read {
  running: boolean
  error: string
  id: string
  at: string
  agent: string
  session: string
  tool: string
  query: string
  alternatives: string[]
  ids: string[]
  version: number
}
export interface Settings {
  language: string
  onboarded: boolean
  updates: boolean
  paused: boolean
  blocked: string[]
  sensitive: string[]
  backup_dir: string
  seen_at: string
}
export interface Change {
  id: string
  at: string
  agent: string
  action: string
  reason: string
  write: string
  diffs: Diff[]
  undo_of: string[]
  skipped: string[]
  undone: boolean
}
export interface Diff {
  id: string
  before: Snapshot | null
  after: Snapshot | null
}
export interface Version {
  sources: string[]
  pending?: Record<string, string[]>
  change: string
  version: number
  at: string
  agent: string
  model: Record<string, Line[]>
}
export interface Access {
  id: string
  name: string
  path: string
  read: boolean
  write: boolean
  status: string
  requested_at: string
  approved_at: string
}
export interface Visit {
  spec: string
  prompts: number
  attempts: number
  succeeded: number
  id: string
  client: string
  agent: string
  at: string
  opened: boolean
  wrote: boolean
  updated: boolean
  errors: string[]
}
export interface Write {
  id: string
  agent: string
  session: string
  batch: string
  at: string
  title: string
  ids: string[]
  undone: boolean
}
export interface State {
  revision: number
  scenes: Scene[]
  items: Item[]
  stages: Stage[]
  people: Person[]
  blocks: Block[]
  batches: Batch[]
  reads: Read[]
  parts: Record<string, Part>
  settings: Settings
  model: Record<string, Line[]>
  pending: Record<string, string[]>
  changes: Change[]
  versions: Version[]
  access: Access[]
  visits: Visit[]
  writes: Write[]
  data_dir: string
  warning: string
}
