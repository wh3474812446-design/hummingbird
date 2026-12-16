import { splitNames } from './editor'
import { open } from '@tauri-apps/plugin-dialog'
import { useEffect, useState } from 'react'
import { api } from './api'
import { useUI } from './context'
import { Toggle } from './common'
import { Icon, AppIcon } from './icons'

export function Settings() {
  const { lib, setSheet, run, fail } = useUI()
  const [folder, selectFolder] = useState('')
  const [tab, select] = useState('通用')
  const [keyword, type] = useState('')
  const [words, editWords] = useState<string>()
  const prefs = lib.state.settings
  const save = (data: Partial<typeof prefs>) => run({ type: 'settings', data })
  return (
    <>
      <div className="dim" />
      <div className="swin" role="dialog" aria-label="设置">
        <div className="bar">
          <button className="tls" aria-label="关闭" onClick={() => setSheet()}>
            ×
          </button>
          {(
            [
              ['通用', 'gear'],
              ['记录', 'rec'],
              ['数据', 'disk'],
            ] as const
          ).map(([t, i]) => (
            <button key={t} className={'tab' + (tab === t ? ' on' : '')} onClick={() => select(t)}>
              <Icon name={i} />
              {t}
            </button>
          ))}
        </div>
        <div className="bd">
          {tab === '通用' && (
            <>
              <div className="fr">
                语言
                <select
                  className="pop"
                  aria-label="语言"
                  value={prefs.language}
                  onChange={(e) => save({ language: e.target.value })}
                >
                  <option value="zh-CN">简体中文</option>
                </select>
              </div>
              <div className="fr">
                自动检查更新
                <Toggle
                  title="自动检查更新"
                  checked={prefs.updates}
                  set={(updates) => save({ updates, onboarded: true })}
                />
              </div>
            </>
          )}
          {tab === '记录' && (
            <>
              <div className="fr">
                暂停读写
                <Toggle title="暂停读写" checked={prefs.paused} set={(paused) => save({ paused })} />
              </div>
              <div className="sgh">不要记</div>
              <form
                className="chips"
                onSubmit={(e) => {
                  e.preventDefault()
                  if (keyword.trim())
                    run(
                      {
                        type: 'settings',
                        data: { blocked: [...new Set([...prefs.blocked, keyword.trim()])] },
                      },
                      { done: () => type('') },
                    )
                }}
              >
                {prefs.blocked.map((k) => (
                  <button
                    type="button"
                    className="chip"
                    title="移除"
                    key={k}
                    onClick={() => save({ blocked: prefs.blocked.filter((t) => t !== k) })}
                  >
                    {k}
                  </button>
                ))}
                <input
                  aria-label="不要记"
                  placeholder="关键词"
                  value={keyword}
                  onChange={(e) => type(e.target.value)}
                />
                <button className="chip add">＋</button>
              </form>
              <div className="fr">
                敏感特征关键词
                <button className="pop" onClick={() => editWords(prefs.sensitive.join('、'))}>
                  编辑…
                </button>
              </div>
              {words !== undefined && (
                <>
                  <textarea
                    style={{ width: '100%' }}
                    aria-label="敏感特征关键词"
                    rows={6}
                    value={words}
                    onChange={(e) => editWords(e.target.value)}
                  />
                  <div className="btns">
                    <button className="btn" onClick={() => editWords(undefined)}>
                      取消
                    </button>
                    <button
                      className="btn pri"
                      onClick={() =>
                        run(
                          { type: 'settings', data: { sensitive: splitNames(words) } },
                          { done: () => editWords(undefined) },
                        )
                      }
                    >
                      保存
                    </button>
                  </div>
                </>
              )}
            </>
          )}
          {tab === '数据' && (
            <>
              <div className="fr">
                备份<span>每周</span>
              </div>
              <div className="fr">
                备份位置
                <button
                  className="pop"
                  onClick={async () => {
                    try {
                      const path = await open({ directory: true })
                      if (path) selectFolder(path)
                    } catch (e) {
                      fail(e)
                    }
                  }}
                >
                  {prefs.backup_dir || '选择文件夹…'}
                </button>
              </div>
              {folder && (
                <div className="tx">
                  备份为明文。选择网盘文件夹可能让同步服务读取这些内容。<p>{folder}</p>
                  <div className="btns">
                    <button className="btn" onClick={() => selectFolder('')}>
                      取消
                    </button>
                    <button
                      className="btn pri"
                      onClick={() =>
                        run(
                          { type: 'settings', data: { backup_dir: folder } },
                          { done: () => selectFolder('') },
                        )
                      }
                    >
                      使用此位置
                    </button>
                  </div>
                </div>
              )}
              <div className="fr">
                保留<span>最近 5 份</span>
              </div>
              <div className="fr">
                导出
                <button className="pop" onClick={() => setSheet({ name: 'export' })}>
                  JSONL / Markdown
                </button>
              </div>
              <div className="fr">
                数据位置<span className="v">{lib.state.data_dir}</span>
              </div>
            </>
          )}
        </div>
      </div>
    </>
  )
}

