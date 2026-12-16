import { Fragment } from 'react'
import { Diff, Dot, Field, Join, Link, Pin, Toggle } from './common'
import { RefLink, useUI } from './context'
import { DAY, full } from './dates'
import { lineId, rules, sections, summary, uniq, type Library } from './library'
import type { Access, Change, Line, Read, Snapshot, Version, Write } from './model'

export function readLabel(r: Read) {
  if (r.running) return '正在查时间线'
  if (r.tool === 'recall') return r.query ? '查画像' : '读心智模型'
  return r.tool === 'search_timeline' ? '查时间线' : r.tool === 'tidy' ? '整理' : r.tool
}
export function permissions(a: Access) {
  return a.status !== '已批准'
    ? a.status
    : a.read && a.write
      ? '可读写'
      : a.read
        ? '只读'
        : a.write
          ? '只写'
          : '无读写权限'
}
export function accessAction(a: Access, status: string, read = a.read, write = a.write) {
  return { type: 'access', id: a.id, status, read, write } as const
}

function ModelRow({
  line,
  section,
  version,
  oldText,
}: {
  line: Line
  section: string
  version: Version
  oldText?: string
}) {
  const { lib, page, expand } = useUI()
  const key = lineId(section, line.ids)
  const block = line.ids.find((x) => x.startsWith('B'))
  const pinned = section === rules && lib.byId.get(line.ids[0])?.pinned
  const open = page.open === key || (!!block && page.open === block)
  const last = (id: string) =>
    lib.changes
      .find((c) => c.at <= version.at && c.diffs.some((d) => d.id === id))
      ?.diffs.find((d) => d.id === id)?.after
  const b = block && last(block)
  const Element = block ? 'div' : 'li'
  return (
    <Element
      className={(block ? 'bk' : pinned ? 'p' : '') + (open ? ' open' : '')}
      onClick={() => expand(key)}
    >
      {pinned && <Pin />}
      {oldText !== undefined ? <Diff before={oldText} after={line.text} /> : line.text}
      {open && (
        <div className="x">
          <Field label="依据">
            {line.ids
              .filter((id) => id !== block)
              .map((id) => (
                <div key={id}>
                  <RefLink id={id} />　{summary(last(id)) || summary(lib.byId.get(id))}
                </div>
              ))}
          </Field>
          {b && (
            <Field label="更新">
              {b.agent} · {full(b.updated_at)}
            </Field>
          )}
        </div>
      )}
    </Element>
  )
}

export function Model() {
  const { lib, page, expand } = useUI()
  const index = lib.versions.findIndex((v) => String(v.version) === page.sel)
  const current = index <= 0
  const version = lib.versions[index]
  const model = current ? lib.state.model : version.model
  const previous = lib.versions[index + 1]?.model
  const showDiff =
    !current && !['整节重写', '整理'].includes(lib.changes.find((c) => c.id === version.change)?.action || '')
  const included = new Set(Object.values(model).flatMap((lines) => lines.flatMap((l) => l.ids)))
  const extras = new Map<string, number>()
  for (const i of lib.items) {
    if (included.has(i.id) || i.status !== '当前') continue
    const part = i.part || '身边的人'
    extras.set(part, (extras.get(part) || 0) + 1)
  }
  if (!version && !lib.items.length && !lib.stages.length && !lib.people.length) return null
  return (
    <>
      {sections.map((section, k) => {
        const lines = model[section] || []
        const old = showDiff ? previous?.[section] || [] : []
        const hidden = current
          ? lib.state.blocks.filter((b) => b.section === section && b.status === '已隐掉待重写')
          : []
        const pending = (current ? lib.state.pending : version.pending)?.[section] || []
        const pendingId = 'pending:' + section
        const elements = lines.map((line) => {
          const prior = old.find((l) => l.ids[0] === line.ids[0])
          return (
            <ModelRow
              key={lineId(section, line.ids)}
              line={line}
              section={section}
              version={version}
              oldText={showDiff ? prior?.text || '' : undefined}
            />
          )
        })
        old.forEach((l, i) => {
          if (!lines.some((line) => line.ids[0] === l.ids[0]))
            elements.splice(
              i,
              0,
              <div key={'old' + i} className="bk del">
                {l.text}
              </div>,
            )
        })
        hidden.forEach((b) => {
          const position = lib.state.blocks
            .filter((x) => x.section === section && x.status !== '已删除')
            .indexOf(b)
          elements.splice(
            position,
            0,
            <div
              className={'ph' + (page.open === b.id ? ' open' : '')}
              key={b.id}
              onClick={() => expand(b.id)}
            >
              <Dot />1 段待重写
              {page.open === b.id && (
                <div className="x">
                  <Field label="依据">
                    <Join values={b.based_on} render={(id) => <RefLink id={id} />} />
                  </Field>
                </div>
              )}
            </div>,
          )
        })
        const auto = [rules, '近期到期', '你的情况', '身边的人'].includes(section)
        return (
          <Fragment key={section}>
            <h2 style={k === 0 ? { marginTop: 0 } : undefined}>{section}</h2>
            {auto ? <ul className="ml">{elements}</ul> : elements}
            {pending.length > 0 && (
              <div
                className={'ph' + (page.open === pendingId ? ' open' : '')}
                onClick={() => expand(pendingId)}
              >
                <Dot />
                {pending.length} 条新内容未整合
                {page.open === pendingId && (
                  <div className="x">
                    <Field label="条目">
                      {pending.map((id) => (
                        <div key={id}>
                          <RefLink id={id} />　{summary(lib.byId.get(id))}
                        </div>
                      ))}
                    </Field>
                  </div>
                )}
              </div>
            )}
            {!elements.length && !pending.length && <div className="ph">—</div>}
          </Fragment>
        )
      })}
      {current && (
        <div className="foot">
          {extras.size > 0 &&
            '画像里另有' + [...extras].map(([k, n]) => k + ' ' + n + ' 条').join('、') + '。'}
          心智模型不够时，用 recall 带查询。
        </div>
      )}
    </>
  )
}

