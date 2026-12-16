// @vitest-environment jsdom
import { beforeAll, beforeEach, afterEach, it, expect, vi } from 'vitest'
import { act, cleanup, render, screen, within, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { mockIPC, clearMocks } from '@tauri-apps/api/mocks'
import { execFileSync } from 'node:child_process'
import {
  chmodSync,
  copyFileSync,
  mkdtempSync,
  realpathSync,
  renameSync,
  rmSync,
  readdirSync,
  mkdirSync,
  readFileSync,
  writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { Desktop } from '../src/Desktop'

let dir: string
let localZone: string | undefined
let previewGate: Promise<void> | undefined
const bridge = "/Applications/我的 Agent's/Hummingbird.app/Contents/MacOS/hummingbird-bridge"
let isolated: boolean
let updateChecks: number
beforeAll(() => {
  execFileSync('cargo', ['build', '--quiet', '-p', 'hummingbird', '--example', 'window_test'])
}, 60000)
beforeEach(() => {
  localZone = undefined
  previewGate = undefined
  isolated = false
  updateChecks = 0
  dir = mkdtempSync(join(tmpdir(), 'hb-desktop-'))
  mkdirSync(join(dir, 'backups'))
  // Only replace the OS transport. Each command reopens the real Rust app storage.
  mockIPC(
    (command, args) => {
      if (command === 'connection_info') return { command: bridge, isolated }
      if (command === 'check_updates') updateChecks++
      if (command === 'plugin:dialog|open')
        return args.options.directory
          ? args.options.title
            ? dir
            : join(dir, 'backups')
          : join(
              dir,
              readdirSync(dir).find((x) => x.endsWith('.jsonl'))!,
            )
      const reply = JSON.parse(
        execFileSync('target/debug/examples/window_test', [dir], {
          env: localZone ? { ...process.env, TZ: localZone } : process.env,
          input: JSON.stringify({ command, args }),
          encoding: 'utf8',
        }),
      )
      if ('Err' in reply) throw new Error(reply.Err)
      if (command === 'preview' && previewGate) return previewGate.then(() => reply.Ok)
      return reply.Ok
    },
    { shouldMockEvents: true },
  )
})
afterEach(() => {
  cleanup()
  clearMocks()
  rmSync(dir, { recursive: true })
})
const click = async (name: string | RegExp) => userEvent.click(await screen.findByRole('button', { name }))
it('首启选择不检查后显示空库，重开不再询问', async () => {
  const win = render(<Desktop />)
  await click('不检查')
  expect(await screen.findByRole('button', { name: '接入 Agent' })).toBeTruthy()
  win.unmount()
  render(<Desktop />)
  await screen.findByRole('button', { name: '接入 Agent' })
  expect(screen.queryByText('自动检查更新？')).toBeNull()
})
async function enter() {
  render(<Desktop />)
  await click('不检查')
  await screen.findByRole('button', { name: '接入 Agent' })
}
it('从画像写下偏好，汇总出现同一条日记，能跳回来源条目', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '周末喜欢骑车')
  await click('保存')
  await within(screen.getByRole('main')).findByText('周末喜欢骑车')
  await click(/^汇总/)
  await within(screen.getByRole('main')).findByText('你在 App 里写：周末喜欢骑车')
  await click('P1')
  expect(await screen.findByRole('button', { name: '返回' })).toBeTruthy()
  await click('返回')
  expect(within(screen.getByRole('main')).getByText('你在 App 里写：周末喜欢骑车')).toBeTruthy()
})
it('跨页搜索定位联系人，删除先预览，可取消或从改动记录撤销', async () => {
  await enter()
  await click('身边的人')
  await click('新建')
  await userEvent.type(screen.getByLabelText('名字'), '林晓')
  await click('保存')
  await click('画像')
  await userEvent.type(screen.getByRole('searchbox'), '林晓')
  await click(/^林晓 C[0-9]/)
  await click('删除联系人')
  const dialog = await screen.findByRole('dialog')
  expect(dialog.textContent).toContain('「身边的人」移除 林晓')
  await userEvent.keyboard('{Escape}')
  expect(screen.getByRole('heading', { name: '林晓' })).toBeTruthy()
  await click('删除联系人')
  await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: /删除/ }))
  await waitFor(() => expect(screen.queryByRole('heading', { name: '林晓' })).toBeNull())
  await click('改动记录')
  await click('撤销')
  await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: '撤销' }))
  await click(/^身边的人/)
  expect(await screen.findByRole('heading', { name: '林晓' })).toBeTruthy()
})
it('侧栏暂停后，从菜单栏进入设置能看到暂停，并能恢复', async () => {
  await enter()
  await click('暂停读写')
  const { emit } = await import('@tauri-apps/api/event')
  await emit('navigate', 'settings')
  const settings = await screen.findByRole('dialog')
  await userEvent.click(within(settings).getByText('记录'))
  const toggle = within(settings).getByRole('switch', { name: '暂停读写' })
  expect(toggle.getAttribute('aria-checked')).toBe('true')
  await userEvent.click(toggle)
  await userEvent.keyboard('{Escape}')
  expect(screen.getByRole('button', { name: '暂停读写' })).toBeTruthy()
})
it('桌面入口开机显示自动更新选择，空库展示可拷贝的 Agent 接入说明', async () => {
  const root = document.createElement('div')
  root.id = 'desk'
  document.body.append(root)
  const app = await import('../src/main')
  try {
    await userEvent.click(await screen.findByRole('button', { name: '检查' }, { timeout: 5000 }))
    await click('接入 Agent')
    expect(await screen.findByText('等待 Agent 发起连接')).toBeTruthy()
    expect(screen.getByRole('button', { name: '拷贝接入指令' })).toBeTruthy()
    expect(updateChecks).toBe(1)
    await click('完成')
    expect(screen.queryByRole('dialog')).toBeNull()
  } finally {
    app.root.unmount()
    root.remove()
  }
})
it('用 ⌘, 打开设置，保存不要记的关键词后重新打开可见', async () => {
  await enter()
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('记录')
  await userEvent.type(screen.getByLabelText('不要记'), '旅行预算{Enter}')
  await click('关闭')
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('记录')
  expect(screen.getByText('旅行预算')).toBeTruthy()
})
it('画像分区禁止 Agent 写入后，自己仍可写，重进该部分开关保持', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('部分设置')
  await click('以后不要写这一部分')
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '乌龙茶少冰')
  await click('保存')
  await click('部分设置')
  expect(screen.getByRole('button', { name: '以后不要写这一部分' }).getAttribute('aria-pressed')).toBe('true')
  expect(within(screen.getByRole('main')).getByText('乌龙茶少冰')).toBeTruthy()
})
it('数量上限只作用在当前画像部分', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('部分设置')
  await userEvent.type(screen.getByLabelText('数量上限'), '8{Enter}')
  await click(/^习惯/)
  await click('部分设置')
  expect((screen.getByLabelText('数量上限') as HTMLInputElement).value).toBe('')
  await click(/^偏好/)
  await click('部分设置')
  expect((screen.getByLabelText('数量上限') as HTMLInputElement).value).toBe('8')
})
it('新连接等待批准，不能授予空权限，可只给写', async () => {
  await enter()
  const { invoke } = await import('@tauri-apps/api/core')
  const { emit } = await import('@tauri-apps/api/event')
  await expect(invoke('test_connect')).rejects.toThrow('批准')
  await emit('changed')
  const ask = within(await screen.findByRole('dialog'))
  expect(ask.getByText('测试助手 请求接入')).toBeTruthy()
  await userEvent.click(ask.getByLabelText('能读'))
  await userEvent.click(ask.getByLabelText('能写'))
  expect(ask.getByRole('button', { name: '批准' }).hasAttribute('disabled')).toBe(true)
  await userEvent.click(ask.getByLabelText('能写'))
  await userEvent.click(ask.getByRole('button', { name: '批准' }))
  await click(/^接入$/)
  expect(await screen.findByText('只写')).toBeTruthy()
})
it('列表导出明文迁移文件，导回时展示整库替换和实际备份位置', async () => {
  await enter()
  await click('画像')
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '喜欢简体中文')
  await click('保存')
  await click('导出和导回')
  await click('导出…')
  const sheet = within(screen.getByRole('dialog'))
  expect(sheet.getByText(/明文/)).toBeTruthy()
  await userEvent.click(sheet.getByRole('button', { name: '导出…' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await click('导出和导回')
  await click('导回…')
  const restore = within(await screen.findByRole('dialog'))
  expect(await restore.findByText(/整库替换现有的 1 个场景/)).toBeTruthy()
  expect(restore.getByText(/替换前备份到/).textContent).toContain('Backups')
  await click('备份并导回')
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(within(screen.getByRole('main')).getByText('喜欢简体中文')).toBeTruthy()
})
it('从数据设置选择备份目录，提示网盘风险，重开可见实际路径和保留份数', async () => {
  await enter()
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('数据')
  await click('选择文件夹…')
  expect(await screen.findByText(/网盘/)).toBeTruthy()
  await click('使用此位置')
  await click('关闭')
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('数据')
  expect(screen.getByText(join(dir, 'backups'))).toBeTruthy()
  expect(screen.getByText('最近 5 份')).toBeTruthy()
  expect(
    readdirSync(join(dir, 'backups')).filter(
      (n) => n.endsWith('.sqlite3') && n.startsWith('Hummingbird-weekly-'),
    ),
  ).toHaveLength(1)
})
it('彻底删除前展示影响，确认后旧版只剩编号和删除标记', async () => {
  await enter()
  await click('汇总')
  await click('新建')
  await userEvent.type(screen.getByLabelText('日记句'), '周日去山里采风')
  await click('保存')
  await userEvent.click(within(screen.getByRole('main')).getAllByText('周日去山里采风').at(-1)!)
  await click('删除')
  await userEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: '删除' }))
  await click('改动记录')
  await click('彻底删除')
  const panel = within(await screen.findByRole('dialog'))
  expect(panel.getByText(/指纹/)).toBeTruthy()
  expect(panel.getByText(/备份/)).toBeTruthy()
  await userEvent.click(panel.getByRole('button', { name: '彻底删除' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.queryByText(/周日去山里采风/)).toBeNull()
  expect(screen.getAllByText(/已彻底删除/).length).toBeGreaterThan(0)
})
it('侧栏暂停不丢联系人草稿', async () => {
  await enter()
  await click('身边的人')
  await click('新建')
  await userEvent.type(screen.getByLabelText('名字'), '小安')
  await click('暂停读写')
  expect((screen.getByLabelText('名字') as HTMLInputElement).value).toBe('小安')
  await click('保存')
  expect(screen.getByRole('heading', { name: '小安' })).toBeTruthy()
})
it('新建后选中刚保存的联系人', async () => {
  await enter()
  await click('身边的人')
  for (const name of ['小安', '张伟']) {
    await click('新建')
    await userEvent.type(screen.getByLabelText('名字'), name)
    await click('保存')
  }
  await click('修改联系人')
  expect((screen.getByLabelText('名字') as HTMLInputElement).value).toBe('张伟')
})
it('从菜单栏打开指定写入并清零未读', async () => {
  await enter()
  const { invoke, emit } = await approve()
  for (const title of ['茶园采风', '夏日山行']) {
    await invoke('test_write', {
      session_title: title,
      scenes: [{ scene: '用户参加了' + title, kind: '讲述', basis: '用户明说', judgment: '一次出行' }],
    })
  }
  await emit('changed')
  await screen.findByRole('button', { name: /最近写入.*2/ })
  await emit('navigate', 'writes:W1')
  await within(screen.getByRole('main')).findByText(/用户参加了茶园采风/)
  await screen.findByRole('button', { name: '最近写入' })
})
it('缩窄窗口会收起侧栏并保留选中分区', async () => {
  await enter()
  await click('画像')
  await click(/^习惯/)
  const { fireEvent } = await import('@testing-library/react')
  const saved = window.innerWidth
  try {
    Object.defineProperty(window, 'innerWidth', { value: 900, configurable: true })
    fireEvent(window, new Event('resize'))
    expect(screen.queryByRole('navigation')).toBeNull()
    await click('显示侧栏')
    expect(screen.getByRole('heading', { name: '习惯' })).toBeTruthy()
  } finally {
    Object.defineProperty(window, 'innerWidth', { value: saved, configurable: true })
  }
})
it('阶段页能分辨不同手写日记', async () => {
  await enter()
  await click('人生阶段')
  await click('新建')
  await userEvent.type(screen.getByLabelText('名称'), '学摄影')
  await userEvent.type(screen.getByLabelText('开始'), '2020')
  await click('保存')
  await click('画像')
  for (const text of ['拍黑白人像', '偏爱自然光']) {
    await click('新建')
    await userEvent.type(screen.getByLabelText('内容'), text)
    await click('保存')
  }
  await userEvent.click(within(screen.getByRole('navigation')).getByRole('button', { name: /人生阶段/ }))
  const main = within(screen.getByRole('main'))
  expect(main.getByText(/拍黑白人像/)).toBeTruthy()
  expect(main.getByText(/偏爱自然光/)).toBeTruthy()
})
it('敏感特征词表与不要记主题相互独立', async () => {
  await enter()
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('记录')
  await click('编辑…')
  const words = screen.getByLabelText('敏感特征关键词')
  await userEvent.type(words, '、体脂')
  await click('保存')
  await click('关闭')
  await userEvent.keyboard('{Meta>},{/Meta}')
  await click('记录')
  await click('编辑…')
  expect((screen.getByLabelText('敏感特征关键词') as HTMLTextAreaElement).value).toContain('体脂')
  expect(screen.queryByRole('button', { name: '体脂' })).toBeNull()
})

it('跨日唤醒窗口后，过期计划从当前心智模型消失', async () => {
  localZone = 'Pacific/Honolulu'
  const day = new Intl.DateTimeFormat('sv-SE', { timeZone: localZone }).format(new Date())
  await enter()
  await click('画像')
  await click(/^目标与计划/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '当天去取回冲洗好的胶片')
  await userEvent.type(screen.getByLabelText('到期'), day)
  await click('保存')
  await click('心智模型')
  const main = within(screen.getByRole('main'))
  expect(main.getByText(/当天去取回冲洗好的胶片/)).toBeTruthy()
  // The two system time zones are 24 hours apart. No system-wide clock changes.
  localZone = 'Pacific/Kiritimati'
  window.dispatchEvent(new Event('focus'))
  await waitFor(() => expect(main.queryByText(/当天去取回冲洗好的胶片/)).toBeNull())
})

it('窗口一直开着跨过午夜也能刷新到期数据', async () => {
  localZone = 'Pacific/Honolulu'
  const day = new Intl.DateTimeFormat('sv-SE', { timeZone: localZone }).format(new Date())
  await enter()
  await click('画像')
  await click(/^目标与计划/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '在展览结束前取回照片')
  await userEvent.type(screen.getByLabelText('到期'), day)
  await click('保存')
  await click('心智模型')
  const main = within(screen.getByRole('main'))
  expect(main.getByText(/在展览结束前取回照片/)).toBeTruthy()
  // Exercise the timer in a separate mount so the preceding UI actions use real time.
  cleanup()
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  try {
    vi.setSystemTime(new Date(2026, 11, 15, 23, 59, 59))
    await act(async () => {
      render(<Desktop />)
    })
    const { fireEvent } = await import('@testing-library/react')
    fireEvent.click(screen.getByRole('button', { name: '心智模型' }))
    expect(within(screen.getByRole('main')).getByText(/在展览结束前取回照片/)).toBeTruthy()
    localZone = 'Pacific/Kiritimati'
    await act(async () => {
      await vi.advanceTimersByTimeAsync(2000)
    })
    expect(within(screen.getByRole('main')).queryByText(/在展览结束前取回照片/)).toBeNull()
  } finally {
    cleanup()
    vi.useRealTimers()
  }
})

it('跨时区的未读按实际先后判断，不能漏掉后写入的内容', async () => {
  localZone = 'Pacific/Kiritimati'
  await enter()
  const { invoke, emit } = await approve()
  const write = (title: string) =>
    invoke('test_write', {
      session_title: title,
      scenes: [{ scene: '用户参加了' + title, kind: '讲述', basis: '用户明说', judgment: '一次出行' }],
    })
  await write('出发前的散步')
  await emit('changed')
  await click(/最近写入.*1/)
  await screen.findByRole('button', { name: '最近写入' })
  await click(/^汇总/)
  localZone = 'Pacific/Honolulu'
  await write('抵达后的徒步')
  await emit('changed')
  await click(/最近写入.*1/)
  expect(await screen.findByRole('heading', { name: '抵达后的徒步' })).toBeTruthy()
  await screen.findByRole('button', { name: '最近写入' })
})

it('切换联系人后，迟到的删除预览不能重新出现', async () => {
  await enter()
  await click('身边的人')
  for (const name of ['王安', '林晴']) {
    await click('新建')
    await userEvent.type(screen.getByLabelText('名字'), name)
    await click('保存')
  }
  let release!: () => void
  previewGate = new Promise<void>((resolve) => {
    release = resolve
  })
  await click('删除联系人')
  await click(/^王安/)
  await act(async () => {
    release()
    await previewGate
  })
  expect(screen.getByRole('heading', { name: '王安' })).toBeTruthy()
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(screen.getByRole('button', { name: /身边的人.*2/ })).toBeTruthy()
})

it('换时区彻删后，Agent 不能拿较早的来源把原句写回来', async () => {
  localZone = 'Pacific/Kiritimati'
  await enter()
  const { invoke } = await approve()
  const text = '喜欢胡桃木色的书桌'
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), text)
  await click('保存')
  await userEvent.click(within(screen.getByRole('main')).getByText(text))
  localZone = 'Pacific/Honolulu'
  await click('删除')
  await userEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: '删除' }))
  await click('改动记录')
  await click('彻底删除')
  await userEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: '彻底删除' }))
  const result = await invoke<any[]>('test_tools', {
    calls: [
      { name: 'search_timeline', arguments: { query: '胡桃木' } },
      { name: 'remember', arguments: { items: [{ text, part: '偏好', basis: '用户明说', scenes: ['S1'] }] } },
    ],
  })
  expect(result[0].scenes[0].id).toBe('S1')
  expect(result[1].rejected).toBe(1)
  expect(result[1].results[0].reason).toContain('删掉过')
})

