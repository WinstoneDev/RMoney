// Navigation, état partagé et verrouillage.
import { api, attempt, button, field, h, whenLocked } from './core.js'
import { addMonths, today } from './format.js'
import { updateNotice, watchUpdates } from './update.js'
import overview from './pages/overview.js'
import operations from './pages/operations.js'
import importing from './pages/importing.js'
import budget from './pages/budget.js'
import planning from './pages/planning.js'
import scenarios from './pages/scenarios.js'
import accounts from './pages/accounts.js'
import privacy from './pages/privacy.js'

const PAGES = {
  apercu: ['Vue d’ensemble', 'M4 13h6V4H4zM14 20h6v-9h-6zM4 20h6v-3H4zM14 7h6V4h-6z', overview],
  operations: ['Opérations', 'M4 6h16M4 12h16M4 18h10', operations],
  importer: ['Importer', 'M12 4v11m0 0 4-4m-4 4-4-4M4 19h16', importing],
  budget: ['Budget', 'M12 3a9 9 0 1 0 9 9h-9z M16 3.9A9 9 0 0 1 20.1 8H16z', budget],
  previsions: ['Prévisions', 'M3 17l5-6 4 3 8-9M15 5h5v5', planning],
  scenarios: ['Scénarios', 'M5 20V10m0 0c0-3 2-5 5-5h9m0 0-3-3m3 3-3 3M5 14c0 0 1 2 5 2h9m0 0-3-3m3 3-3 3', scenarios],
  comptes: ['Comptes', 'M3 9l9-5 9 5zM5 9v9m5-9v9m4-9v9m5-9v9M3 20h18', accounts],
  confidentialite: ['Confidentialité', 'M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3', privacy],
}

const root = document.querySelector('main')
const menu = document.querySelector('#menu')

/** Contexte transmis aux pages. */
export const ctx = {
  state: null,
  month: today().slice(0, 7),
  currency: 'EUR',
  /** Recharge l'état puis la page en gardant le focus et le défilement. */
  refresh: () => show(false),
  go: page => { location.hash = page },
  currencies: () => [...new Set([ctx.currency, ...ctx.state.accounts.map(a => a.currency)])],
  category: id => ctx.state.categories.find(c => c.id === id),
  categoryOptions: (none = 'Sans catégorie') => [['', none], ...ctx.state.categories.map(c => [c.id, c.name])],
  /** Compte proposé d'office : le premier de la devise affichée. */
  defaultAccount: () => (ctx.state.accounts.find(a => a.currency === ctx.currency) ?? ctx.state.accounts[0])?.id,
  accountOptions: () => ctx.state.accounts.map(a => [a.id, `${a.name} · ${a.currency}`]),
}

/** Sélecteurs communs : devise toujours unique, jamais de total croisé. */
export function currencyPicker() {
  const list = ctx.currencies()
  return list.length < 2 ? null : h('select', {
    'aria-label': 'Devise', 'data-key': 'devise',
    onchange: e => { ctx.currency = e.target.value; ctx.refresh() },
  }, list.map(c => h('option', { value: c, selected: c === ctx.currency }, c)))
}

export function monthPicker() {
  const move = n => () => { ctx.month = addMonths(ctx.month, n); ctx.refresh() }
  return [
    button('‹', move(-1), { class: 'icon', 'aria-label': 'Mois précédent', 'data-key': 'mois-' }),
    h('input', {
      type: 'month', 'aria-label': 'Mois affiché', 'data-key': 'mois', value: ctx.month,
      placeholder: 'AAAA-MM',
      // Sans sélecteur de mois (WebKit), le champ accepte n'importe quel texte.
      onchange: e => {
        if (/^\d{4}-(0[1-9]|1[0-2])$/.test(e.target.value)) { ctx.month = e.target.value; ctx.refresh() }
        else if (e.target.value) e.target.value = ctx.month
      },
    }),
    button('›', move(1), { class: 'icon', 'aria-label': 'Mois suivant', 'data-key': 'mois+' }),
  ]
}

export const head = (title, ...tools) =>
  h('header', { class: 'head' }, h('h1', null, title), h('div', { class: 'tools' }, tools))

