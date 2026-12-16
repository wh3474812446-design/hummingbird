import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { State } from './model'

export type Kind = 'scene' | 'stage' | 'item' | 'person'
export type Action =
  | { type: 'save'; kind: Kind; data: object }
  | { type: 'delete' | 'purge' | 'undo' | 'undo_write'; id: string }
  | { type: 'merge'; id: string; into: string }
  | { type: 'settings'; data: Partial<State['settings']> }
  | { type: 'part'; id: string; data: { blocked: boolean; limit: number } }
  | { type: 'access'; id: string; status: string; read: boolean; write: boolean }
  | { type: 'seen' }
  | { type: 'export' | 'restore'; digest?: string; path: string; format: 'jsonl' | 'markdown' }
export const errorText = (e: unknown) => (e instanceof Error ? e.message : String(e))
export type Preview = { digest?: string; effects: string[]; skipped: string[]; revision: number }

export const api = {
  connectionInfo: () => invoke<{ command: string; isolated: boolean }>('connection_info'),
  checkUpdates: () => invoke<string | null>('check_updates'),
  exportLibrary: (format: 'jsonl' | 'markdown', path: string) =>
    invoke<string>('export_library', { format, path }),
  snapshot: () => invoke<State>('snapshot'),
  search: (query: string) => invoke<string[]>('search', { query }),
  preview: (action: Action & { revision?: number }) => invoke<Preview>('preview', { action }),
  apply: (action: Action, revision?: number) => invoke<State>('apply', { action: { ...action, revision } }),
  onChanged: (fetch: () => void) => listen('changed', fetch),
  onNavigate: (go: (name: string) => void) => listen<string>('navigate', (e) => go(e.payload)),
}