it('导回预览后文件内容变更，确认不能替换当前库', async () => {
  await enter()
  await click('画像')
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '喜欢雨天')
  await click('保存')
  await click('导出和导回')
  await click('导出…')
  await click('导出…')
  await click('导出和导回')
  await click('导回…')
  await screen.findByText(/整库替换现有的 1 个场景/)
  const file = join(
    dir,
    readdirSync(dir).find((x) => x.endsWith('.jsonl'))!,
  )
  writeFileSync(file, readFileSync(file, 'utf8').replaceAll('喜欢雨天', '喜欢晴天'))
  await click('备份并导回')
  expect((await screen.findByRole('alert')).textContent).toContain('迁移文件已变化')
  expect(within(screen.getByRole('main')).getByText('喜欢雨天')).toBeTruthy()
  expect(readdirSync(dir)).not.toContain('Backups')
})

it('跟随来源跳转再返回，恢复画像列表和正文的阅读位置', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '在动车上喜欢靠窗')
  await click('保存')
  const main = within(screen.getByRole('main'))
  await userEvent.click(main.getByText('在动车上喜欢靠窗'))
  const list = screen.getByRole('region', { name: '画像列表' })
  const body = screen.getByRole('region', { name: '画像正文' })
  list.scrollTop = 210
  body.scrollTop = 315
  await userEvent.click(main.getByRole('button', { name: /月.*日/ }))
  await click('返回')
  expect(screen.getByRole('region', { name: '画像列表' }).scrollTop).toBe(210)
  expect(screen.getByRole('region', { name: '画像正文' }).scrollTop).toBe(315)
  expect(main.getByText('场景')).toBeTruthy()
})

