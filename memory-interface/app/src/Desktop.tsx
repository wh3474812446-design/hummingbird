import { Files, Purge } from './Files'
import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { api, errorText, type Action, type Preview } from './api'
import { UIContext, type Editor, type Sheet, type Menu, type Run } from './context'
import { Timeline, Stages, Portrait, People } from './records'
import { AccessDetail, Model, Writes, Changes, Reads } from './management'
import { library, version, views, type Page, type View } from './library'
import { List, SearchResults, PartMenu, Sidebar, FilesButton, Controls } from './navigation'
import { Settings, Approval, UpdateNotice } from './Settings'
import { Button } from './common'
import { StageChart } from './stages'
import { AppIcon, Icon } from './icons'
import type { State } from './model'

export function Desktop() {
  const [state, setState] = useState<State>()
  const [error, setError] = useState('')
  const fail = (e: unknown) => setError(errorText(e))
  useEffect(() => {
    api.snapshot().then(setState).catch(fail)
  }, [])
  if (!state) return <div role="alert">{error}</div>
  return (
    <Window
      state={state}
      setState={(next) =>
        setState((previous) => (previous && previous.revision > next.revision ? previous : next))
      }
    />
  )
}

const pages = {
  timeline: Timeline,
  stages: Stages,
  people: People,
  portrait: Portrait,
  model: Model,
  writes: Writes,
  changes: Changes,
  reads: Reads,
  access: AccessDetail,
}
function Window({ state, setState }: { state: State; setState: (data: State) => void }) {
  const [current, show] = useState<Page>({ view: 'timeline' })
  const listing = useRef<HTMLDivElement>(null)
  const reading = useRef<HTMLDivElement>(null)
  const positions = () => ({ list: listing.current?.scrollTop ?? 0, body: reading.current?.scrollTop ?? 0 })
  type Location = { page: Page; position: ReturnType<typeof positions> }
  const [back, stack] = useState<Location[]>([])
  const restore = useRef<Location['position'] | null>(null)
  useLayoutEffect(() => {
    if (!restore.current) {
      listing.current?.querySelector('.row.on,.gr.on')?.scrollIntoView?.({ block: 'nearest' })
      reading.current?.querySelector('.open')?.scrollIntoView?.({ block: 'nearest' })
      return
    }
    if (listing.current) listing.current.scrollTop = restore.current.list
    if (reading.current) reading.current.scrollTop = restore.current.body
    restore.current = null
  }, [current])
  const [edit, editing] = useState<Editor>()
  const previewEpoch = useRef(0)
  const [menu, setMenu] = useState<Menu>()
  const [sheet, setSheet] = useState<Sheet>()
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)
  const [hidden, hide] = useState(window.innerWidth < 960)
  useEffect(() => {
    let narrow = window.innerWidth < 960
    const resize = () => {
      const next = window.innerWidth < 960
      if (narrow !== next) {
        hide(next)
        narrow = next
      }
    }
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  }, [])
  const [query, setQuery] = useState('')
  const [origin, remember] = useState<Location>()
  function search(value: string) {
    if (!query && value) remember({ page, position: positions() })
    if (!value && origin) {
      restore.current = origin.position
      move(origin.page)
      remember(undefined)
      stack([])
    }
    setQuery(value)
  }
  useEffect(() => {
    function dismiss(e: KeyboardEvent) {
      if (e.metaKey && e.key === ',' && state.settings.onboarded) {
        e.preventDefault()
        setSheet({ name: 'settings' })
        return
      }
      if (e.key !== 'Escape') return
      previewEpoch.current++
      if (menu) setMenu(undefined)
      else if (sheet) setSheet(undefined)
      else if (edit) editing(undefined)
      else if (query) search('')
      setError('')
    }
    function close(e: MouseEvent) {
      if (!(e.target as HTMLElement).closest('.menu')) {
        previewEpoch.current++
        setMenu(undefined)
      }
    }
    document.addEventListener('keydown', dismiss)
    document.addEventListener('mousedown', close)
    return () => {
      document.removeEventListener('keydown', dismiss)
      document.removeEventListener('mousedown', close)
    }
  })
  const lib = library(state)
  const page = { ...current, sel: lib.choose(current) }
  const { view } = page
  const Body = pages[view]
  const fail = (e: unknown) => setError(errorText(e))
  const move = (next: Page) => {
    previewEpoch.current++
    editing(undefined)
    setMenu(undefined)
    setError('')
    show(next)
  }
  const go = (next: Page) => {
    stack([...back, { page, position: positions() }])
    move(next)
  }
  const home = (view: View) => {
    setQuery('')
    remember(undefined)
    stack([])
    move({ view })
  }
  const select = (sel: string) => {
    move({ view, sel })
    const agent = lib.requests.find((a) => a.id === sel)
    if (view === 'access' && agent) setSheet({ name: 'approve', agent })
  }
  const pending = lib.requests[0]
  useEffect(() => {
    if (pending && state.settings.onboarded) setSheet({ name: 'approve', agent: pending })
  }, [pending?.id, pending?.requested_at, state.settings.onboarded])
  const run: Run = async (action, opts = {}) => {
    if (busy) return
    setBusy(true)
    setError('')
    try {
      if (opts.anchor) {
        if (opts.rebase) opts.revision = opts.rebase(state)
        const request = ++previewEpoch.current
        let preview: Preview
        try {
          preview = await api.preview({ ...action, revision: opts.revision })
        } catch (e) {
          // 读取日志也会推进库版本。编辑对象没变时按最新版本再预览一次，草稿保留。
          if (!opts.rebase || !String(e).includes('已有变化')) throw e
          const latest = await api.snapshot()
          setState(latest)
          opts.revision = opts.rebase(latest)
          preview = await api.preview({ ...action, revision: opts.revision })
        }
        if (request !== previewEpoch.current) return
        if (action.type !== 'save' || preview.effects.length) {
          setMenu({
            name: 'confirm',
            action,
            anchor: opts.anchor,
            label: opts.label || '保存',
            rebase: opts.rebase,
            ...preview,
          })
          return
        }
        opts.revision = preview.revision
      }
      const result = await apply(action, opts)
      setState(result)
      if (action.type === 'save' && action.kind === 'person' && !edit?.id) {
        const created = result.people.find((p) => !lib.byId.has(p.id))
        if (created) show({ view: 'people', sel: created.id })
      }
      if (action.type !== 'settings' && action.type !== 'access' && action.type !== 'seen') editing(undefined)
      setMenu(undefined)
      opts.done?.(result)
    } catch (e) {
      fail(e)
    } finally {
      setBusy(false)
    }
  }
  // 确认弹窗打开后库里可能又有了变化，比如 Agent 读了一次。编辑对象没被改过、后果也和弹窗里
  // 列出的完全一样，才按最新版本执行；后果变了就重新列出，请用户再确认。
  async function apply(action: Action, opts: NonNullable<Parameters<Run>[1]>) {
    try {
      return await api.apply(action, opts.revision)
    } catch (e) {
      if (!opts.confirmed || !String(e).includes('已有变化')) throw e
      const latest = await api.snapshot()
      setState(latest)
      opts.rebase?.(latest)
      const fresh = await api.preview(action)
      const listed = (p: { effects: string[]; skipped: string[] }) => JSON.stringify([p.effects, p.skipped])
      if (listed(fresh) !== listed(opts.confirmed)) {
        opts.refresh?.(fresh)
        throw new Error('记忆库刚有变化，已重新列出后果，请核对后再确认')
      }
      return await api.apply(action, fresh.revision)
    }
  }
  useEffect(() => {
    const nav = api.onNavigate((name) => {
      if (name === 'settings') setSheet({ name: 'settings' })
      const [view, sel] = name.split(':')
      if (view === 'writes' || view === 'reads') {
        home(view)
        show({ view, sel })
      }
    })
    const reload = () => api.snapshot().then(setState).catch(fail)
    // An Agent may have connected between the initial snapshot and subscribing.

    async function updatesReady() {
      try {
        await updates
        await reload()
      } catch (e) {
        fail(e)
      }
    }
    const updates = api.onChanged(reload)
    void updatesReady()
    let midnight: number
    function schedule() {
      window.clearTimeout(midnight)
      const nextDay = new Date()
      nextDay.setHours(24, 0, 0, 0)
      midnight = window.setTimeout(rollover, Math.max(1, nextDay.getTime() - Date.now()))
    }
    function rollover() {
      void reload()
      schedule()
    }
    schedule()
    window.addEventListener('focus', rollover)
    return () => {
      window.clearTimeout(midnight)
      window.removeEventListener('focus', rollover)
      for (const unsub of [nav, updates]) unsub.then((f) => f()).catch(fail)
    }
  }, [])
  useEffect(() => {
    if (view === 'writes' && lib.newWrites.length) void run({ type: 'seen' })
  }, [view, lib.newWrites[0]?.at])
  const choose = (updates: boolean) => run({ type: 'settings', data: { updates, onboarded: true } })
  const wide = view === 'stages' && !query
  return (
    <UIContext.Provider
      value={{
        lib,
        page,
        select,
        expand: (id) => move({ ...page, open: page.open === id ? undefined : id }),
        go,
        edit,
        setEdit: (e) => {
          editing(e && { ...e, base: version(state, e.id) })
          setError('')
        },
        sheet,
        setSheet,
        menu,
        setMenu,
        run,
        error,
        fail,
        busy,
      }}
    >
      <div className={'win' + (hidden ? ' ns' : '')}>
        <Sidebar home={home} hidden={hidden} toggle={() => hide(!hidden)} />
        {!wide && (
          <div className="ls">
            <div className="lh" data-tauri-drag-region>
              <div className="t">{query ? '搜索' : views[view][0]}</div>
              <div className="s">{query ? '全部' : lib.counts[view] + ' ' + views[view][2]}</div>
              <FilesButton />
            </div>
            <div
              ref={listing}
              className="lb"
              key={view}
              role="region"
              aria-label={(query ? '搜索' : views[view][0]) + '列表'}
            >
              {query ? <SearchResults query={query} /> : <List />}
            </div>
          </div>
        )}
        <main className={'dt' + (wide ? ' wide' : '')}>
          <div className="tb" data-tauri-drag-region>
            {back.length > 0 && (
              <Button
                className="cap o"
                title="返回"
                icon="back"
                onClick={() => {
                  const previous = back.at(-1)!
                  restore.current = previous.position
                  move(previous.page)
                  stack(back.slice(0, -1))
                }}
              />
            )}
            {wide && (
              <>
                <div className="stages-heading" data-tauri-drag-region>
                  <b>人生阶段</b>
                  <span>{lib.stages.length} 段</span>
                </div>
                <FilesButton wide />
              </>
            )}
            <Controls />
            <div className="srch">
              <Icon name="search" />
              <input
                type="search"
                placeholder="搜索"
                aria-label="搜索"
                value={query}
                onChange={(e) => search(e.target.value)}
              />
            </div>
          </div>
          {wide && (
            <div ref={listing} className="gp" role="region" aria-label="人生阶段条带">
              <StageChart stages={lib.stages} selected={page.sel} select={select} />
            </div>
          )}
          <div
            ref={reading}
            className="db doc"
            key={view + page.sel}
            role="region"
            aria-label={views[view][0] + '正文'}
          >
            <Body />
          </div>
        </main>
        <PartMenu />
        <Files />
        <UpdateNotice />
        {sheet?.name === 'purge' && <Purge id={sheet.id} />}
        {menu?.name === 'confirm' && (
          <div
            role="dialog"
            className="menu pp"
            style={{
              width: 320,
              left: Math.max(8, Math.min(innerWidth - 328, menu.anchor.left)),
              top: menu.anchor.bottom < innerHeight / 2 ? menu.anchor.bottom + 6 : undefined,
              bottom: menu.anchor.bottom >= innerHeight / 2 ? innerHeight - menu.anchor.top + 4 : undefined,
            }}
          >
            <div className="pv sc">
              {[...menu.effects, ...menu.skipped].map((text, i) => (
                <p key={i}>{text}</p>
              ))}
            </div>
            <div className="btns">
              <button className="btn" onClick={() => setMenu(undefined)}>
                取消
              </button>
              <button
                className="btn pri"
                disabled={busy || (!menu.effects.length && !!menu.skipped.length)}
                onClick={() =>
                  run(menu.action, {
                    revision: menu.revision,
                    rebase: menu.rebase,
                    confirmed: menu,
                    refresh: (fresh) =>
                      setMenu((current) => (current?.name === 'confirm' ? { ...current, ...fresh } : current)),
                  })
                }
              >
                {menu.label}
              </button>
            </div>
          </div>
        )}
        {sheet?.name === 'connect' && (
          <>
            <div className="dim" />
            <div className="sheet" role="dialog">
              <div className="tt2">接入 Agent</div>
              <div>对你的 Agent 说</div>
              <div className="say">
                <span>接入我的 Hummingbird 记忆库</span>
                <button
                  className="btn"
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText('接入我的 Hummingbird 记忆库')
                    } catch (e) {
                      fail(e)
                    }
                  }}
                >
                  拷贝
                </button>
              </div>
              <div className="wait">等待连接…</div>
              <div className="btns">
                <button className="btn" onClick={() => setSheet(undefined)}>
                  完成
                </button>
              </div>
            </div>
          </>
        )}
        {sheet?.name === 'approve' && <Approval key={sheet.agent.id} />}
        {sheet?.name === 'settings' && <Settings />}
        {!state.settings.onboarded && (
          <>
            <div className="dim" />
            <div role="dialog" className="alert">
              <AppIcon />
              <b>自动检查更新？</b>
              <div className="btns">
                <button disabled={busy} className="btn" onClick={() => choose(false)}>
                  不检查
                </button>
                <button disabled={busy} className="btn pri" onClick={() => choose(true)}>
                  检查
                </button>
              </div>
            </div>
          </>
        )}
        {!edit && (error || state.warning) && (
          <div className="notice" role="alert">
            {error || state.warning}
          </div>
        )}
      </div>
    </UIContext.Provider>
  )
}
