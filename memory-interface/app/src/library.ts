import { firstDay, lastDay } from './dates'
import type { Change, Item, Scene, Snapshot, Stage, State, Version } from './model'

export const views = {
  timeline: ['汇总', 'book', '条'],
  stages: ['人生阶段', 'flag', '段'],
  people: ['身边的人', 'people', '人'],
  portrait: ['画像', 'card', '条'],
  model: ['心智模型', 'doc', '个版本'],
  writes: ['最近写入', 'tray', '次'],
  changes: ['改动记录', 'clock', '条'],
  reads: ['读取日志', 'eye', '次'],
  access: ['接入', 'plug', '个'],
} as const
export type View = keyof typeof views
export const sidebar: [string, View[]][] = [
  ['记录', ['timeline', 'stages', 'people']],
  ['关于你', ['portrait', 'model']],
  ['管理', ['writes', 'changes', 'reads', 'access']],
]
export const rules = '对 Agent 的要求'
export const sections = [
  rules,
  '近期到期',
  '总览',
  '你的情况',
  '身边的人',
  '你的喜好',
  '你是什么样的人',
  '和你协作时',
]
export const parts: [string, string[]][] = [
  ['你的情况', ['基本信息', '人生阶段', '身边的人', '目标与计划']],
  ['你的喜好', ['偏好', '兴趣与专长', '习惯']],
  ['你是什么样的人', ['性格与思维方式', '处事方式', '价值观', '沟通方式']],
  ['你给 Agent 定的规矩', [rules]],
  ['', ['其他']],
]
export const writable = parts.flatMap((p) => p[1]).filter((p) => p !== '人生阶段' && p !== '身边的人')
export type Page = { view: View; sel?: string; open?: string }
export function uniq(values: string[]) {
  return [...new Set(values.filter(Boolean))]
}
export const active = (x: { status: string }) =>
  !['已删除', '已忘记', '已取代', '已改正', '已彻底删除', '已合并'].includes(x.status)
export const stamp = (s: Scene) => (/^\d{4}-\d\d-\d\d/.test(s.stated_at) ? s.stated_at : s.created_at)
export const day = (s: Scene) => stamp(s).slice(0, 10)
export const supports = (s: Scene, i: Item) =>
  i.scenes.includes(s.id) || i.confirms.includes(s.id) || s.supports.includes(i.id)
export const own = (s: Scene) => !['采纳了 Agent 的建议', 'Agent 代定'].includes(s.decided_by)
export const summary = (x?: Snapshot | null) => x?.text || x?.scene || x?.name || ''
export const rowTitle = (c: Change) => summary(c.diffs[0]?.after) || summary(c.diffs[0]?.before) || c.action
export const lineId = (section: string, ids: string[]) => section + ':' + ids.join(',')
// 编辑对象当前的内容。读取次数不算改动，新建的对象没有编号，返回空串。
export function version(state: State, id?: string) {
  if (!id) return ''
  const target = [...state.items, ...state.people, ...state.stages, ...state.scenes].find((x) => x.id === id)
  return target ? JSON.stringify({ ...target, reads: undefined }) : ''
}
export function inStage(scene: Scene, j: Stage) {
  // 发生时间填的是阶段编号时只归入那个阶段，和 search_timeline 一致。
  if (/^J\d+$/.test(scene.occurred)) return scene.occurred === j.id
  const date = scene.occurred || day(scene)
  const [start, end = start] = date.split('..')
  if (!start && !end) return false
  return (
    (!end || !j.start || lastDay(end) >= firstDay(j.start)) &&
    (!j.end || !start || firstDay(start) <= lastDay(j.end))
  )
}
export function sessions(scenes: Scene[]) {
  const groups = new Map<string, Scene[]>()
  for (const s of scenes) {
    const key = [day(s), s.agent, s.batch || s.session || s.id].join(':')
    if (!groups.has(key)) groups.set(key, [])
    groups.get(key)!.push(s)
  }
  return [...groups.values()]
}
export function sortItems(a: Item, b: Item) {
  return (
    Number(a.status === '停用') - Number(b.status === '停用') ||
    Number(b.pinned) - Number(a.pinned) ||
    a.order - b.order ||
    a.created_at.localeCompare(b.created_at)
  )
}
export function versionTitle(v: Version, old?: Version, action?: string) {
  const changes = sections.flatMap((name) => {
    const prior = old?.model[name] || []
    const lines = v.model[name] || []
    if (JSON.stringify(lines) === JSON.stringify(prior)) {
      const pending = v.pending?.[name] || []
      if (JSON.stringify(pending) === JSON.stringify(old?.pending?.[name] || [])) return []
      return [name + (pending.length ? ' · 待更新' : ' · 已整合')]
    }
    const kind =
      action === '整节重写'
        ? '整节重写'
        : lines.length > prior.length
          ? '新增'
          : lines.length < prior.length
            ? '移除'
            : '更新'
    return [name + ' · ' + kind]
  })
  return changes.join('、') || action || '心智模型'
}