it('UI05 从日记链接进入画像时，选中项和展开条目均滚动到可见区域', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '出门带便携相机')
  await click('保存')
  await click(/^汇总/)
  // jsdom 没有布局引擎，用浏览器的滚动边界记录实际被带入视口的内容。
  const previous = Element.prototype.scrollIntoView
  const visible = new Set<Element>()
  Element.prototype.scrollIntoView = function () {
    visible.add(this)
  }
  try {
    await click('P1')
    const row = within(screen.getByRole('region', { name: '画像列表' })).getByRole('button', {
      name: /^偏好/,
    })
    expect(visible.has(row)).toBe(true)
    const body = within(screen.getByRole('main')).getByText('出门带便携相机')
    expect([...visible].some((n) => n !== row && n.contains(body))).toBe(true)
  } finally {
    Element.prototype.scrollIntoView = previous
  }
})

// 测试客户端请求接入，在窗口里批准，返回后续调用要用的通信函数。
async function approve() {
  const { invoke } = await import('@tauri-apps/api/core')
  const { emit } = await import('@tauri-apps/api/event')
  await expect(invoke('test_connect')).rejects.toThrow('批准')
  await emit('changed')
  await click('批准')
  return { invoke, emit }
}
async function approveAndCall(calls: Array<{ name: string; arguments: object }>) {
  const { invoke, emit } = await approve()
  const results = await invoke<Array<Record<string, unknown>>>('test_tools', { calls })
  await act(async () => {
    await emit('changed')
  })
  return results
}

