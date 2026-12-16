// Agent-side acceptance records. Source questions stay in DESIGN, answers are never inferred.
import { readFileSync } from 'node:fs'
const source = readFileSync(new URL('../../开发对照表.md', import.meta.url), 'utf8')
const questions = source
  .split('\n')
  .filter((s) => /^\| \[E\d\d\]/.test(s))
  .map((line) => {
    const [, key, rule, , expected] = line.split('|').map((x) => x.trim())
    return { id: key.slice(1, 4), rule, expected }
  })
if (questions.length !== 45 || new Set(questions.map((q) => q.id)).size !== 45)
  throw Error('规范题索引不完整')
const input = process.argv[2]
if (!input) {
  for (const q of questions)
    console.log(
      JSON.stringify({ ...q, passed: null, evidence: '', signals: 0, written: 0, longTerm: 0, extracted: 0 }),
    )
} else {
  const records = readFileSync(input, 'utf8')
    .trim()
    .split('\n')
    .map((s) => JSON.parse(s))
  const seen = new Set(),
    failed = [],
    pending = []
  let signals = 0,
    written = 0,
    longTerm = 0,
    extracted = 0
  for (const r of records) {
    if (seen.has(r.id) || !questions.some((q) => q.id === r.id)) throw Error('题号重复或无效 ' + r.id)
    seen.add(r.id)
    if (r.passed === null) {
      pending.push(r.id)
      continue
    }
    if (typeof r.passed !== 'boolean' || !r.evidence?.trim()) throw Error('缺少判定或证据 ' + r.id)
    if (
      ![r.signals, r.written, r.longTerm, r.extracted].every((n) => Number.isInteger(n) && n >= 0) ||
      r.signals < r.written ||
      r.written < r.longTerm ||
      r.longTerm < r.extracted
    )
      throw Error('计数关系错误 ' + r.id)
    if (!r.passed) failed.push(r.id)
    signals += r.signals
    written += r.written
    longTerm += r.longTerm
    extracted += r.extracted
  }
  pending.push(...questions.filter((q) => !seen.has(q.id)).map((q) => q.id))
  const rate = (num, den) => (den ? num / den : null)
  console.log(
    JSON.stringify({
      failed,
      pending,
      T17: { written, signals, rate: rate(written, signals) },
      T18: { extracted, longTerm, rate: rate(extracted, longTerm) },
    }),
  )
  if (
    failed.length ||
    pending.length ||
    !signals ||
    !longTerm ||
    written / signals < 0.6 ||
    extracted / longTerm < 0.8
  )
    process.exitCode = 1
}
