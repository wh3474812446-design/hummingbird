import { useEffect, useState } from 'react'
import { api, errorText } from './api'
import { Dot, Field } from './common'
import { useUI } from './context'
import { AppIcon } from './icons'

export function Connect() {
  const { lib, setSheet } = useUI()
  const [initialVisits] = useState(lib.state.visits.length)
  const latest = lib.state.visits.length > initialVisits ? lib.state.visits.at(-1) : undefined
  const authorized = latest && lib.access.find((a) => a.id === latest.client && a.status === '已批准')
  const [info, setInfo] = useState<Awaited<ReturnType<typeof api.connectionInfo>>>()
  const [copied, setCopied] = useState<'指令' | '路径'>()
  const [error, setError] = useState('')
  useEffect(() => {
    api
      .connectionInfo()
      .then(setInfo)
      .catch((e) => setError(errorText(e)))
  }, [])

  async function copy(kind: '指令' | '路径') {
    if (!info) return
    setCopied(undefined)
    setError('')
    const instruction = [
      '请为当前客户端接入本机 Hummingbird MCP。服务名 hummingbird，传输方式 stdio。',
      '由 Agent 主程序直接启动以下程序，无需参数，不经 shell，不直接访问记忆库文件。',
      'command = ' + JSON.stringify(info.command),
      info.isolated && '这是独立库。请先让我设置与蜂鸟相同的 HUMMINGBIRD_HOME，未设置前不要启动。',
      '如有同名配置请先核对，不要重复添加或覆盖。需要我手动设置或重启时请告诉我。',
      '连接后由我在蜂鸟批准。若读取提示待批准，批准后重新读取一次，不要自动重试写入。',
    ]
      .filter(Boolean)
      .join('\n')
    try {
      await navigator.clipboard.writeText(kind === '指令' ? instruction : info.command)
      setCopied(kind)
    } catch (e) {
      setError('拷贝失败，' + errorText(e))
    }
  }

  return (
    <>
      <div className="dim" />
      <div className="sheet connect" role="dialog" aria-label="接入 Agent">
        <div className="hd">
          <AppIcon />
          <div>
            <div className="tt">接入 Agent</div>
            <div className="ss">把指令发给 Agent，收到请求后在这里确认权限。</div>
          </div>
        </div>
        {info && (
          <>
            <div className="say">
              <span>Hummingbird MCP</span>
              <button className="btn pri" onClick={() => copy('指令')}>
                {copied === '指令' ? '已拷贝指令' : '拷贝接入指令'}
              </button>
            </div>
            {info.isolated && (
              <div className="tx">独立库接入前，请为 MCP 服务设置相同的 HUMMINGBIRD_HOME。</div>
            )}
            <details>
              <summary>手动配置</summary>
              <div className="kvs">
                <Field label="名称">hummingbird</Field>
                <Field label="传输方式">stdio</Field>
                <Field label="命令">
                  <code>{info.command}</code>
                </Field>
                <Field label="参数">[]</Field>
              </div>
              <button className="btn" onClick={() => copy('路径')}>
                {copied === '路径' ? '已拷贝路径' : '拷贝路径'}
              </button>
            </details>
          </>
        )}
        {error && (
          <div className="error" role="alert">
            {error}
          </div>
        )}
        <div className="btns">
          <div role="status" className="wait">
            {authorized ? (
              <>已授权 {authorized.name}</>
            ) : info ? (
              <>
                <Dot />
                等待 Agent 发起连接
              </>
            ) : (
              !error && '正在读取接入配置…'
            )}
          </div>
          <button className="btn" onClick={() => setSheet()}>
            完成
          </button>
        </div>
      </div>
    </>
  )
}