it('UI01 FT04 UI06 空库的九个视图均可打开导出和导回，阶段页有自己的计数', async () => {
  await enter()
  const nav = within(screen.getByRole('navigation'))
  for (const name of [
    '汇总',
    '人生阶段',
    '身边的人',
    '画像',
    '心智模型',
    '最近写入',
    '改动记录',
    '读取日志',
    '接入',
  ]) {
    await userEvent.click(nav.getByRole('button', { name }))
    if (name === '人生阶段') expect(within(screen.getByRole('main')).getByText('0 段')).toBeTruthy()
    await click('导出和导回')
    expect(screen.getByRole('button', { name: '导回…' })).toBeTruthy()
    await userEvent.keyboard('{Escape}')
    expect(screen.queryByRole('button', { name: '导回…' })).toBeNull()
  }
})

it('ST05 开放时间区间和早期阶段相交，跳转到对应日记', async () => {
  await enter()
  await click('人生阶段')
  await click('新建')
  for (const [label, value] of [
    ['名称', '在昆明读书'],
    ['开始', '2010'],
    ['结束', '2013'],
  ]) {
    await userEvent.type(screen.getByRole('textbox', { name: label }), value)
  }
  await click('保存')
  await click('汇总')
  await click('新建')
  await userEvent.type(screen.getByLabelText('日记句'), '在西南住过一段时间')
  const date = screen.getByLabelText('发生时间')
  await userEvent.clear(date)
  await userEvent.type(date, '..2016-06')
  await click('保存')
  await click(/^人生阶段/)
  const m = within(screen.getByRole('main'))
  await userEvent.click(m.getByText('在西南住过一段时间'))
  expect(m.getByText('..2016-06')).toBeTruthy()
  await click('返回')
  expect(m.getByRole('heading', { name: '在昆明读书' })).toBeTruthy()
})