export function library(state: State) {
  const scenes = state.scenes.filter(active).sort((a, b) => stamp(a).localeCompare(stamp(b)))
  const items = state.items.filter(active).sort(sortItems)
  const stages = state.stages.filter(active).sort((a, b) => b.start.localeCompare(a.start))
  const people = state.people.filter((p) => active(p) && !p.merged_into)
  const contacts = new Map(people.flatMap((p) => [p.name, ...p.aliases].map((n) => [n, p] as const)))
  const byId = new Map<string, Snapshot>()
  for (const x of [...state.items, ...state.people, ...state.stages, ...state.scenes, ...state.blocks])
    byId.set(x.id, x)
  const days = new Map<string, Scene[]>()
  for (const s of scenes) {
    const d = day(s)
    if (!days.has(d)) days.set(d, [])
    days.get(d)!.push(s)
  }
  const descending = <T extends { at: string }>(a: T, b: T) => Date.parse(b.at) - Date.parse(a.at)
  const versions = [...state.versions].sort((a, b) => b.version - a.version)
  const changes = [...state.changes].reverse().sort(descending)
  const reads = [...state.reads].reverse().sort(descending)
  const writes = [...state.writes].reverse().sort(descending)
  const access = state.access
  const seen = state.settings.seen_at
  const newWrites = writes.filter((w) => !seen || Date.parse(w.at) > Date.parse(seen))
  const requests = access.filter((a) => a.status === '待批准')
  const counts = {
    timeline: scenes.length,
    stages: stages.length,
    people: people.length,
    portrait: items.length,
    model: versions.length,
    writes: writes.length,
    changes: changes.length,
    reads: reads.length,
    access: access.length,
  }
  const badges: Partial<Record<View, number>> = {
    timeline: scenes.length,
    stages: stages.length,
    people: people.length,
    portrait: items.length,
    writes: newWrites.length,
    access: requests.length,
  }
  const keys: Record<View, string[]> = {
    timeline: [...days.keys()].reverse(),
    people: people.map((x) => x.id),
    stages: stages.map((x) => x.id),
    portrait: parts.flatMap((p) => p[1]),
    model: versions.map((v) => String(v.version)),
    writes: writes.map((x) => x.id),
    changes: changes.map((x) => x.id),
    reads: reads.map((x) => x.id),
    access: access.map((x) => x.id),
  }
  const choose = (page: Page) =>
    page.sel && keys[page.view].includes(page.sel) ? page.sel : keys[page.view][0] || ''
  function resolve(id: string, seen = new Set<string>()): Page | undefined {
    if (seen.has(id)) return
    seen.add(id)
    const item = items.find((i) => i.id === id)
    if (item)
      return item.person
        ? { view: 'people', sel: contacts.get(item.person)?.id, open: id }
        : { view: 'portrait', sel: item.part, open: id }
    const scene = scenes.find((s) => s.id === id)
    if (scene) return { view: 'timeline', sel: day(scene), open: id }
    if (stages.some((s) => s.id === id)) return { view: 'stages', sel: id }
    if (people.some((p) => p.id === id)) return { view: 'people', sel: id }
    const replacement =
      state.items.find((i) => i.replaces.includes(id))?.id ||
      state.scenes.find((s) => s.replaces === id)?.id ||
      state.people.find((p) => p.id === id)?.merged_into
    if (replacement && !['已删除', '已忘记'].includes(byId.get(id)?.status || ''))
      return resolve(replacement, seen)
    const change = changes.find((c) => !c.undone && c.diffs.some((d) => d.id === id))
    if (change) return { view: 'changes', sel: change.id }
  }
  function history(item: Item, seen = new Set<string>()): Item[] {
    if (seen.has(item.id)) return []
    seen.add(item.id)
    return state.items.filter((i) => item.replaces.includes(i.id)).flatMap((i) => [i, ...history(i, seen)])
  }
  return {
    state,
    scenes,
    items,
    stages,
    people,
    contacts,
    byId,
    days,
    versions,
    changes,
    reads,
    writes,
    access,
    newWrites,
    requests,
    counts,
    badges,
    keys,
    choose,
    resolve,
    history,
  }
}
export type Library = ReturnType<typeof library>