export function Approval({ onDecision }: { onDecision: (message: string) => void }) {
  const { sheet, setSheet, busy, run } = useUI()
  const [read, reading] = useState(true)
  const [write, writing] = useState(true)
  if (sheet?.name !== 'approve') return null
  const { agent } = sheet
  const decide = (ok: boolean) =>
    run(
      {
        type: 'access',
        id: agent.id,
        status: ok ? '已批准' : '已拒绝',
        read: ok && read,
        write: ok && write,
      },
      {
        done: () => {
          onDecision(
            ok ? '已授权 ' + agent.name + '，请回到 Agent 继续。' : '已拒绝 ' + agent.name + ' 的接入请求。',
          )
          setSheet()
        },
      },
    )
  return (
    <>
      <div className="dim" />
      <div className="sheet approval" role="dialog" aria-label="请确认访问权限">
        <div className="hd">
          <AppIcon />
          <div>
            <div className="tt">{agent.name} 请求接入</div>
            <div className="ss">{agent.path}</div>
          </div>
        </div>
        <div className="cbs">
          <b>请确认访问权限</b>
          <label className="cb">
            <input
              type="checkbox"
              aria-label="能读"
              checked={read}
              onChange={(e) => reading(e.target.checked)}
            />
            <span>
              能读<span className="r">心智模型，需要时查画像和时间线</span>
            </span>
          </label>
          <label className="cb">
            <input
              type="checkbox"
              aria-label="能写"
              checked={write}
              onChange={(e) => writing(e.target.checked)}
            />
            <span>
              能写
              <span className="r">
                新记场景、条目和人生阶段。同时能读时还能改、忘记已有内容，更新心智模型
              </span>
            </span>
          </label>
        </div>
        <div className="tx">
          允许读会把心智模型，包括对你性格的总结、身边的人和健康注意事项，交给 {agent.name}{' '}
          和它背后的模型服务商。
        </div>
        <div className="btns">
          <button disabled={busy} className="btn" onClick={() => decide(false)}>
            拒绝
          </button>
          <button className="btn pri" disabled={busy || !(read || write)} onClick={() => decide(true)}>
            批准
          </button>
        </div>
      </div>
    </>
  )
}

export function UpdateNotice() {
  const { lib } = useUI()
  const { onboarded, updates } = lib.state.settings
  const [notice, show] = useState('')
  useEffect(() => {
    if (!onboarded || !updates) {
      show('')
      return
    }
    let active = true
    async function check() {
      try {
        const version = await api.checkUpdates()
        if (active) show(version ? 'Hummingbird ' + version + ' 已发布' : '')
      } catch (e) {
        if (active) show(String(e))
      }
    }
    void check()
    const timer = window.setInterval(check, 86400000)
    return () => {
      active = false
      window.clearInterval(timer)
    }
  }, [onboarded, updates])
  return notice ? (
    <div role="status" className="notice release">
      {notice}
      <button aria-label="关闭更新提示" onClick={() => show('')}>
        ×
      </button>
    </div>
  ) : null
}
