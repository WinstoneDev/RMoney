// Mise en forme pure, testable hors de la fenêtre. Les montants arrivent en
// texte décimal exact (« -1234.50 ») et ne passent jamais par un flottant.

const formats = new Map()
function cached(key, make) {
  if (!formats.has(key)) formats.set(key, make())
  return formats.get(key)
}

export function money(amount, currency, { sign = false } = {}) {
  const f = cached(`${currency}|${sign}`, () => new Intl.NumberFormat('fr-FR', {
    style: 'currency', currency, signDisplay: sign ? 'exceptZero' : 'negative',
  }))
  return f.format(amount)
}

/** Graduation courte pour un axe : 1,5 k. */
export function compact(n) {
  return cached('compact', () => new Intl.NumberFormat('fr-FR', {
    notation: 'compact', maximumFractionDigits: 1,
  })).format(n)
}

export const isNegative = amount => amount.startsWith('-')

/** Texte décimal exact vers une valeur de champ de saisie (« 1234,5 »). */
export function toInput(amount) {
  if (amount == null) return ''
  const trimmed = amount.includes('.') ? amount.replace(/\.?0+$/, '') : amount
  return trimmed === '0' ? '' : trimmed.replace('.', ',')
}

const utc = iso => new Date(`${iso.length === 7 ? `${iso}-01` : iso}T00:00:00Z`)
const dateFormat = (key, options) =>
  cached(key, () => new Intl.DateTimeFormat('fr-FR', { timeZone: 'UTC', ...options }))

export const day = iso => dateFormat('day', { day: 'numeric', month: 'short', year: 'numeric' }).format(utc(iso)).replace(/^1 /, '1er ')
export const shortDay = iso => dateFormat('short', { day: 'numeric', month: 'short' }).format(utc(iso)).replace(/^1 /, '1er ')
export const month = iso => dateFormat('month', { month: 'long', year: 'numeric' }).format(utc(iso))
export const shortMonth = iso => dateFormat('smonth', { month: 'short' }).format(utc(iso))

/** Date locale de l'utilisateur, au format ISO. */
export function today(now = new Date()) {
  const p = n => String(n).padStart(2, '0')
  return `${now.getFullYear()}-${p(now.getMonth() + 1)}-${p(now.getDate())}`
}

export function addMonths(iso, n) {
  const [y, m] = iso.split('-').map(Number)
  const i = y * 12 + m - 1 + n
  return `${String(Math.floor(i / 12)).padStart(4, '0')}-${String(i % 12 + 1).padStart(2, '0')}`
}

export const plural = (n, one, many = `${one}s`) => `${n.toLocaleString('fr-FR')} ${Math.abs(n) < 2 ? one : many}`

/** Graduations rondes couvrant [min, max], zéro inclus. */
export function ticks(min, max, count = 4) {
  const low = Math.min(0, min), high = Math.max(0, max) || (min < 0 ? 0 : 1)
  const span = high - low
  const raw = span / count
  const unit = 10 ** Math.floor(Math.log10(raw))
  const step = [1, 2, 2.5, 5, 10].find(s => s * unit >= raw) * unit
  const out = []
  for (let i = Math.floor(low / step); i <= Math.ceil(high / step); i++) out.push(i * step)
  return out
}

export const PERIODS = {
  weekly: 'Chaque semaine', monthly: 'Chaque mois', quarterly: 'Chaque trimestre', yearly: 'Chaque année',
}
