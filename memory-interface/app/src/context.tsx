import { createContext, useContext } from 'react'
import { Link } from './common'
import type { Action, Kind, Preview } from './api'
import type { Library, Page } from './library'
import type { Access, State } from './model'

export type Editor = { kind: Kind; id?: string; end?: boolean; merge?: boolean; base: string }
export type Sheet =
  | { name: 'first' | 'settings' | 'export' | 'restore' | 'connect' }
  | { name: 'approve'; agent: Access }
  | { name: 'purge'; id: string }
export type Menu =
  | { name: 'files' | 'part'; anchor: DOMRect }
  | {
      name: 'confirm'
      anchor: DOMRect
      action: Action
      label: string
      effects: string[]
      skipped: string[]
      revision: number
      rebase?: (latest: State) => number
    }
export type Run = (
  action: Action,
  opts?: {
    anchor?: DOMRect
    label?: string
    revision?: number
    rebase?: (latest: State) => number
    // 用户在弹窗里确认过的后果。版本变了而后果没变时照常执行，后果变了交给 refresh 重新列出。
    confirmed?: { effects: string[]; skipped: string[] }
    refresh?: (fresh: Preview) => void
    done?: (state: State) => void
  },
) => Promise<void>
interface UI {
  lib: Library
  page: Page & { sel: string }
  select: (id: string) => void
  expand: (id: string) => void
  go: (page: Page) => void
  edit?: Editor
  setEdit: (edit?: Omit<Editor, 'base'>) => void
  sheet?: Sheet
  setSheet: (sheet?: Sheet) => void
  menu?: Menu
  setMenu: (menu?: Menu) => void
  run: Run
  error: string
  fail: (err: unknown) => void
  busy: boolean
}
export const UIContext = createContext<UI | null>(null)
export function useUI() {
  const ui = useContext(UIContext)
  if (!ui) throw new Error('界面未就绪')
  return ui
}
export function RefLink({ id, label }: { id: string; label?: string }) {
  const { lib, go } = useUI()
  const p = lib.resolve(id)
  return p ? <Link onClick={() => go(p)}>{label || id}</Link> : <>{label || id}</>
}
export function Names({ values }: { values: string[] }) {
  const { lib } = useUI()
  return values.map((name, i) => {
    const p = lib.contacts.get(name)
    return (
      <span key={i}>
        {i > 0 && '、'}
        {p ? <RefLink id={p.id} label={name} /> : name}
      </span>
    )
  })
}
