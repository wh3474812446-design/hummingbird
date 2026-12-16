import { Fragment } from 'react'
import { Dot, Field, Join, Link, Pin } from './common'
import { Names, RefLink, useUI } from './context'
import { clock, dateLabel, full, md, mdw } from './dates'
import { EditorForm } from './editor'
import { day, inStage, lineId, own, rules, sessions, stamp, summary, uniq } from './library'
import type { Item, Scene } from './model'
import { onDay, overlaps, period, shortPeriod } from './stages'

function SceneRow({ s }: { s: Scene }) {
  const { lib, page, expand, edit } = useUI()
  const opened = page.open === s.id
  if (edit?.id === s.id) return <EditorForm />
  const linked = lib.state.items.filter(
    (i) => i.scenes.includes(s.id) || i.confirms.includes(s.id) || s.supports.includes(i.id),
  )
  const opposites = uniq([
    ...s.contradicts,
    ...lib.state.items.filter((i) => i.contradicts.includes(s.id)).map((i) => i.id),
  ])
  const stages = lib.stages.filter((j) => j.scenes.includes(s.id))
  const event = (id: string) =>
    lib.changes
      .find((c) =>
        c.diffs.some(
          (d) => d.id === id && d.after?.scenes?.includes(s.id) && !d.before?.scenes?.includes(s.id),
        ),
      )
      ?.diffs.find((d) => d.id === id)
  const stageEvent = (id: string) => {
    const d = event(id)
    return d?.before ? (d.after?.end && !d.before.end ? '结束' : '修改') : '开始'
  }
  const refs = [
    ...linked.filter((i) => i.status === '当前').map((i) => i.id),
    ...stages.filter((j) => stageEvent(j.id) === '开始').map((j) => j.id),
    ...opposites,
  ]
  const tag = s.kind === '其他' ? (s.batch ? '导入' : s.agent === '你' ? '你写的' : s.kind) : s.kind
  return (
    <div className={'it' + (opened ? ' open' : '')} onClick={() => expand(s.id)}>
      <span>{s.scene}</span>
      <span className="tg">
        {[tag, s.scope].filter(Boolean).join(' · ')}
        {!!refs.length && (
          <>
            {' '}
            →{' '}
            <Join
              values={refs}
              separator=" "
              render={(id) => (
                <>
                  {opposites.includes(id) && '反例 '}
                  <RefLink id={id} label={lib.byId.get(id)?.name} />
                </>
              )}
            />
          </>
        )}
      </span>
      {opened && (
        <div className="x">
          <Field label="判断">{s.judgment}</Field>
          <Field label="谁定的">{s.decided_by}</Field>
          <Field label="涉及">{!!s.people.length && <Names values={s.people} />}</Field>
          <Field label="发生时间">{s.occurred && s.occurred !== day(s) && s.occurred}</Field>
          <Field label="画像">
            {!!(linked.length + opposites.length) &&
              uniq([...linked.map((x) => x.id), ...opposites]).map((id) => {
                const x = lib.byId.get(id)
                return (
                  <div key={id}>
                    {opposites.includes(id) && '反例 '}
                    <RefLink id={id} />　{x?.text}
                    {x?.status && x.status !== '当前' && '（' + x.status + '）'}
                  </div>
                )
              })}
          </Field>
          <Field label="阶段">
            {!!stages.length &&
              stages.map((j) => (
                <Fragment key={j.id}>
                  {stageEvent(j.id)} <RefLink id={j.id} label={j.name} />　
                </Fragment>
              ))}
          </Field>
        </div>
      )}
    </div>
  )
}

export function Timeline() {
  const { lib, page, edit, setSheet } = useUI()
  const scenes = lib.days.get(page.sel) || []
  const stages = onDay(lib.stages, page.sel)
  if (!scenes.length && !edit)
    return (
      <div className="paths">
        <button className="btn pri" onClick={() => setSheet({ name: 'connect' })}>
          接入 Agent
        </button>
      </div>
    )
  return (
    <>
      {edit && !edit.id && <EditorForm />}
      {scenes.length > 0 && (
        <>
          <h1>{mdw(page.sel)}</h1>
          <div className="meta">
            <Join
              values={stages.map((j) => j.id)}
              separator=" · "
              render={(id) => <RefLink id={id} label={lib.byId.get(id)?.name} />}
            />
          </div>
          <div className="tl">
            {sessions(scenes).map((rows) => {
              const s = rows[0]
              return (
                <div key={s.id} className="tn">
                  <div className="tm">{clock(stamp(s))}</div>
                  <div className="nd" />
                  <div>
                    <div className="th">
                      <b>{s.session_title || s.scene}</b>
                      <span>{s.agent}</span>
                    </div>
                    {rows.map((s) => (
                      <SceneRow key={s.id} s={s} />
                    ))}
                  </div>
                </div>
              )
            })}
          </div>
        </>
      )}
    </>
  )
}

