// 时间线按写入时所在时区分日，不让浏览器把午夜附近的记录挪到另一天。
export const DAY = 86400000
const pad = (n: number) => String(n).padStart(2, '0')
export function dayKey(d = new Date()) {
  return [d.getFullYear(), pad(d.getMonth() + 1), pad(d.getDate())].join('-')
}

export function dateLabel(value: string) {
  const day = value.slice(0, 10)
  if (/^\d\d-\d\d$/.test(day)) return day.split('-').map(Number).join('月') + '日'
  if (!/^\d{4}(-\d{2}){0,2}$/.test(day)) return day
  const [y, m, d] = day.split('-').map(Number)
  return y + '年' + (m ? m + '月' : '') + (d ? d + '日' : '')
}

export function lastDay(date: string) {
  if (date.length === 4) return date + '-12-31'
  if (date.length === 7) {
    const [y, m] = date.split('-').map(Number)
    return date + '-' + new Date(y, m, 0).getDate()
  }
  return date.slice(0, 10)
}
export const firstDay = (date: string) =>
  date.length === 4 ? date + '-01-01' : date.length === 7 ? date + '-01' : date.slice(0, 10)
export const dayNumber = (date: string) => Date.parse(date.slice(0, 10)) / DAY
const age = (date: string) => dayNumber(dayKey()) - dayNumber(date)
const weekday = (date: string) => '星期' + '日一二三四五六'[new Date(date.slice(0, 10)).getUTCDay()]

export function md(date: string) {
  if (date.length < 10 || date.slice(0, 4) !== dayKey().slice(0, 4)) return dateLabel(date)
  return dateLabel(date.slice(5, 10))
}
export const mdw = (date: string) => md(date) + ' ' + weekday(date)
export function clock(date: string) {
  if (!/[ T]\d\d:\d\d/.test(date)) return ''
  const h = +date.slice(11, 13)
  const period = h < 6 ? '凌晨' : h < 12 ? '上午' : h < 13 ? '中午' : h < 18 ? '下午' : '晚上'
  return period + ' ' + (h % 12 || 12) + date.slice(13, 16)
}
export function rel(date: string, time = false) {
  const days = age(date)
  if (days === 0) return (time && clock(date)) || '今天'
  if (days === 1) return '昨天'
  return days < 7 && days > 1 ? weekday(date) : md(date)
}
export function full(date?: string) {
  if (!date) return '—'
  const d = age(date)
  return ((d === 0 ? '今天' : d === 1 ? '昨天' : md(date)) + ' ' + clock(date)).trim()
}
export function group(date: string) {
  const days = age(date)
  if (days === 0) return '今天'
  if (days === 1) return '昨天'
  if (days < 7) return '过去 7 天'
  if (days < 30) return '过去 30 天'
  return (
    (date.slice(0, 4) === dayKey().slice(0, 4) ? '' : date.slice(0, 4) + ' 年 ') +
    Number(date.slice(5, 7)) +
    ' 月'
  )
}
