import { AppIcon } from './icons'
import { useState, useEffect } from 'react'
import { open } from '@tauri-apps/plugin-dialog'
import { api, type Preview } from './api'
import { useUI } from './context'

export function Files() {
  const { menu, setMenu, sheet, setSheet, fail, run, busy } = useUI()
  const [saved, setSaved] = useState('')
  const [saving, setSaving] = useState(false)
  useEffect(() => {
    if (!saved) return
    const timeout = window.setTimeout(() => setSaved(''), 6000)
    return () => window.clearTimeout(timeout)
  }, [saved])
  const [format, choose] = useState<'markdown' | 'jsonl'>('jsonl')
  const [target, setTarget] = useState<Preview & { path: string }>()
  function close() {
    setSheet()
    setTarget(undefined)
  }
  async function restore() {
    setMenu()
    try {
      const path = await open({ filters: [{ name: '完整迁移', extensions: ['jsonl'] }] })
      if (!path) return
      const info = await api.preview({ type: 'restore', format: 'jsonl', path })
      setTarget({ ...info, path })
      setSheet({ name: 'restore' })
    } catch (e) {
      fail(e)
    }
  }
  async function save() {
    if (saving) return
    setSaving(true)
    setSaved('')
    try {
      const path = await open({ directory: true, title: '选择导出位置' })
      if (path) {
        const output = await api.exportLibrary(format, path)
        close()
        setSaved(output)
      }
    } catch (e) {
      fail(e)
    } finally {
      setSaving(false)
    }
  }
  if (menu?.name === 'files')
    return (
      <div className="menu" style={{ top: menu.anchor.bottom + 6, left: menu.anchor.left }}>
        <button
          className="mi"
          onClick={() => {
            setMenu()
            setSheet({ name: 'export' })
          }}
        >
          导出…
        </button>
        <button className="mi" onClick={restore}>
          导回…
        </button>
      </div>
    )
  const cancel = (
    <button disabled={busy} className="btn" onClick={close}>
      取消
    </button>
  )
  if (sheet?.name === 'export')
    return (
      <>
        <div className="dim" />
        <div className="sheet" role="dialog">
          <div className="tt2">导出</div>
          {(['jsonl', 'markdown'] as const).map((key) => (
            <label className="rb" key={key}>
              <input type="radio" name="format" checked={format === key} onChange={() => choose(key)} />
              {key === 'jsonl' ? '完整迁移' : '阅读副本'}
              <span>{key === 'jsonl' ? 'JSONL' : 'Markdown'}</span>
            </label>
          ))}
          <div className="tx">导出的文件是明文。彻底删除也不会清除已导出的文件。</div>
          <div className="btns">
            {cancel}
            <button className="btn pri" disabled={busy || saving} onClick={save}>
              导出…
            </button>
          </div>
        </div>
      </>
    )
  if (sheet?.name === 'restore' && target)
    return (
      <>
        <div className="dim" />
        <div role="dialog" className="sheet">
          <div className="tt2">导回完整迁移</div>
          <div>{target.path}</div>
          {target.effects.map((t) => (
            <p key={t}>{t}</p>
          ))}
          <div className="btns">
            {cancel}
            <button
              disabled={busy}
              className="btn pri"
              onClick={() =>
                run(
                  { type: 'restore', format: 'jsonl', path: target.path, digest: target.digest },
                  {
                    revision: target.revision,
                    confirmed: target,
                    // 只更新后果和版本，文件摘要保留最初预览的那份，文件变了照样拒绝导回。
                    refresh: (fresh) =>
                      setTarget(
                        (t) => t && { ...t, effects: fresh.effects, skipped: fresh.skipped, revision: fresh.revision },
                      ),
                    done: close,
                  },
                )
              }
            >
              {target.effects.length > 1 ? '备份并导回' : '导回'}
            </button>
          </div>
        </div>
      </>
    )
  return saved && !sheet ? (
    <div className="notice" role="status">
      已导出至 {saved}
      <button aria-label="关闭提示" onClick={() => setSaved('')}>
        ×
      </button>
    </div>
  ) : null
}

export function Purge({ id }: { id: string }) {
  const { busy, run, setSheet, fail } = useUI()
  const [preview, show] = useState<Preview>()
  useEffect(() => {
    api.preview({ type: 'purge', id }).then(show).catch(fail)
  }, [id])
  if (!preview) return null
  return (
    <>
      <div className="dim" />
      <div className="alert w" role="dialog">
        <AppIcon />
        <b>彻底删除 {id}？</b>
        <div style={{ textAlign: 'left' }}>
          {preview.effects.map((t) => (
            <p key={t}>{t}</p>
          ))}
        </div>
        <div className="btns">
          <button className="btn" onClick={() => setSheet()}>
            取消
          </button>
          <button
            disabled={busy}
            className="btn pri"
            onClick={() =>
              run(
                { type: 'purge', id },
                { revision: preview.revision, confirmed: preview, refresh: show, done: () => setSheet() },
              )
            }
          >
            彻底删除
          </button>
        </div>
      </div>
    </>
  )
}