export function Stages() {
  const { lib, page, edit, go } = useUI()
  const j = lib.stages.find((j) => j.id === page.sel)
  if (edit) return <EditorForm />
  if (!j) return null
  const parallel = lib.stages.filter((k) => overlaps(j, k))
  const associated = sessions(lib.scenes.filter((s) => inStage(s, j))).reverse()
  return (
    <>
      <h1>{j.name}</h1>
      <div className="meta">{period(j)}</div>
      <p>{j.background}</p>
      <div className="kv">
        <Field label="写入">
          {j.agent} · {md(j.created_at)}
        </Field>
        <Field label="结束">{j.ended_by && j.ended_by + ' · ' + md(j.updated_at)}</Field>
        <Field label="来源">
          {!!j.scenes.length &&
            j.scenes.map((id) => (
              <div key={id}>
                <RefLink id={id} />　{summary(lib.byId.get(id))}
              </div>
            ))}
        </Field>
        <Field label="同时期">
          {!!parallel.length && (
            <Join
              values={parallel.map((k) => k.id)}
              render={(id) => <RefLink id={id} label={lib.byId.get(id)?.name} />}
            />
          )}
        </Field>
      </div>
      {associated.length > 0 && <h3>这段时期</h3>}
      {associated.map(([s]) => (
        <div className="rowl" key={s.id} onClick={() => go({ view: 'timeline', sel: day(s), open: s.id })}>
          <span className="d">{md(day(s))}</span>
          <span>{s.agent === '你' ? s.scene : s.session_title || s.scene}</span>
          <span className="tg">{s.agent}</span>
        </div>
      ))}
    </>
  )
}