export function writeInfo(lib: Library, w: Write) {
  const batch = lib.state.batches.find((b) => b.id === w.batch)
  const changes = lib.changes.filter((c) => c.write === w.id)
  const diffs = changes.flatMap((c) => c.diffs)
  const scenes = w.ids.filter((id) => id.startsWith('S'))
  const extracted = diffs.filter(
    (d) =>
      d.id.startsWith('P') &&
      d.after &&
      (!d.before || (d.after.confirms?.length || 0) > (d.before.confirms?.length || 0)),
  )
  const affected = lib.versions.filter(
    (v) => v.sources?.includes(w.id) || changes.some((c) => c.id === v.change),
  )
  const pending = sections.filter((k) => lib.state.pending[k]?.some((id) => w.ids.includes(id)))
  const state = w.undone ? '已撤销' : pending.length ? '待更新' : affected.length ? '已更新' : '无需更新'
  const count = batch
    ? '导入 ' +
      batch.rows.filter((r) => r.status === '新增').length +
      ' · 拒收 ' +
      batch.rows.filter((r) => r.status === '拒收').length
    : '场景 ' + scenes.length + ' · 提取 ' + extracted.length
  return { batch, changes, scenes, extracted, affected, pending, state, count }
}

export function Writes() {
  const { lib, page, go } = useUI()
  const w = lib.writes.find((w) => w.id === page.sel)
  if (!w) return null
  const { batch, scenes, extracted, affected, pending, state } = writeInfo(lib, w)
  const row = (id: string, tag: string, text?: string) => {
    const target = lib.resolve(id)
    return (
      <div key={id} className="it" data-jump onClick={() => target && go(target)}>
        <span>{text || summary(lib.byId.get(id)) || lib.byId.get(id)?.status}</span>
        <span className="tg">
          {tag} {id}
        </span>
      </div>
    )
  }
  return (
    <>
      <h1>{w.title || w.agent}</h1>
      <div className="meta">
        {w.agent} · {full(w.at)}
        {batch && ' · ' + batch.rows.length + ' 行'}
        {w.undone && ' · 已撤销'}
      </div>
      {batch && batch.rows.length > 0 ? (
        uniq(batch.rows.map((r) => r.status || '无状态')).map((status) => {
          const rows = batch.rows.filter((r) => (r.status || '无状态') === status)
          return (
            rows.length > 0 && (
              <Fragment key={status}>
                <h3>
                  {status} {rows.length}
                </h3>
                {rows.map((r, i) => (
                  <Fragment key={i}>
                    {r.id ? (
                      <>
                        {row(r.id, status, r.text)}
                        {r.reason && <div className="meta">{r.reason}</div>}
                      </>
                    ) : (
                      <div className="it">
                        <span>第 {r.line} 行</span>
                        <span>{r.reason}</span>
                      </div>
                    )}
                  </Fragment>
                ))}
              </Fragment>
            )
          )
        })
      ) : (
        <>
          <h3>场景</h3>
          {scenes.map((id) =>
            row(
              id,
              lib.byId
                .get(id)
                ?.contradicts?.map((k) => '反例 ' + k)
                .join(' · ') || '',
            ),
          )}
          <h3>提取</h3>
          {extracted.length ? (
            extracted.map((d, i) => (
              <Fragment key={i}>
                {row(
                  d.id,
                  d.before
                    ? '印证'
                    : lib.state.items.find((x) => x.id === d.id)?.replaces.length
                      ? '取代'
                      : '新建',
                  d.after?.text,
                )}
              </Fragment>
            ))
          ) : (
            <div className="ph">0 条</div>
          )}
        </>
      )}
      <h3>心智模型</h3>
      {pending.map((k) => (
        <div className="it" key={k}>
          <span>{k}</span>
          <span className="tg">
            <Dot />
            待更新
          </span>
        </div>
      ))}
      {affected.map((v) => {
        const previous = lib.versions.find((x) => x.version === v.version - 1)?.model
        return sections.map((section) => {
          const before = previous?.[section] || []
          const after = v.model[section] || []
          if (JSON.stringify(before) === JSON.stringify(after)) return null
          const writer = [rules, '你的情况', '身边的人', '近期到期'].includes(section) ? 'App' : v.agent
          return (
            <div key={v.version + section} className="it">
              <span>{section}</span>
              <span className="tg">{writer} 已更新</span>
              {after.map((line, i) => {
                const prior = before.find((x) => x.ids[0] === line.ids[0])
                return (
                  prior?.text !== line.text && (
                    <div className="dx" key={i}>
                      <Diff before={prior?.text || ''} after={line.text} />
                    </div>
                  )
                )
              })}
              {before
                .filter((x) => !after.some((l) => l.ids[0] === x.ids[0]))
                .map((line, i) => (
                  <div className="dx del" key={i}>
                    {line.text}
                  </div>
                ))}
            </div>
          )
        })
      })}
      {!affected.length && !pending.length && <div className="ph">{state}</div>}
    </>
  )
}

