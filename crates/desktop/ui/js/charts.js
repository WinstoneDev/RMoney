// Graphiques SVG sans dépendance. Survol et clavier donnent les mêmes valeurs ;
// chaque graphique est doublé d'un tableau.
import { h } from './core.js'
import { compact, day, money, month, shortDay, shortMonth, ticks } from './format.js'

const H = 240, LEFT = 52, RIGHT = 14, TOP = 14, BOTTOM = 26
const s = (tag, props, ...c) => h(`svg:${tag}`, props, ...c)

function frame(label, min, max, W) {
  const marks = ticks(min, max)
  const low = marks[0], high = marks.at(-1)
  const y = v => TOP + (high - v) / (high - low || 1) * (H - TOP - BOTTOM)
  const svg = s('svg', { viewBox: `0 0 ${W} ${H}`, class: 'chart', tabindex: 0, role: 'img', 'aria-label': label },
    marks.map(t => [
      s('line', { x1: LEFT, x2: W - RIGHT, y1: y(t), y2: y(t), class: t === 0 ? 'base' : 'rule' }),
      s('text', { x: LEFT - 8, y: y(t) + 4, 'text-anchor': 'end' }, compact(t)),
    ]))
  return { svg, y }
}

/** Relie pointeur et flèches du clavier à une bulle de valeurs. */
function interactive(svg, xs, W, select, lines) {
  const tip = h('div', { class: 'tip', 'aria-live': 'polite', hidden: true })
  const box = h('div', { class: 'plot' }, svg, tip)
  let current = -1
  const show = i => {
    current = Math.max(0, Math.min(xs.length - 1, i))
    select(current)
    tip.replaceChildren(...lines(current))
    tip.hidden = false
    const ratio = xs[current] / W
    tip.style.setProperty('left', `${ratio * 100}%`)
    tip.classList.toggle('flip', ratio > 0.6)
  }
  const hide = () => {
    current = -1
    select(-1)
    tip.hidden = true
  }
  svg.addEventListener('pointermove', e => {
    const r = svg.getBoundingClientRect()
    const x = (e.clientX - r.left) / r.width * W
    let best = 0
    for (let i = 1; i < xs.length; i++) if (Math.abs(xs[i] - x) < Math.abs(xs[best] - x)) best = i
    if (best !== current) show(best)
  })
  svg.addEventListener('pointerleave', hide)
  svg.addEventListener('blur', hide)
  svg.addEventListener('focus', () => svg.matches(':focus-visible') && show(xs.length - 1))
  svg.addEventListener('keydown', e => {
    const step = { ArrowLeft: -1, ArrowRight: 1 }[e.key]
    if (!step) return
    e.preventDefault()
    show(current < 0 ? xs.length - 1 : current + step)
  })
  return box
}

const tipRow = (key, value, label) =>
  h('p', null, key && h('i', { class: `key ${key}` }), h('b', null, value), ` ${label}`)

const data = (caption, head, rows) => h('details', { class: 'data' }, h('summary', null, 'Voir les données'),
  h('table', null, h('caption', { class: 'sr' }, caption),
    h('thead', null, h('tr', null, head.map((t, i) => h('th', { scope: 'col', class: i ? 'num' : null }, t)))),
    h('tbody', null, rows.map(r => h('tr', null, r.map((c, i) => h('td', { class: i ? 'num' : null }, c)))))))

/** Entrées et dépenses mensuelles ; un mois incomplet est estompé et nommé. */
export function monthly(history, currency) {
  const W = 580
  const nums = history.map(m => [Number(m.income), Number(m.expense)])
  const all = nums.flat()
  const { svg, y } = frame('Entrées et dépenses des douze derniers mois. Flèches gauche et droite pour lire les valeurs.',
    Math.min(...all), Math.max(...all), W)
  const slot = (W - LEFT - RIGHT) / history.length
  const bar = Math.min(18, slot * 0.32)
  const xs = history.map((_, i) => LEFT + slot * (i + 0.5))
  const groups = history.map((m, i) => {
    const column = (v, x, cls) => {
      const top = y(v), base = y(0)
      const tall = Math.abs(base - top)
      if (tall < 0.5) return null
      const r = Math.min(4, tall), up = v > 0 ? 1 : -1
      return s('path', { class: cls, d: `M${x} ${base}V${top + r * up}q0 ${-r * up} ${r} ${-r * up}h${bar - 2 * r}q${r} 0 ${r} ${r * up}V${base}Z` })
    }
    return s('g', { class: m.complete ? 'month' : 'month partial' },
      column(nums[i][0], xs[i] - bar - 1, 'income'), column(nums[i][1], xs[i] + 1, 'expense'),
      s('text', { x: xs[i], y: H - 8, 'text-anchor': 'middle' }, shortMonth(m.month)))
  })
  svg.append(...groups)
  const status = m => m.complete ? '' : ' (incomplet)'
  return h('figure', null,
    h('figcaption', { class: 'legend' }, h('span', null, h('i', { class: 'swatch income' }), 'Entrées'),
      h('span', null, h('i', { class: 'swatch expense' }), 'Dépenses'),
      history.some(m => !m.complete) && h('span', null, h('i', { class: 'swatch partial' }), 'Mois incomplet')),
    interactive(svg, xs, W, i => groups.forEach((g, n) => g.classList.toggle('active', n === i)), i => [
      h('p', { class: 'when' }, month(history[i].month) + status(history[i])),
      tipRow('income', money(history[i].income, currency), 'entrées'),
      tipRow('expense', money(history[i].expense, currency), 'dépenses'),
    ]),
    data('Entrées et dépenses par mois', ['Mois', 'Entrées', 'Dépenses'],
      history.map(m => [month(m.month) + status(m), money(m.income, currency), money(m.expense, currency)])))
}

