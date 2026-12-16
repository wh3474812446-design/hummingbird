import { Fragment, useEffect, useState, type ReactNode } from 'react'
import { api, type Kind } from './api'
import { Button, Dot } from './common'
import { useUI } from './context'
import { group, rel } from './dates'
import { Icon } from './icons'
import {
  lineId,
  parts,
  rowTitle,
  rules,
  sidebar,
  summary,
  uniq,
  versionTitle,
  views,
  type Page,
  type View,
} from './library'
import { accessAction, permissions, purgeable, readLabel, writeInfo } from './management'
import { chapter, onDay } from './stages'

export function Sidebar({
  hidden,
  toggle,
  home,
}: {
  hidden: boolean
  toggle: () => void
  home: (v: View) => void
}) {
  const { lib, page, run } = useUI()
  const paused = lib.state.settings.paused
  const button = (
    <Button title={hidden ? '显示侧栏' : '隐藏侧栏'} icon="side" className="gl" onClick={toggle} />
  )
  if (hidden)
    return (
      <div className="lead" data-tauri-drag-region>
        {button}
      </div>
    )
  return (
    <nav className="sb">
      <div className="drag" data-tauri-drag-region />
      <div className="sbtn">
        <Button
          title={paused ? '恢复读写' : '暂停读写'}
          icon={paused ? 'play' : 'pause'}
          className={paused ? 'gl pz' : 'gl'}
          onClick={() => run({ type: 'settings', data: { paused: !paused } })}
        />
        {button}
      </div>
      <div className="sbl">
        {sidebar.map(([h, children]) => (
          <Fragment key={h}>
            <div className="sbh">{h}</div>
            {children.map((v) => (
              <button key={v} className={'sbr' + (page.view === v ? ' on' : '')} onClick={() => home(v)}>
                <Icon name={views[v][1]} />
                <span className="n">{views[v][0]}</span>
                <span className="c">{lib.badges[v] || ''}</span>
              </button>
            ))}
          </Fragment>
        ))}
      </div>
    </nav>
  )
}

export function SearchResults({ query }: { query: string }) {
  const { lib, go, page, fail } = useUI()
  const [ids, setIds] = useState<string[]>()
  const [expanded, more] = useState<string[]>([])
  useEffect(() => {
    let stale = false
    setIds(undefined)
    more([])
    const t = setTimeout(
      () =>
        api
          .search(query)
          .then((ids) => {
            if (!stale) setIds(ids)
          })
          .catch((e) => {
            if (!stale) fail(e)
          }),
      100,
    )
    return () => {
      stale = true
      clearTimeout(t)
    }
  }, [query, lib.state.revision])
  if (!ids) return null
  if (!ids.length) return <div className="nores">没有结果</div>
  const groups: Record<string, string> = { S: '场景', P: '画像', J: '人生阶段', C: '身边的人', B: '心智模型' }
  const model = Object.entries(lib.state.model).flatMap(([section, lines]) =>
    lines
      .filter((l) => l.ids.some((id) => ids.includes(id)))
      .map((l) => ({
        title: l.text,
        subtitle: section,
        target: { view: 'model', open: lineId(section, l.ids) } as Page,
      })),
  )
  return Object.entries(groups).map(([prefix, label]) => {
    const rows =
      prefix === 'B'
        ? model
        : ids
            .filter((id) => id.startsWith(prefix))
            .flatMap((id) => {
              const obj = lib.byId.get(id),
                target = lib.resolve(id)
              if (!obj || !target) return []
              return [
                {
                  title: summary(obj),
                  subtitle: [id, obj.part || obj.person || obj.relation || obj.start || obj.kind]
                    .filter(Boolean)
                    .join(' · '),
                  target,
                },
              ]
            })
    if (!rows.length) return null
    const all = expanded.includes(prefix)
    return (
      <Fragment key={prefix}>
        <div className="sec">{label}</div>
        {rows.slice(0, all ? rows.length : 5).map(({ title, subtitle, target }, i) => (
          <Row
            key={i}
            on={
              page.view === target.view && (target.open ? page.open === target.open : target.sel === page.sel)
            }
            click={() => go(target)}
            title={title}
            subtitle={subtitle}
          />
        ))}
        {!all && rows.length > 5 && (
          <button className="more" onClick={() => more((prev) => [...prev, prefix])}>
            更多
          </button>
        )}
      </Fragment>
    )
  })
}