function snapshotLabel(x: Snapshot | null) {
  if (!x) return '—'
  if (x.status === '已彻底删除') return x.status
  return (
    [
      summary(x),
      x.judgment,
      x.people?.length ? '涉及 ' + x.people.join('、') : null,
      x.part === rules && x.order !== undefined ? '顺序 ' + (x.order + 1) : null,
      x.yearly ? '每年' : null,
      x.based_on?.length ? '依据 ' + x.based_on.join('、') : null,
      x.derived?.length ? '归纳自 ' + x.derived.join('、') : null,
      x.scenes?.length ? '来源 ' + x.scenes.join('、') : null,
      x.confirms?.length ? '印证 ' + x.confirms.join('、') : null,
      x.contradicts?.length ? '反例 ' + x.contradicts.join('、') : null,
      x.occurred,
      x.relation,
      ...(x.aliases || []),
      x.background,
      x.start,
      x.end,
      x.date,
      x.expires_at,
      x.part,
      x.person,
      x.pinned ? '常驻' : null,
      x.status,
    ]
      .filter(Boolean)
      .join(' · ') || '—'
  )
}
export function purgeable(c: Change, lib: Library) {
  return c.diffs.filter(
    (d) =>
      !c.undone &&
      /^[SP]/.test(d.id) &&
      d.before?.status !== d.after?.status &&
      ['已删除', '已忘记'].includes(d.after?.status || '') &&
      lib.byId.get(d.id)?.status === d.after?.status,
  )
}
export function Changes() {
  const { lib, page, setSheet, go } = useUI()
  const c = lib.changes.find((c) => c.id === page.sel)
  if (!c) return null
  const deleted = purgeable(c, lib)
  const labels: Record<string, string> = {
    B: '心智模型',
    S: '场景',
    J: '人生阶段',
    P: '画像条目',
    C: '联系人',
    I: '导入批次',
  }
  return (
    <>
      <h1>
        {c.action}
        {c.undone && ' · 已撤销'}
      </h1>
      <div className="meta">
        {c.agent} · {full(c.at)}
      </div>
      {c.diffs.map((d) => {
        const target = lib.resolve(d.id)
        return (
          <div className="kv" key={d.id}>
            <Field label={labels[d.id[0]] || '对象'}>
              {target?.view === 'changes' ? d.id : <RefLink id={d.id} />}
              {deleted.length > 1 && deleted.includes(d) && (
                <>
                  　<Link onClick={() => setSheet({ name: 'purge', id: d.id })}>彻底删除</Link>
                </>
              )}
            </Field>
            {d.after?.status === '已彻底删除' ? (
              <Field label="状态">已彻底删除</Field>
            ) : (
              <>
                <Field label="改之前">{snapshotLabel(d.before)}</Field>
                <Field label="改之后">{snapshotLabel(d.after)}</Field>
              </>
            )}
          </div>
        )
      })}
      <div className="kv">
        <Field label="理由">{c.reason}</Field>
        <Field label="撤销">
          {!!c.undo_of.length &&
            c.undo_of.map((id) => (
              <Link key={id} onClick={() => go({ view: 'changes', sel: id })}>
                {id}
              </Link>
            ))}
        </Field>
        <Field label="跳过">
          {!!c.skipped.length &&
            c.skipped.map((text, i) => {
              const change = text.match(/H[0-9]+/)?.[0]
              return (
                <div key={i}>
                  {change ? <Link onClick={() => go({ view: 'changes', sel: change })}>{text}</Link> : text}
                </div>
              )
            })}
        </Field>
      </div>
    </>
  )
}
export function Reads() {
  const { lib, page, go } = useUI()
  const r = lib.reads.find((r) => r.id === page.sel)
  if (!r) return null
  const version = lib.versions.find((v) => v.version === r.version)
  const client = lib.state.visits.find((v) => v.id === r.session)?.client
  const matches = lib.access.filter((a) => a.name === r.agent)
  const a = lib.access.find((a) => a.id === client) || (matches.length === 1 ? matches[0] : undefined)
  return (
    <>
      <h1>{readLabel(r)}</h1>
      <div className="meta">
        {a ? <Link onClick={() => go({ view: 'access', sel: a.id })}>{r.agent}</Link> : r.agent} ·{' '}
        {full(r.at)}
      </div>
      <div className="kv">
        <Field label="工具">{r.tool}</Field>
        <Field label="状态">
          {r.running ? (
            <>
              <Dot />
              查询中
            </>
          ) : (
            r.error
          )}
        </Field>
        <Field label="模型段落">
          {r.tool === 'recall' &&
            !r.query &&
            r.ids.filter(
              (id) =>
                id.startsWith('B') &&
                version &&
                Object.values(version.model)
                  .flat()
                  .some((line) => line.ids.includes(id)),
            ).length + ' 段'}
        </Field>
        <Field label="会话">{r.session}</Field>
        <Field label="查询">{[r.query, ...r.alternatives].filter(Boolean).join('　')}</Field>
        <Field label="读到">
          {r.ids.length
            ? r.ids.map((id) => {
                const line =
                  version &&
                  Object.entries(version.model).flatMap(([k, ls]) =>
                    ls.filter((l) => l.ids.includes(id)).map((l) => ({ k, l })),
                  )[0]
                if (id.startsWith('B') && line)
                  return (
                    <div key={id}>
                      <Link
                        onClick={() =>
                          go({ view: 'model', sel: String(r.version), open: lineId(line.k, line.l.ids) })
                        }
                      >
                        {id}
                      </Link>
                      　{line.l.text}
                    </div>
                  )
                return (
                  <div key={id}>
                    <RefLink id={id} />　{summary(lib.byId.get(id))}
                  </div>
                )
              })
            : '—'}
        </Field>
        <Field label="版本">
          {version && r.tool === 'recall' && !r.query && (
            <Link onClick={() => go({ view: 'model', sel: String(version.version) })}>
              {full(version.at)}
            </Link>
          )}
        </Field>
      </div>
    </>
  )
}