/** Solde passé (trait plein) puis projeté (tirets), en marches d'escalier. */
export function balance(past, future, until, currency) {
  const W = 900
  const time = d => Date.parse(`${d}T00:00:00Z`)
  const points = [...past.slice(0, -1).map(p => [...p, false]), ...future.map(p => [...p, true])]
  const nums = points.map(p => Number(p[1]))
  const { svg, y } = frame('Solde passé et projeté. Flèches gauche et droite pour lire les valeurs.',
    Math.min(...nums), Math.max(...nums), W)
  const t0 = time(points[0][0]), t1 = time(until)
  const x = d => LEFT + (time(d) - t0) / (t1 - t0) * (W - LEFT - RIGHT)
  const xs = points.map(p => x(p[0]))
  const start = past.length - 1
  const path = (from, to, end) => {
    let d = `M${xs[from]} ${y(nums[from])}`
    for (let i = from + 1; i <= to; i++) d += `H${xs[i]}V${y(nums[i])}`
    return end ? `${d}H${end}` : d
  }
  const now = xs[start]
  const dot = s('circle', { r: 5, class: 'dot', cx: -20, cy: 0 })
  const cross = s('line', { y1: TOP, y2: H - BOTTOM, x1: -20, x2: -20, class: 'cross' })
  const months = []
  for (let m = points[0][0].slice(0, 7); ;) {
    const [yy, mm] = m.split('-').map(Number)
    m = mm === 12 ? `${yy + 1}-01` : `${yy}-${String(mm + 1).padStart(2, '0')}`
    if (time(`${m}-01`) > t1) break
    months.push(m)
  }
  const every = Math.ceil(months.length / 10)
  svg.append(
    ...months.filter((_, i) => i % every === 0).map(m =>
      s('text', { x: Math.min(x(`${m}-01`), W - RIGHT - 12), y: H - 8, 'text-anchor': 'middle' }, shortMonth(m))),
    s('line', { x1: now, x2: now, y1: TOP, y2: H - BOTTOM, class: 'today' }),
    s('text', { x: now + 6, y: TOP + 8 }, 'Aujourd’hui'),
    s('path', { d: path(0, start), class: 'line past' }),
    s('path', { d: path(start, points.length - 1, x(until)), class: 'line future' }), cross, dot)
  const kind = i => points[i][2] && i > start ? 'projeté' : 'réalisé'
  return h('figure', null,
    h('figcaption', { class: 'legend' }, h('span', null, h('i', { class: 'stroke past' }), 'Réalisé'),
      h('span', null, h('i', { class: 'stroke future' }), 'Projeté')),
    interactive(svg, xs, W, i => {
      const at = i < 0 ? -20 : xs[i]
      dot.setAttribute('cx', at)
      dot.setAttribute('cy', i < 0 ? 0 : y(nums[i]))
      cross.setAttribute('x1', at)
      cross.setAttribute('x2', at)
    }, i => [h('p', { class: 'when' }, day(points[i][0])), tipRow('income', money(points[i][1], currency), kind(i))]),
    data('Solde par date', ['Date', 'Solde', 'Nature'],
      points.map((p, i) => [shortDay(p[0]), money(p[1], currency), kind(i)])))
}

/** Jauge d'enveloppe : la couleur suit l'état, le texte le dit aussi. */
export function meter(spent, limit, label) {
  const ratio = limit > 0 ? spent / limit : 0
  const level = ratio > 1 ? 'over' : ratio > 0.85 ? 'near' : 'fine'
  return h('div', { class: `meter ${level}`, role: 'img', 'aria-label': label,
    vars: { '--fill': `${Math.max(0, Math.min(1, ratio)) * 100}%` } })
}