it('PF07 CH01 就地修改后有原文、改动理由和前后文，取消无副作用', async () => {
  await enter()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '浅色木地板')
  await click('保存')
  const m = within(screen.getByRole('main'))
  await userEvent.click(m.getByText('浅色木地板'))
  await click('修改')
  await userEvent.clear(screen.getByLabelText('内容'))
  await userEvent.type(screen.getByLabelText('内容'), '深色木地板')
  await click('保存')
  expect(m.getByText('历史')).toBeTruthy()
  expect(m.getAllByText(/浅色木地板/).length).toBeGreaterThan(1)
  await click('修改')
  await userEvent.clear(screen.getByLabelText('内容'))
  await click('取消')
  expect(m.getByText('深色木地板')).toBeTruthy()
  await click('改动记录')
  expect(m.getByText('理由')).toBeTruthy()
  expect(m.getByText(/浅色木地板/)).toBeTruthy()
  expect(m.getByText(/深色木地板/)).toBeTruthy()
})

it('IO10 导出完成显示实际创建的文件名，取消不写文件', async () => {
  await enter()
  await click('导出和导回')
  await click('导出…')
  await click('取消')
  expect(readdirSync(dir).filter((n) => n.endsWith('.jsonl'))).toHaveLength(0)
  await click('导出和导回')
  await click('导出…')
  await click('导出…')
  const saved = readdirSync(dir).find((n) => n.endsWith('.jsonl'))
  expect(saved).toBeTruthy()
  expect((await screen.findByRole('status')).textContent).toContain(saved)
})

it('AC06 AC07 AC09 AC11 AC12 AC13 拒绝后可重批，暂停再恢复不改变权限', async () => {
  await enter()
  const { invoke } = await import('@tauri-apps/api/core')
  const { emit } = await import('@tauri-apps/api/event')
  await expect(invoke('test_connect')).rejects.toThrow('批准')
  await emit('changed')
  await click('拒绝')
  await click('接入')
  const main = within(screen.getByRole('main'))
  expect(main.getByText('已拒绝')).toBeTruthy()
  await click('批准')
  const ask = within(await screen.findByRole('dialog'))
  await userEvent.click(ask.getByLabelText('能读'))
  await userEvent.click(ask.getByRole('button', { name: '批准' }))
  await click('暂停')
  expect(main.getByText('已暂停')).toBeTruthy()
  await click('恢复')
  expect(main.getByRole('switch', { name: '能读' }).getAttribute('aria-checked')).toBe('false')
  await userEvent.click(main.getByRole('switch', { name: '能读' }))
  await userEvent.click(main.getByRole('switch', { name: '能写' }))
  expect(screen.getByText('只读')).toBeTruthy()
  await click('撤销授权')
  expect(main.getByText('已撤销')).toBeTruthy()
})