function Row({
  on,
  title,
  subtitle,
  click,
}: {
  on: boolean
  title: ReactNode
  subtitle: ReactNode
  click: () => void
}) {
  return (
    <button className={'row' + (on ? ' on' : '')} onClick={click}>
      <div className="t">{title}</div>
      <div className="s">{subtitle}</div>
    </button>
  )
}

export function List() {
  const { lib, page, select } = useUI()
  const row = (id: string, title: ReactNode, subtitle: ReactNode) => (
    <Row key={id} title={title} subtitle={subtitle} on={id === page.sel} click={() => select(id)} />
  )
  const grouped = <T extends { at: string }>(rows: T[], render: (x: T, i: number) => ReactNode) =>
    rows.map((x, i) => (
      <Fragment key={i}>
        {(!i || group(x.at) !== group(rows[i - 1].at)) && <div className="sec">{group(x.at)}</div>}
        {render(x, i)}
      </Fragment>
    ))
  switch (page.view) {
    case 'timeline': {
      let previous = ''
      return lib.keys.timeline.map((date) => {
        const scenes = lib.days.get(date)!
        const stages = onDay(lib.stages, date)
        const key = stages.map((j) => j.id).join(',')
        const title = previous !== key && chapter(stages)?.name
        previous = key
        return (
          <Fragment key={date}>
            {title && <div className="sec">{title}</div>}
            {row(
              date,
              uniq(scenes.map((s) => s.session_title || s.kind)).join('、'),
              <>
                <b>{rel(date)}</b>
                {scenes[0].scene}
              </>,
            )}
          </Fragment>
        )
      })
    }
    case 'people':
      return lib.people.map((p) => row(p.id, p.name, [p.relation, ...p.aliases].filter(Boolean).join(' · ')))
    case 'portrait':
      return parts.map(([header, names]) => (
        <Fragment key={header}>
          {header && <div className="sec">{header}</div>}
          {names.map((name) => {
            const values =
              name === '身边的人'
                ? lib.people.map((p) => p.name)
                : name === '人生阶段'
                  ? lib.stages.filter((j) => !j.end).map((j) => j.name)
                  : lib.items.filter((i) => i.part === name).map((i) => i.text)
            return row(
              name,
              name,
              <>
                <b>
                  {values.length} {name === '身边的人' ? '人' : name === '人生阶段' ? '段' : '条'}
                </b>
                {values.join('、')}
              </>,
            )
          })}
        </Fragment>
      ))
    case 'model':
      return grouped(lib.versions, (v, i) =>
        row(
          String(v.version),
          versionTitle(v, lib.versions[i + 1], lib.changes.find((c) => c.id === v.change)?.action),
          <>
            <b>{rel(v.at, true)}</b>
            {v.agent}
          </>,
        ),
      )
    case 'writes':
      return grouped(lib.writes, (w) => {
        const info = writeInfo(lib, w)
        return row(
          w.id,
          [w.agent, w.title].filter(Boolean).join(' · '),
          <>
            <b>{rel(w.at, true)}</b>
            {info.count} · {info.pending.length > 0 && <Dot />}
            {info.state}
          </>,
        )
      })
    case 'changes':
      return grouped(lib.changes, (c) =>
        row(
          c.id,
          rowTitle(c),
          <>
            <b>{rel(c.at, true)}</b>
            {c.action} · {c.agent}
            {c.undone && ' · 已撤销'}
          </>,
        ),
      )
    case 'reads':
      return grouped(lib.reads, (r) =>
        row(
          r.id,
          <>
            {r.running && <Dot />}
            {r.agent} · {readLabel(r)}
          </>,
          <>
            <b>{rel(r.at, true)}</b>
            {r.query || r.ids.join(' · ') || '—'}
          </>,
        ),
      )
    case 'access':
      return lib.access.map((a) =>
        row(
          a.id,
          a.name,
          <>
            {a.status === '待批准' && <Dot />}
            {permissions(a)}
          </>,
        ),
      )
  }
}