function Entry({ entry: x }: { entry: Item }) {
  const { lib, page, expand, edit, setEdit, go, run } = useUI()
  if (edit?.id === x.id) return <EditorForm />
  const opened = page.open === x.id
  const evidence = lib.scenes.filter(
    (s) => x.scenes.includes(s.id) || x.confirms.includes(s.id) || s.supports.includes(x.id),
  )
  const contrast = lib.scenes.filter((s) => s.contradicts.includes(x.id) || x.contradicts.includes(s.id))
  const counted = evidence.filter(own)
  const observers = uniq(counted.map((s) => s.agent))
  const agents = x.agent === '你' ? ['你'] : observers.length ? observers : [x.agent]
  const days = uniq(counted.map(day)).length
  const derived = lib.items.filter((i) => i.derived.includes(x.id))
  const refs = Object.entries(lib.state.model).flatMap(([section, lines]) =>
    lines
      .filter((l) => l.ids.includes(x.id))
      .map((l) => ({
        id: lineId(section, l.ids),
        title: [section, l.ids.find((id) => id.startsWith('B'))].filter(Boolean).join(' · '),
        text: l.text,
      })),
  )
  for (const b of lib.state.blocks.filter((b) => b.status === '已隐掉待重写' && b.based_on.includes(x.id))) {
    if (!refs.some((r) => r.title.endsWith(' · ' + b.id)))
      refs.push({ id: b.id, title: b.section + ' · ' + b.id, text: '1 段待重写' })
  }
  for (const [section, ids] of Object.entries(lib.state.pending)) {
    if (ids.includes(x.id)) refs.push({ id: 'pending:' + section, title: section, text: '未整合' })
  }
  const inferred = x.basis.includes('推断')
  const tag =
    x.status !== '当前'
      ? x.status
      : x.agent === '你'
        ? '你写的'
        : inferred
          ? '推断 · ' + days + ' 个日子'
          : '明说'
  const reads = lib.reads.filter((r) => r.ids.includes(x.id))
  const hist = lib.history(x)
  const edits = lib.changes.flatMap((change) =>
    change.diffs.flatMap((d) => {
      if (d.id !== x.id || !d.before?.text || !d.after?.text || d.before.text === d.after.text) return []
      return [{ id: change.id, text: d.before.text, at: change.at, agent: change.agent }]
    }),
  )
  const req = lib.items.filter((i) => i.part === rules)
  const index = req.indexOf(x)
  return (
    <div className={'it' + (opened ? ' open' : '')} onClick={() => expand(x.id)}>
      <span className={x.status === '停用' ? 'off' : ''}>
        {x.pinned && <Pin />}
        {x.text}
        {x.date && !x.text.includes(dateLabel(x.date)) && ' ' + dateLabel(x.date)}
        {x.yearly && ' · 每年'}
      </span>
      <span className="r">
        <span className="tg">
          {x.changed && '依据有变 · '}
          {tag}
        </span>
        <span className="av">
          {agents.map((a) => (
            <i key={a} title={a}>
              {a.slice(0, 1)}
            </i>
          ))}
        </span>
      </span>
      {opened && (
        <div className="x">
          <Field label="场景">
            {!!(evidence.length + contrast.length) &&
              lib.scenes
                .filter((s) => evidence.includes(s) || contrast.includes(s))
                .map((s) => (
                  <div className="ev" key={s.id}>
                    <RefLink id={s.id} label={md(day(s))} />　
                    {contrast.includes(s) && <span className="k2">反例</span>}
                    {!own(s) && (
                      <span className="k2">
                        {s.decided_by === 'Agent 代定' ? 'Agent 代定' : '采纳了建议'}
                      </span>
                    )}
                    {s.scene}
                  </div>
                ))}
          </Field>
          <Field label="强度">
            {inferred && (
              <>
                {counted.length} 个场景 · {days} 个日子 · {observers.length === 1 && <Dot />}
                {observers.length} 个 Agent · 反例 {contrast.filter(own).length}
              </>
            )}
          </Field>
          <Field label="归纳自">
            {!!x.derived.length && <Join values={x.derived} render={(id) => <RefLink id={id} />} />}
          </Field>
          <Field label="被归纳进">
            {!!derived.length && (
              <Join values={derived.map((i) => i.id)} render={(id) => <RefLink id={id} />} />
            )}
          </Field>
          <Field label="心智模型">
            {!!refs.length &&
              refs.map((r) => (
                <div key={r.id}>
                  <Link onClick={() => go({ view: 'model', open: r.id })}>{r.title}</Link>　{r.text}
                </div>
              ))}
          </Field>
          <Field label="到期">{x.expires_at && dateLabel(x.expires_at)}</Field>
          <Field label="涉及">{!!x.people.length && <Names values={x.people} />}</Field>
          <Field label="写入">
            {x.agent} · {md(x.created_at)}
          </Field>
          <Field label="读过">
            {!!reads.length &&
              uniq(reads.map((r) => r.agent))
                .map((a) => a + ' ' + reads.filter((r) => r.agent === a).length + ' 次')
                .join(' · ')}
          </Field>
          <Field label="历史">
            {!!(edits.length + hist.length) && (
              <>
                {edits.map((e) => (
                  <div key={e.id}>
                    <Link onClick={() => go({ view: 'changes', sel: e.id })}>
                      {md(e.at)} · {e.agent}
                    </Link>
                    　{e.text}
                  </div>
                ))}
                {hist.map((i) => (
                  <div key={i.id}>
                    {md(i.created_at)}　{i.text}
                  </div>
                ))}
              </>
            )}
          </Field>
          {x.person && (
            <Field label="条目">
              <div className="actions" onClick={(e) => e.stopPropagation()}>
                <Link onClick={() => setEdit({ kind: 'item', id: x.id })}>修改条目</Link>
                <button
                  className="lk"
                  onClick={(e) =>
                    run(
                      { type: 'delete', id: x.id },
                      { anchor: e.currentTarget.getBoundingClientRect(), label: '删除条目' },
                    )
                  }
                >
                  删除条目
                </button>
              </div>
            </Field>
          )}
          {index >= 0 && (
            <Field label="顺序">
              <div className="inline" onClick={(e) => e.stopPropagation()}>
                {[-1, 1].map((offset) => {
                  const next = req[index + offset]
                  const disabled = !next || next.pinned !== x.pinned || next.status !== x.status
                  return (
                    <button
                      key={offset}
                      className="lk"
                      disabled={disabled}
                      onClick={() =>
                        run({ type: 'save', kind: 'item', data: { id: x.id, order: index + offset } })
                      }
                    >
                      {offset < 0 ? '上移' : '下移'}
                    </button>
                  )
                })}
              </div>
            </Field>
          )}
        </div>
      )}
    </div>
  )
}