const writingCalls = [
  { name: 'recall', arguments: {} },
  {
    name: 'record_scene',
    arguments: {
      scenes: [{ scene: '用户每周会骑行两次', kind: '讲述', basis: '用户明说', judgment: '固定运动习惯' }],
    },
  },
  {
    name: 'remember',
    arguments: { items: [{ part: '习惯', text: '一周骑行 2 次', basis: '用户明说', scenes: ['S1'] }] },
  },
  {
    name: 'update_model',
    arguments: {
      section: '你的喜好',
      ops: [{ op: 'append_block', text: '每周骑车 2 次', based_on: ['P1'] }],
    },
  },
  { name: 'recall', arguments: {} },
]
it('RD04 MM01 MM02 MM04 点击当时的版本，能看到段数、改动类型并返回依据', async () => {
  await enter()
  await approveAndCall(writingCalls)
  await click('读取日志')
  const main = within(screen.getByRole('main'))
  await main.findByText('1 段')
  await click('B1')
  const list = within(screen.getByRole('region', { name: '心智模型列表' }))
  expect(list.getAllByText(/新增|更新|改写/).length).toBeGreaterThan(0)
  expect(main.getByText('依据')).toBeTruthy()
  await click('P1')
  expect(main.getByText('一周骑行 2 次')).toBeTruthy()
})
it('AC14 接入统计将实际提示、尝试、成功分开显示', async () => {
  await enter()
  await approveAndCall([
    ...writingCalls,
    {
      name: 'record_scene',
      arguments: {
        scenes: [{ scene: '用户经常吃梨', kind: '讲述', basis: '用户明说', judgment: '水果偏好' }],
      },
    },
    {
      name: 'remember',
      arguments: { items: [{ part: '偏好', text: '水果喜欢梨', basis: '用户明说', scenes: ['S2'] }] },
    },
  ])
  await click('接入')
  const main = within(screen.getByRole('main'))
  expect(main.getByText('1 / 2')).toBeTruthy()
  expect(main.getByText('更新成功')).toBeTruthy()
  expect(main.getByText(/规范 3.2/)).toBeTruthy()
})

it('WR05 WR07 导入历史值可见，整批撤销后仍保留审核明细', async () => {
  await enter()
  const item = (text: string, source: string, replaces: string[] = []) => ({
    part: '偏好',
    text,
    scenes: [source],
    basis: '用户明说',
    replaces,
  })
  const scene = (text: string, date: string) => ({
    scene: text,
    judgment: '饮食喜好',
    kind: '讲述',
    basis: '用户明说',
    stated_at: date,
  })
  await approveAndCall([
    { name: 'import', arguments: { kind: '旧对话', source: '旧谈话' } },
    {
      name: 'record_scene',
      arguments: {
        batch: 'I1',
        scenes: [scene('早餐改喝热牛奶', '2025-01-01'), scene('早餐一直喝凉水', '2024-03-03')],
      },
    },
    { name: 'remember', arguments: { batch: 'I1', items: [item('早餐改喝热牛奶', 'S2')] } },
    { name: 'remember', arguments: { batch: 'I1', items: [item('早餐只喝凉水', 'S1', ['P1'])] } },
  ])
  await click(/^最近写入/)
  const main = within(screen.getByRole('main'))
  expect(main.getByText('历史 1')).toBeTruthy()
  await click('整批撤销')
  const panel = within(await screen.findByRole('dialog'))
  await userEvent.click(panel.getByRole('button', { name: '整批撤销' }))
  expect(main.getByText('历史 1')).toBeTruthy()
  expect(main.getByText(/已撤销/)).toBeTruthy()
})

it('FT06 FT07 拷贝接入指令与原始路径，关闭等待窗不会授权', async () => {
  const user = userEvent.setup()
  await enter()
  await click('接入 Agent')
  await user.click(await screen.findByRole('button', { name: '拷贝接入指令' }))
  const prompt = await navigator.clipboard.readText()
  for (const value of [bridge, 'hummingbird', 'stdio', '无需参数', '批准', '同名'])
    expect(prompt).toContain(value)
  expect(prompt).not.toContain(dir)
  expect(prompt).not.toContain('HUMMINGBIRD_HOME')
  expect(screen.getByText('已拷贝指令')).toBeTruthy()
  await user.click(screen.getByText('手动配置'))
  expect(screen.getByText(bridge)).toBeTruthy()
  expect(screen.getByText('[]')).toBeTruthy()
  await user.click(screen.getByRole('button', { name: '拷贝路径' }))
  expect(await navigator.clipboard.readText()).toBe(bridge)
  await click('完成')
  expect(screen.queryByRole('dialog')).toBeNull()
  const { invoke } = await import('@tauri-apps/api/core')
  expect((await invoke<{ access: unknown[] }>('snapshot')).access).toEqual([])
})

// 代码审查 2026-12-16 的窗口回归用例。
it('代码审查 8 Agent 只读取时草稿能直接保存，正文被改时提示冲突并保留草稿', async () => {
  await enter()
  const { invoke, emit } = await approve()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '周末去游泳')
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await act(async () => {
    await emit('changed')
  })
  await click('保存')
  const main = within(screen.getByRole('main'))
  expect(await main.findByText('周末去游泳')).toBeTruthy()
  expect(screen.queryByLabelText('内容')).toBeNull()
  // 窗口还没收到变更通知时，保存会自动按最新版本重新核对一次。
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '晚饭后散步')
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await click('保存')
  expect(await main.findByText('晚饭后散步')).toBeTruthy()
  expect(screen.queryByRole('alert')).toBeNull()
  await userEvent.click(main.getByText('周末去游泳'))
  await click('修改')
  await userEvent.type(screen.getByLabelText('内容'), '和跑步')
  await invoke('apply', { action: { type: 'save', kind: 'item', data: { id: 'P1', text: '周末去爬山' } } })
  await act(async () => {
    await emit('changed')
  })
  await click('保存')
  expect((await screen.findByRole('alert')).textContent).toContain('已被改动')
  expect((screen.getByLabelText('内容') as HTMLTextAreaElement).value).toBe('周末去游泳和跑步')
  const latest = await invoke<{ items: Array<{ text: string }> }>('snapshot')
  expect(latest.items.map((p) => p.text)).toEqual(['周末去爬山', '晚饭后散步'])
})