export function FilesButton({ wide = false }: { wide?: boolean }) {
  const { menu, setMenu } = useUI()
  return (
    <Button
      title="导出和导回"
      icon="more"
      className={wide ? 'cap o' : 'gl'}
      onClick={(e) =>
        setMenu(
          menu?.name === 'files'
            ? undefined
            : { name: 'files', anchor: e.currentTarget.getBoundingClientRect() },
        )
      }
    />
  )
}

export function Controls() {
  const { lib, page, setEdit, edit, run, setSheet, menu, setMenu, go } = useUI()
  const { view, sel, open } = page
  const item = lib.items.find((i) => i.id === open && i.part === sel)
  const scene = lib.days.get(sel)?.find((s) => s.id === open)
  const stage = lib.stages.find((j) => j.id === sel)
  const person = lib.people.find((p) => p.id === sel)
  const auto = sel === '人生阶段' ? 'stages' : sel === '身边的人' ? 'people' : null
  const kind: Partial<Record<View, Kind>> = {
    timeline: 'scene',
    portrait: 'item',
    people: 'person',
    stages: 'stage',
  }
  const entity = kind[view]
  if (entity) {
    const target = view === 'timeline' ? scene : view === 'people' ? person : view === 'stages' ? stage : item
    const disabled = !target || !!edit
    return (
      <>
        <Button
          title="新建"
          icon="compose"
          className="cap o"
          disabled={!!edit}
          onClick={() => (auto ? go({ view: auto }) : setEdit({ kind: entity }))}
        />
        <div className="cap">
          {view === 'stages' && (
            <Button
              title="结束"
              disabled={disabled || !!stage?.end}
              onClick={() => setEdit({ id: sel, kind: 'stage', end: true })}
            />
          )}
          {view === 'people' && lib.people.length > 1 && (
            <Button
              title="合并"
              disabled={disabled}
              onClick={() => setEdit({ id: sel, kind: 'person', merge: true })}
            />
          )}
          {view === 'portrait' && sel === rules && (
            <>
              <Button
                title={item?.pinned ? '取消常驻' : '常驻'}
                disabled={disabled}
                onClick={(e) =>
                  item &&
                  run(
                    { type: 'save', kind: 'item', data: { id: item.id, pinned: !item.pinned } },
                    { anchor: e.currentTarget.getBoundingClientRect() },
                  )
                }
              />
              <Button
                title={item?.status === '停用' ? '启用' : '停用'}
                disabled={disabled}
                onClick={(e) =>
                  item &&
                  run(
                    {
                      type: 'save',
                      kind: 'item',
                      data: { id: item.id, status: item.status === '停用' ? '当前' : '停用' },
                    },
                    { anchor: e.currentTarget.getBoundingClientRect() },
                  )
                }
              />
            </>
          )}
          <Button
            title={view === 'people' ? '修改联系人' : '修改'}
            icon="pencil"
            disabled={disabled}
            onClick={() => setEdit({ id: target?.id, kind: entity })}
          />
          <Button
            title={view === 'people' ? '删除联系人' : '删除'}
            icon="trash"
            disabled={disabled}
            onClick={(e) =>
              target &&
              run(
                { type: 'delete', id: target.id },
                {
                  anchor: e.currentTarget.getBoundingClientRect(),
                  label: view === 'people' ? '删除' + person?.name : '删除',
                },
              )
            }
          />
        </div>
        {view === 'portrait' && (
          <Button
            title="部分设置"
            className="cap o"
            icon="more"
            onClick={(e) =>
              setMenu(
                menu?.name === 'part'
                  ? undefined
                  : { name: 'part', anchor: e.currentTarget.getBoundingClientRect() },
              )
            }
          />
        )}
      </>
    )
  }
  if (view === 'access') {
    const a = lib.access.find((a) => a.id === sel)
    const connect = (
      <Button
        title="接入 Agent"
        icon="plug"
        className="cap o"
        onClick={() => setSheet({ name: 'connect' })}
      />
    )
    if (!a || a.status === '已撤销') return connect
    const request = a.status === '待批准'
    const paused = a.status === '已暂停'
    return (
      <>
        {connect}
        <div className="cap">
          {request || a.status === '已拒绝' ? (
            <>
              {request && (
                <Button title="拒绝" onClick={() => run(accessAction(a, '已拒绝', false, false))} />
              )}
              <Button title="批准" onClick={() => setSheet({ name: 'approve', agent: a })} />
            </>
          ) : (
            <>
              <Button
                title={paused ? '恢复' : '暂停'}
                onClick={() => run(accessAction(a, paused ? '已批准' : '已暂停'))}
              />
              <Button title="撤销授权" onClick={() => run(accessAction(a, '已撤销', false, false))} />
            </>
          )}
        </div>
      </>
    )
  }
  if (view === 'reads') return null
  const version = lib.versions.find((v) => String(v.version) === sel)
  const c = lib.changes.find((c) => c.id === (view === 'model' ? version?.change : sel))
  const w = lib.writes.find((w) => w.id === sel)
  const purge = view === 'changes' && c ? purgeable(c, lib) : []
  const disabled =
    view === 'writes'
      ? !w || w.undone
      : !c ||
        c.undone ||
        c.action === '彻底删除' ||
        (c.diffs.length > 0 && c.diffs.every((d) => d.after?.status === '已彻底删除'))
  return (
    <div className="cap">
      <Button
        title={w?.batch ? '整批撤销' : '撤销'}
        disabled={disabled}
        onClick={(e) =>
          run(
            { type: w ? 'undo_write' : 'undo', id: w?.id || c!.id },
            { anchor: e.currentTarget.getBoundingClientRect(), label: w?.batch ? '整批撤销' : '撤销' },
          )
        }
      />
      {view === 'changes' && (
        <Button
          title="彻底删除"
          disabled={purge.length !== 1}
          onClick={() => setSheet({ name: 'purge', id: purge[0].id })}
        />
      )}
    </div>
  )
}

export function PartMenu() {
  const { menu, lib, page, run } = useUI()
  if (menu?.name !== 'part') return null
  const id = page.sel
  const data = lib.state.parts[id] || { blocked: false, limit: 0 }
  return (
    <div
      className="menu"
      style={{ top: menu.anchor.bottom + 6, left: Math.min(innerWidth - 222, menu.anchor.left) }}
    >
      <button
        className="mi"
        aria-pressed={data.blocked}
        aria-label="以后不要写这一部分"
        onClick={() => run({ type: 'part', id, data: { ...data, blocked: !data.blocked } })}
      >
        以后不要写这一部分{data.blocked && ' ✓'}
      </button>
      <form
        className="mi"
        onSubmit={(e) => {
          e.preventDefault()
          const limit = Number(new FormData(e.currentTarget).get('limit'))
          run({ type: 'part', id, data: { ...data, limit } })
        }}
      >
        <label htmlFor="cap">数量上限</label>
        <input
          id="cap"
          name="limit"
          type="number"
          min="1"
          placeholder="不限"
          style={{ width: 58 }}
          defaultValue={data.limit || ''}
        />
        <button type="submit" aria-label="保存上限">
          ✓
        </button>
      </form>
    </div>
  )
}