let ticket = 0
async function show(moved) {
  const mine = ++ticket
  const name = location.hash.slice(1)
  const [title, , page] = PAGES[name] ?? PAGES.apercu
  const active = document.activeElement?.dataset?.key
  root.setAttribute('aria-busy', 'true')
  const ok = await attempt(async () => {
    const state = await api('state')
    if (state.mode === 'locked') return locked()
    const first = !ctx.state
    ctx.state = state
    if (first) ctx.currency = state.settings.currency
    document.documentElement.dataset.theme = state.settings.theme
    const content = await page(ctx)
    // Une navigation plus récente a pris la main.
    if (mine !== ticket) return
    chrome(name in PAGES ? name : 'apercu')
    if (state.mode !== 'demo' && state.settings.updates === 'on') watchUpdates(updated)
    document.title = `${title} · RMoney`
    root.replaceChildren(...[content].flat().filter(Boolean))
  })
  if (mine !== ticket) return
  root.removeAttribute('aria-busy')
  if (!ok && !root.querySelector('h1')) {
    root.replaceChildren(h('p', { class: 'note' }, 'La page n’a pas pu s’afficher.'), button('Réessayer', ctx.refresh))
  }
  if (moved) {
    scrollTo(0, 0)
    root.focus({ preventScroll: true })
  } else if (active) {
    root.querySelector(`[data-key="${CSS.escape(active)}"]`)?.focus({ preventScroll: true })
  }
}

function chrome(current) {
  menu.hidden = false
  menu.querySelector('nav').replaceChildren(...Object.entries(PAGES).map(([key, [label, icon]]) =>
    h('a', { href: `#${key}`, 'aria-current': key === current ? 'page' : null },
      h('svg:svg', { viewBox: '0 0 24 24', 'aria-hidden': 'true' }, h('svg:path', { d: icon })), label)))
  foot()
}

function foot() {
  const { mode, version } = ctx.state
  menu.querySelector('#menu-foot').replaceChildren(...[
    mode === 'demo' && h('span', { class: 'tag warn' }, 'Données fictives'),
    mode === 'vault' && button('Verrouiller', lock, { class: 'small' }),
    h('span', null, `Version ${version}`),
    ...updateNotice(),
  ].filter(Boolean))
}

/** Le résultat arrive plus tard : ne pas reconstruire une page en cours de saisie. */
function updated() {
  if (!ctx.state) return
  foot()
  dispatchEvent(new Event('maj'))
}

function locked() {
  ctx.state = null
  ticket++
  menu.hidden = true
  for (const d of document.querySelectorAll('dialog')) d.close()
  document.title = 'RMoney verrouillé'
  const alert = h('p', { class: 'error', role: 'alert' })
  const ok = h('button', { class: 'primary' }, 'Déverrouiller')
  const pass = field({ name: 'passphrase', label: 'Phrase secrète', type: 'password' })
  root.removeAttribute('aria-busy')
  root.replaceChildren(h('div', { class: 'lock' }, h('h1', null, 'RMoney est verrouillé'),
    h('form', {
      onsubmit: async e => {
        e.preventDefault()
        const input = pass.querySelector('input')
        const done = await attempt(() => api('unlock', { passphrase: input.value }), { alert, buttons: [ok] })
        input.value = ''
        if (done) return show(true)
        input.focus()
      },
    }, pass, alert, ok)))
  pass.querySelector('input').focus()
}

async function lock() {
  if (await attempt(() => api('lock'))) locked()
}

whenLocked(() => ctx.state && locked())
addEventListener('hashchange', () => show(true))

// Verrouillage après inactivité.
let last = Date.now()
for (const type of ['pointerdown', 'keydown', 'wheel']) addEventListener(type, () => { last = Date.now() }, { passive: true })
setInterval(() => {
  const minutes = Number(ctx.state?.settings.autolock ?? 0)
  if (ctx.state?.mode === 'vault' && minutes > 0 && Date.now() - last > minutes * 60_000) lock()
}, 5_000)

// Un fichier lâché hors de la zone d'import ne remplace pas la page.
for (const type of ['dragover', 'drop']) addEventListener(type, e => e.preventDefault())

show(false)

// Autocontrôle demandé par `rmoney-desktop --check`.
if (location.search === '?check') import('./check.js')