it('代码审查 11 指定阶段的日记只归入该阶段，跨期日期仍归入重叠的阶段', async () => {
  await enter()
  await click('人生阶段')
  for (const [name, start, end] of [
    ['大学', '2010', '2014'],
    ['毕业工作', '2015', ''],
  ]) {
    await click('新建')
    await userEvent.type(screen.getByRole('textbox', { name: '名称' }), name)
    await userEvent.type(screen.getByRole('textbox', { name: '开始' }), start)
    if (end) await userEvent.type(screen.getByRole('textbox', { name: '结束' }), end)
    await click('保存')
  }
  await click('汇总')
  for (const [text, when] of [
    ['大学拿到竞赛奖', 'J1'],
    ['毕业前后搬了两次家', '2014..2015'],
  ]) {
    await click('新建')
    await userEvent.type(screen.getByLabelText('日记句'), text)
    const date = screen.getByLabelText('发生时间')
    await userEvent.clear(date)
    await userEvent.type(date, when)
    await click('保存')
  }
  await click(/^人生阶段/)
  const main = within(screen.getByRole('main'))
  await click(/^毕业工作/)
  expect(main.getByRole('heading', { name: '毕业工作' })).toBeTruthy()
  expect(main.queryByText('大学拿到竞赛奖')).toBeNull()
  expect(main.getByText('毕业前后搬了两次家')).toBeTruthy()
  await click(/^大学/)
  expect(main.getByRole('heading', { name: '大学' })).toBeTruthy()
  expect(main.getByText('大学拿到竞赛奖')).toBeTruthy()
  expect(main.getByText('毕业前后搬了两次家')).toBeTruthy()
  const results = await approveAndCall([
    { name: 'search_timeline', arguments: { stage: 'J2' } },
    { name: 'search_timeline', arguments: { stage: 'J1' } },
  ])
  const ids = (r: Record<string, unknown>) => (r.scenes as Array<{ id: string }>).map((s) => s.id).sort()
  expect(ids(results[0])).toEqual(['S2'])
  expect(ids(results[1])).toEqual(['S1', 'S2'])
})

