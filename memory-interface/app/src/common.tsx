import { Fragment, type MouseEventHandler, type ReactNode } from 'react'
import { Icon, type IconName } from './icons'

export function Button({
  title,
  icon,
  onClick,
  disabled,
  className,
  children,
}: {
  title: string
  icon?: IconName
  onClick?: MouseEventHandler<HTMLButtonElement>
  disabled?: boolean
  className?: string
  children?: ReactNode
}) {
  return (
    <button
      type="button"
      className={className ?? 'b'}
      title={title}
      aria-label={title}
      disabled={disabled}
      onClick={onClick}
    >
      {icon ? <Icon name={icon} /> : (children ?? title)}
    </button>
  )
}

export function Toggle({
  title,
  checked,
  set,
}: {
  title: string
  checked: boolean
  set: (value: boolean) => void
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={title}
      className={'toggle' + (checked ? '' : ' off')}
      onClick={() => set(!checked)}
    />
  )
}

export function Field({ label, children }: { label: string; children?: ReactNode }) {
  if (children == null || children === '' || children === false) return null
  return (
    <>
      <span className="k">{label}</span>
      <div>{children}</div>
    </>
  )
}

export function Join({
  values,
  separator = '、',
  render,
}: {
  values: string[]
  separator?: string
  render: (id: string) => ReactNode
}) {
  return values.map((id, i) => (
    <Fragment key={id}>
      {i > 0 && separator}
      {render(id)}
    </Fragment>
  ))
}

export function Dot() {
  return <span className="dot" />
}

export function Pin() {
  return (
    <span className="pin" title="常驻">
      <Icon name="pin" />
    </span>
  )
}

export function Link({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button
      type="button"
      className="lk"
      onClick={(e) => {
        e.stopPropagation()
        onClick()
      }}
    >
      {children}
    </button>
  )
}

// 对照前后版本的最长公共子序列，用文本节点逐字标注差异。
export function Diff({ before, after }: { before: string; after: string }) {
  if (before === after) return after
  if (!before) return <span className="ins">{after}</span>
  if (!after) return <span className="del">{before}</span>
  const a = Array.from(before)
  const b = Array.from(after)
  if (a.length * b.length > 500000)
    return (
      <>
        <span className="del">{before}</span>
        <span className="ins">{after}</span>
      </>
    )
  const lengths = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1))
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      lengths[i][j] =
        a[i] === b[j] ? lengths[i + 1][j + 1] + 1 : Math.max(lengths[i + 1][j], lengths[i][j + 1])
    }
  }
  const pieces: { style: string; text: string }[] = []
  const push = (style: string, text: string) => {
    const last = pieces.at(-1)
    if (last?.style === style) last.text += text
    else pieces.push({ style, text })
  }
  let i = 0,
    j = 0
  while (i < a.length || j < b.length) {
    if (a[i] === b[j]) {
      push('', a[i++])
      j++
    } else if (i < a.length && (j === b.length || lengths[i + 1][j] >= lengths[i][j + 1])) push('del', a[i++])
    else push('ins', b[j++])
  }
  return pieces.map(({ style, text }, i) => (
    <span key={i} className={style}>
      {text}
    </span>
  ))
}
