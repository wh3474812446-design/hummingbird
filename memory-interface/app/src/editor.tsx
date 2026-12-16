import { useState, type FormEvent, type ReactNode } from 'react'
import { Field } from './common'
import { useUI } from './context'
import { dayKey } from './dates'
import { rules, uniq, version, writable } from './library'
import type { State } from './model'

export function splitNames(text: string) {
  return uniq(text.split(/[、,，\n]/).map((s) => s.trim()))
}

function TextField({
  label,
  name,
  value,
  placeholder,
  focus,
}: {
  label: string
  name: string
  value?: string
  placeholder?: string
  focus?: boolean
}) {
  return (
    <Field label={label}>
      <input
        name={name}
        aria-label={label}
        autoFocus={focus}
        defaultValue={value}
        placeholder={placeholder}
      />
    </Field>
  )
}

export function EditorForm() {
  const { lib, page, edit, setEdit, run, busy, error } = useUI()
  const current = lib.byId.get(edit?.id || '')
  const [target, changeTarget] = useState(() => {
    const person = current?.person || (!current && page.view === 'people' ? lib.byId.get(page.sel)?.name : '')
    return person ? 'person:' + person : current?.part || page.sel
  })
  if (!edit) return null
  const { id, kind, base, end, merge } = edit
  const person = target.startsWith('person:') ? target.slice(7) : ''
  const part = person ? '' : target
  // 只有编辑对象本身被改过才算冲突，不能用草稿盖掉别处的修改。
  const rebase = (latest: State) => {
    if (version(latest, id) !== base) throw new Error('这条记录在你编辑期间已被改动，请取消后重新打开核对')
    return latest.revision
  }
  function submit(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    const form = new FormData(e.currentTarget)
    const get = (k: string) => String(form.get(k) || '').trim()
    const anchor = e.currentTarget.querySelector('button[type=submit]')!.getBoundingClientRect()
    if (merge && id) {
      run({ type: 'merge', id, into: get('into') }, { anchor, label: '合并', rebase })
      return
    }
    const people = splitNames(get('people'))
    const fields = {
      item: {
        text: get('text'),
        part,
        person,
        people,
        expires_at: get('expires_at'),
        pinned: form.has('pinned'),
        date: get('date'),
        yearly: !!get('date') && form.has('yearly'),
      },
      scene: { scene: get('scene'), judgment: get('judgment'), people, occurred: get('occurred') },
      stage: end
        ? { end: get('end') }
        : { name: get('name'), start: get('start'), end: get('end'), background: get('background') },
      person: { name: get('name'), relation: get('relation'), aliases: splitNames(get('aliases')) },
    }
    run({ type: 'save', kind, data: { id, ...fields[kind] } }, { anchor, label: '保存', rebase })
  }
  const people = <TextField label="涉及" name="people" value={current?.people?.join('、')} />
  const dates = '年、年-月或年-月-日'
  const body = (text: ReactNode, fields: ReactNode) => (
    <>
      {text}
      <div className="x">{fields}</div>
    </>
  )
  return (
    <form className="it open ed" onSubmit={submit}>
      {kind === 'scene' &&
        body(
          <textarea
            name="scene"
            aria-label="日记句"
            placeholder="日记句"
            autoFocus
            rows={2}
            defaultValue={current?.scene}
          />,
          <>
            <TextField name="judgment" label="判断" value={current?.judgment} />
            <TextField
              name="occurred"
              label="发生时间"
              placeholder={dates}
              value={current?.occurred ?? dayKey()}
            />
            {people}
          </>,
        )}
      {kind === 'item' &&
        body(
          <textarea name="text" aria-label="内容" autoFocus rows={2} defaultValue={current?.text} />,
          <>
            <Field label="部分">
              <select
                aria-label="部分"
                className="pop"
                value={target}
                onChange={(e) => changeTarget(e.target.value)}
              >
                <optgroup label="画像">
                  {writable.map((p) => (
                    <option key={p}>{p}</option>
                  ))}
                </optgroup>
                {lib.people.length > 0 && (
                  <optgroup label="身边的人">
                    {lib.people.map((p) => (
                      <option key={p.id} value={'person:' + p.name}>
                        {p.name}
                      </option>
                    ))}
                  </optgroup>
                )}
              </select>
            </Field>
            {people}
            <TextField name="expires_at" label="到期" value={current?.expires_at} placeholder="年-月-日" />
            {person && (
              <>
                <TextField name="date" label="要紧日子" value={current?.date} placeholder="月-日或年-月-日" />
                <Field label="">
                  <label className="inline">
                    <input type="checkbox" name="yearly" defaultChecked={current?.yearly} />
                    每年
                  </label>
                </Field>
              </>
            )}
            {part === rules && (
              <Field label="">
                <label className="inline">
                  <input type="checkbox" name="pinned" defaultChecked={current?.pinned} />
                  常驻
                </label>
              </Field>
            )}
          </>,
        )}
      {kind === 'stage' &&
        body(
          null,
          <>
            {!end && (
              <>
                <TextField name="name" label="名称" focus value={current?.name} />
                <TextField name="start" label="开始" placeholder={dates} value={current?.start} />
              </>
            )}
            <TextField
              name="end"
              label="结束"
              focus={end}
              placeholder={dates}
              value={end ? dayKey() : current?.end}
            />
            {!end && <TextField name="background" label="身份背景" value={current?.background} />}
          </>,
        )}
      {kind === 'person' &&
        body(
          null,
          merge ? (
            <Field label="合并到">
              <select name="into" aria-label="合并到" className="pop">
                {lib.people
                  .filter((p) => p.id !== id)
                  .map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
              </select>
            </Field>
          ) : (
            <>
              <TextField name="name" label="名字" focus value={current?.name} />
              <TextField name="aliases" label="别名" value={current?.aliases?.join('、')} />
              <TextField name="relation" label="关系" value={current?.relation} />
            </>
          ),
        )}
      {error && (
        <div role="alert" className="error">
          {error}
        </div>
      )}
      <div className="btns">
        <button type="button" className="btn" onClick={() => setEdit()}>
          取消
        </button>
        <button type="submit" disabled={busy} className="btn pri">
          {merge ? '合并' : '保存'}
        </button>
      </div>
    </form>
  )
}
