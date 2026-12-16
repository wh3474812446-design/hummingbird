import { dateLabel, DAY, dayKey, firstDay, lastDay, md } from './dates'
import type { Stage } from './model'

export const period = (j: Stage) =>
  j.end ? dateLabel(j.start) + ' – ' + dateLabel(j.end) : dateLabel(j.start) + '起'
export const shortPeriod = (j: Stage) => (j.end ? j.start.slice(0, 4) + '–' + j.end.slice(0, 4) : period(j))

export const endDay = (j: Stage) => (j.end ? lastDay(j.end) : dayKey())
export const overlaps = (a: Stage, b: Stage) =>
  a.id !== b.id && firstDay(a.start) < endDay(b) && firstDay(b.start) < endDay(a)
export function onDay(stages: Stage[], d: string) {
  const active = stages.filter((j) => firstDay(j.start) <= d && (!j.end || d <= lastDay(j.end)))
  return active.some((j) => firstDay(j.start) === d)
    ? active.filter((j) => endDay(j) !== d || !j.end || firstDay(j.start) === d)
    : active
}
export function chapter(stages: Stage[]) {
  return [...stages].sort(
    (a, b) =>
      (a.end ? lastDay(a.end) : '9999-12-31').localeCompare(b.end ? lastDay(b.end) : '9999-12-31', 'en', {
        numeric: true,
      }) || b.start.localeCompare(a.start),
  )[0]
}

const stamp = (d: string) => Date.parse(firstDay(d))

function ticks(left: number, right: number, max: number) {
  const start = new Date(left)
  const year = start.getUTCFullYear()
  const span = (right - left) / DAY
  const monthSpan = span / 30 / max
  const step = [1, 3, 6, 12, 24, 60, 120, 240, 600, 1200, 6000, 12000].find((n) => n >= monthSpan) || 12000
  const markers: { t: number; text: string }[] = []
  if (span < 40) {
    const delta = Math.max(1, Math.ceil(span / max))
    for (let t = Math.ceil(left / DAY) * DAY; t < right; t += delta * DAY) {
      markers.push({ t, text: md(new Date(t).toISOString()) })
    }
  } else {
    let m = Math.ceil((year * 12 + start.getUTCMonth()) / step) * step
    for (; m <= (new Date(right).getUTCFullYear() + 1) * 12; m += step) {
      const t = Date.UTC(Math.floor(m / 12), m % 12, 1)
      if (t < left || t > right) continue
      const text =
        step >= 12
          ? String(m / 12)
          : (m % 12 === 0 || !markers.length ? Math.floor(m / 12) + '年' : '') + ((m % 12) + 1) + '月'
      markers.push({ t, text })
    }
  }
  return markers
}

export function StageChart({
  stages,
  selected,
  select,
}: {
  stages: Stage[]
  selected: string
  select: (id: string) => void
}) {
  if (!stages.length) return null
  const today = stamp(dayKey())
  const earliest = stages.reduce((n, j) => Math.min(n, stamp(j.start)), today - DAY)
  const left = earliest - (today - earliest) * 0.02
  const zoom = today - earliest > 3 * 365.25 * DAY
  const past = new Date(today)
  past.setUTCFullYear(past.getUTCFullYear() - 1)
  const cut = past.getTime()
  const pos = (t: number) => {
    const ratio = !zoom
      ? (t - left) / (today - left)
      : t < cut
        ? (0.7 * (t - left)) / (cut - left)
        : 0.7 + (0.3 * (t - cut)) / (today - cut)
    return Math.min(100, Math.max(0, ratio * 100))
  }
  const markers = (
    zoom
      ? [
          ...ticks(left, cut, 5).filter((x) => pos(x.t) < 65),
          ...ticks(cut, today, 4).filter((x) => pos(x.t) > 74),
        ]
      : ticks(left, today, 7)
  ).filter((x) => pos(x.t) < 90)
  return (
    <>
      <div className="ga">
        {markers.map(({ t, text }) => (
          <span key={t} className={pos(t) < 4 ? 'l' : ''} style={{ left: pos(t) + '%' }}>
            {text}
          </span>
        ))}
        <span className="r" style={{ left: '100%' }}>
          今天
        </span>
      </div>
      {stages.map((j) => {
        const x = pos(stamp(j.start))
        const w = Math.max(0, pos(stamp(endDay(j))) - x)
        return (
          <button key={j.id} className={'gr' + (selected === j.id ? ' on' : '')} onClick={() => select(j.id)}>
            <div className="gn">
              <div>{j.name}</div>
              <div className="s">{shortPeriod(j)}</div>
            </div>
            <span className="gtr">
              {markers.map(({ t }) => (
                <i key={t} style={{ left: pos(t) + '%' }} />
              ))}
              <i style={{ left: '100%' }} />
              {zoom && <i className="cut" style={{ left: '70%' }} />}
              <b style={{ left: 'min(' + x + '%, 100% - 6px)', width: w + '%' }} />
            </span>
          </button>
        )
      })}
    </>
  )
}