// 交接 P3：确认后才执行的弹窗打开后，Agent 读取也会推进库版本。
it('P3 彻底删除弹窗打开后 Agent 读取一次，后果没变时确认照常执行', async () => {
  await enter()
  const { invoke } = await approve()
  await click('汇总')
  await click('新建')
  await userEvent.type(screen.getByLabelText('日记句'), '傍晚去河边拍晚霞')
  await click('保存')
  await userEvent.click(within(screen.getByRole('main')).getAllByText('傍晚去河边拍晚霞').at(-1)!)
  await click('删除')
  await userEvent.click(within(await screen.findByRole('dialog')).getByRole('button', { name: '删除' }))
  await click('改动记录')
  await click('彻底删除')
  const panel = within(await screen.findByRole('dialog'))
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await userEvent.click(panel.getByRole('button', { name: '彻底删除' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.queryByText(/傍晚去河边拍晚霞/)).toBeNull()
  expect(screen.queryByRole('alert')).toBeNull()
})

it('P3 撤销的确认菜单打开后 Agent 读取一次，后果没变时确认照常执行', async () => {
  await enter()
  const { invoke } = await approve()
  await click('画像')
  await click(/^偏好/)
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '喝温水')
  await click('保存')
  await click('改动记录')
  await click('撤销')
  const menu = within(await screen.findByRole('dialog'))
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await userEvent.click(menu.getByRole('button', { name: '撤销' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(screen.queryByRole('alert')).toBeNull()
  expect((await invoke<{ items: unknown[] }>('snapshot')).items).toEqual([])
})

it('P3 导回弹窗打开后库有变化，先重新列出后果，再确认才导回', async () => {
  await enter()
  const { invoke } = await approve()
  await click('画像')
  await click('新建')
  await userEvent.type(screen.getByLabelText('内容'), '喜欢简体中文')
  await click('保存')
  await click('导出和导回')
  await click('导出…')
  await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: '导出…' }))
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  await click('导出和导回')
  await click('导回…')
  const restore = within(await screen.findByRole('dialog'))
  const before = restore.getByText(/替换前备份到/).textContent
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await click('备份并导回')
  expect((await screen.findByRole('alert')).textContent).toContain('请核对后再确认')
  expect(restore.getByText(/替换前备份到/).textContent).not.toBe(before)
  await click('备份并导回')
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(within(screen.getByRole('main')).getByText('喜欢简体中文')).toBeTruthy()
})

it('P3 保存的确认菜单打开后编辑对象被别处改过，提示冲突且不覆盖', async () => {
  await enter()
  const [, , , update] = await approveAndCall(writingCalls)
  expect(update.accepted).toBe(1)
  const { invoke } = await import('@tauri-apps/api/core')
  await click(/^画像/)
  await click(/^习惯/)
  const main = within(screen.getByRole('main'))
  await userEvent.click(main.getByText('一周骑行 2 次'))
  await click('修改')
  await userEvent.clear(screen.getByLabelText('内容'))
  await userEvent.type(screen.getByLabelText('内容'), '一周骑行 4 次')
  await click('保存')
  const menu = within(await screen.findByRole('dialog'))
  expect(menu.getByText(/B1/)).toBeTruthy()
  await invoke('apply', { action: { type: 'save', kind: 'item', data: { id: 'P1', text: '一周骑行 3 次' } } })
  await userEvent.click(menu.getByRole('button', { name: '保存' }))
  expect((await screen.findByRole('alert')).textContent).toContain('已被改动')
  const latest = await invoke<{ items: Array<{ id: string; text: string }> }>('snapshot')
  expect(latest.items.find((p) => p.id === 'P1')?.text).toBe('一周骑行 3 次')
})

it('首次接入时先批准，更新选择不阻挡接入，也不默认联网', async () => {
  const { invoke } = await import('@tauri-apps/api/core')
  const { emit } = await import('@tauri-apps/api/event')
  render(<Desktop />)
  await click('接入 Agent')
  expect(await screen.findByText('等待 Agent 发起连接')).toBeTruthy()
  expect(screen.queryByText('自动检查更新？')).toBeNull()
  await expect(invoke('test_connect')).rejects.toThrow('批准')
  await act(async () => {
    await emit('changed')
  })
  await screen.findByText('请确认访问权限')
  expect(screen.getAllByRole('dialog')).toHaveLength(1)
  expect(screen.queryByText('等待 Agent 发起连接')).toBeNull()
  expect(screen.queryByText('自动检查更新？')).toBeNull()
  expect(screen.getByText('/tmp/test-client')).toBeTruthy()
  await click('批准')
  expect((await screen.findByRole('status')).textContent).toContain('已授权')
  expect(updateChecks).toBe(0)
  await click('关闭接入提示')
  await click('不检查')
  expect(updateChecks).toBe(0)
  await click('接入')
  expect(await screen.findByText('已授权')).toBeTruthy()
})

it('首启已有待批准请求时直接显示权限，拒绝后不会自行重弹', async () => {
  const { invoke } = await import('@tauri-apps/api/core')
  await expect(invoke('test_connect')).rejects.toThrow('批准')
  render(<Desktop />)
  await screen.findByText('测试助手 请求接入')
  expect(screen.queryByText('自动检查更新？')).toBeNull()
  await click('拒绝')
  expect((await screen.findByRole('status')).textContent).toContain('已拒绝')
  await click('关闭接入提示')
  await click('不检查')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(updateChecks).toBe(0)
})

it('接入页可再接一个 Agent，独立库提示隔离且不复制库路径，剪贴板异常不报成功', async () => {
  const user = userEvent.setup()
  isolated = true
  await enter()
  await click('接入')
  await click('接入 Agent')
  await user.click(await screen.findByRole('button', { name: '拷贝接入指令' }))
  const prompt = await navigator.clipboard.readText()
  expect(prompt).toContain('HUMMINGBIRD_HOME')
  expect(prompt).not.toContain(dir)
  const copy = vi.spyOn(navigator.clipboard, 'writeText').mockRejectedValueOnce(new Error('无剪贴板权限'))
  try {
    await user.click(screen.getByRole('button', { name: '已拷贝指令' }))
    expect((await screen.findByRole('alert')).textContent).toContain('无剪贴板权限')
    expect(screen.queryByText('已拷贝指令')).toBeNull()
  } finally {
    copy.mockRestore()
  }
})

it('接入路径随 App 移动而变化，接口丢失或不可执行时不返回可复制的路径', () => {
  const folder = join(realpathSync(dir), "我的 Agent's")
  const moved = join(realpathSync(dir), '移动后')
  mkdirSync(folder)
  copyFileSync('target/debug/examples/window_test', join(folder, 'window_test'))
  function info(path: string, customHome = false) {
    const env = { ...process.env }
    if (customHome) env.HUMMINGBIRD_HOME = dir
    else delete env.HUMMINGBIRD_HOME
    return JSON.parse(
      execFileSync(join(path, 'window_test'), [dir], {
        input: JSON.stringify({ command: 'connection_info' }),
        encoding: 'utf8',
        env,
      }),
    )
  }
  const binary = 'hummingbird-bridge'
  expect(info(folder).Err).toContain('找不到蜂鸟接口程序')
  writeFileSync(join(folder, binary), '', { mode: 0o600 })
  expect(info(folder).Err).toContain('不可执行')
  chmodSync(join(folder, binary), 0o700)
  expect(info(folder).Ok).toEqual({ command: join(folder, binary), isolated: false })
  renameSync(folder, moved)
  expect(info(moved, true).Ok).toEqual({ command: join(moved, binary), isolated: true })
}, 15000)

it('已授权的 Agent 再次接入时结束等待，不重复弹批准', async () => {
  await enter()
  const { invoke, emit } = await approve()
  await click('接入 Agent')
  await screen.findByText('等待 Agent 发起连接')
  await invoke('test_tools', { calls: [{ name: 'recall', arguments: {} }] })
  await act(async () => {
    await emit('changed')
  })
  expect(await screen.findByText('已授权 测试助手')).toBeTruthy()
  expect(screen.queryByText('等待 Agent 发起连接')).toBeNull()
  expect(screen.queryByRole('button', { name: '批准' })).toBeNull()
})