export function People() {
  const { lib, page, go, edit, setEdit } = useUI()
  const p = lib.people.find((p) => p.id === page.sel)
  if (edit?.kind === 'person')
    return (
      <>
        <h1>{edit.id ? p?.name : '身边的人'}</h1>
        <EditorForm />
      </>
    )
  if (!p) return null
  const mentions = (names: string[]) => names.some((n) => lib.contacts.get(n) === p)
  const entries = lib.items.filter((i) => lib.contacts.get(i.person) === p)
  const dates = entries.filter((i) => i.date)
  const mine = lib.items.filter((i) => i.part && mentions(i.people))
  const lived = lib.scenes.filter((s) => mentions(s.people)).reverse()
  const stages = lib.stages.filter((j) => lived.some((s) => inStage(s, j)))
  const model = lib.state.model['身边的人']?.find((l) => l.ids.includes(p.id))
  return (
    <>
      <h1>{p.name}</h1>
      <div className="kv">
        <Field label="关系">{p.relation || '—'}</Field>
        <Field label="别名">{p.aliases.join('、')}</Field>
        <Field label="要紧的日子">
          {!!dates.length && (
            <div className="ents dts">
              {dates.map((i) => (
                <Entry key={i.id} entry={i} />
              ))}
            </div>
          )}
        </Field>
        <Field label="心智模型">
          {model && (
            <Link onClick={() => go({ view: 'model', open: lineId('身边的人', model.ids) })}>
              {model.text}
            </Link>
          )}
        </Field>
      </div>
      <h3>
        关于{p.name}
        <Link onClick={() => setEdit({ kind: 'item' })}>添加条目</Link>
      </h3>
      <div className="ents">
        {edit && !edit.id && <EditorForm />}
        {entries
          .filter((i) => !i.date)
          .map((i) => (
            <Entry key={i.id} entry={i} />
          ))}
      </div>
      {mine.length > 0 && <h3>你的条目里提到{p.name}</h3>}
      {mine.map((i) => (
        <div
          key={i.id}
          className="it"
          data-jump
          onClick={() => go({ view: 'portrait', sel: i.part, open: i.id })}
        >
          <span>{i.text}</span>
          <span className="tg">{i.part}</span>
        </div>
      ))}
      <div className="hr" />
      {lived.length > 0 && <h3>一起经历的事</h3>}
      {lived.map((s) => (
        <div className="rowl" key={s.id} onClick={() => go({ view: 'timeline', sel: day(s), open: s.id })}>
          <span className="d">{md(day(s))}</span>
          <span>{s.scene}</span>
        </div>
      ))}
      {stages.length > 0 && <h3>出现过的阶段</h3>}
      <Join
        values={stages.map((j) => j.id)}
        render={(id) => <RefLink id={id} label={lib.byId.get(id)?.name} />}
      />
    </>
  )
}

export function Portrait() {
  const { lib, page, edit, go } = useUI()
  const part = page.sel
  return (
    <>
      <h1>{part}</h1>
      {part === '人生阶段' ? (
        ['当前', '过去'].map((status) => (
          <Fragment key={status}>
            <h3>{status}</h3>
            {lib.stages
              .filter((j) => !!j.end === (status === '过去'))
              .map((j) => (
                <div className="it" data-jump key={j.id} onClick={() => go({ view: 'stages', sel: j.id })}>
                  <span>{[j.name, j.background].filter(Boolean).join(' · ')}</span>
                  <span className="tg">{shortPeriod(j)}</span>
                </div>
              ))}
          </Fragment>
        ))
      ) : part === '身边的人' ? (
        lib.people.map((p) => (
          <div className="it" data-jump key={p.id} onClick={() => go({ view: 'people', sel: p.id })}>
            <span>
              {p.name}（{[p.relation, ...p.aliases].filter(Boolean).join('、')}）{' '}
              {lib.items
                .filter((i) => lib.contacts.get(i.person) === p)
                .map((i) => i.text)
                .join('；')}
            </span>
          </div>
        ))
      ) : (
        <div className="ents" style={{ marginTop: 8 }}>
          {edit && !edit.id && <EditorForm />}
          {lib.items
            .filter((i) => i.part === part)
            .map((i) => (
              <Entry key={i.id} entry={i} />
            ))}
        </div>
      )}
    </>
  )
}