function Fraction({ value, total }: { value: number; total: number }) {
  return total > 0 ? (
    <>
      {value / total < 0.8 && <Dot />}
      {value} / {total}
    </>
  ) : (
    <>—</>
  )
}
export function AccessDetail() {
  const { lib, page, run } = useUI()
  const a = lib.access.find((a) => a.id === page.sel)
  if (!a) return null
  const allowed = ['已批准', '已暂停'].includes(a.status)
  const visits = lib.state.visits.filter((v) => v.client === a.id)
  const hasSession = (session: string) => visits.some((v) => v.id === session)
  const lastRead = lib.reads.find((r) => hasSession(r.session))
  const lastWrite = lib.writes.find((w) => hasSession(w.session))
  const recent = visits.filter((v) => Date.parse(v.at) >= Date.now() - 30 * DAY)
  const prompts = recent.reduce((total, v) => total + v.prompts, 0)
  const attempts = recent.reduce((total, v) => total + v.attempts, 0)
  const successes = recent.reduce((total, v) => total + v.succeeded, 0)
  const weekly = [3, 2, 1, 0].map((w) => {
    const period = recent.filter((v) => {
      const days = (Date.now() - Date.parse(v.at)) / DAY
      return days >= w * 7 && days < (w + 1) * 7
    })
    const n = lib.state.scenes.filter(
      (s) => period.some((v) => v.id === s.session) && ['否定', '修改'].includes(s.kind),
    ).length
    return period.length ? String(Math.round((n / period.length) * 100) / 100) : '—'
  })
  const errors = recent.flatMap((v) => v.errors)
  const written = lib.writes.filter((w) => recent.some((v) => v.id === w.session))
  const corrected = written.filter(
    (w) =>
      w.undone ||
      lib.changes.some(
        (c) =>
          c.agent === '你' &&
          !c.undone &&
          Date.parse(c.at) > Date.parse(w.at) &&
          c.diffs.some((d) => w.ids.includes(d.id)),
      ),
  )
  return (
    <>
      <h1>{a.name}</h1>
      <div className="meta">{a.path}</div>
      {allowed && (
        <div className="form">
          <div className="fr2">
            能读
            <Toggle
              title="能读"
              checked={a.read}
              set={(read) => run(accessAction(a, a.status, read, a.write))}
            />
          </div>
          <div className="fr2">
            能写
            <Toggle
              title="能写"
              checked={a.write}
              set={(write) => run(accessAction(a, a.status, a.read, write))}
            />
          </div>
        </div>
      )}
      <div className="kv">
        <Field label="状态">{a.status === '已批准' ? '已授权' : a.status}</Field>
        <Field label="请求">{!allowed && full(a.requested_at)}</Field>
        {allowed && (
          <>
            <Field label="批准">{full(a.approved_at)}</Field>
            <Field label="最近读取">{full(lastRead?.at)}</Field>
            <Field label="最近写入">{full(lastWrite?.at)}</Field>
          </>
        )}
      </div>
      {allowed && (
        <>
          <div className="hr" style={{ marginTop: 14 }} />
          <div className="kv">
            <Field label="统计">
              {recent.length ? '最近 30 天 · ' + recent.length + ' 次会话' : '最近 30 天没有会话'}
            </Field>
            {!!recent.length && (
              <>
                <Field label="开场读取">
                  <Fraction value={recent.filter((v) => v.opened).length} total={recent.length} />
                </Field>
                <Field label="变动后更新">
                  <Fraction value={attempts} total={prompts} />
                </Field>
                <Field label="更新成功">{attempts ? successes + ' / ' + attempts : '—'}</Field>
                <Field label="被纠正">{weekly.join(' → ')} 次/会话（按周）</Field>
                <Field label="抽取质量">
                  {uniq(recent.map((v) => v.spec || '未知')).map((spec) => {
                    const belongs = (w: Write) =>
                      recent.some((v) => v.id === w.session && (v.spec || '未知') === spec)
                    return (
                      <div key={spec}>
                        规范 {spec} · 你改过或撤销的 {corrected.filter(belongs).length} / 写入{' '}
                        {written.filter(belongs).length}
                      </div>
                    )
                  })}
                </Field>
                <Field label="拒收">
                  {uniq(errors)
                    .map((e) => e + ' ' + errors.filter((x) => x === e).length)
                    .join(' · ') || '—'}
                </Field>
              </>
            )}
          </div>
        </>
      )}
    </>
  )
}
