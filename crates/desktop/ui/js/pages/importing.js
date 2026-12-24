import { api, attempt, button, confirm, empty, field, h, section, table, toast, upload } from '../core.js'
import { day, isNegative, money, plural } from '../format.js'
import { head } from '../main.js'
import { editAccount } from './accounts.js'

/** Import en cours, conservé si l'utilisateur change de page. */
let job = null

const SEPARATORS = [[';', 'Point-virgule'], [',', 'Virgule'], ['\t', 'Tabulation'], ['|', 'Barre verticale']]
const LABELS = { new: ['Nouvelle', 'tag good'], duplicate: ['Déjà présente', 'tag'], error: ['Erreur', 'tag bad'] }

export default async function importing(ctx) {
  if (!ctx.state.accounts.length) {
    return [head('Importer un relevé'), empty('Aucun compte', 'Créer le compte qui recevra les opérations.',
      button('Créer un compte', () => editAccount(ctx), { class: 'primary' }))]
  }
  if (job) {
    try {
      return await review(ctx)
    } catch (e) {
      // Verrouillage ou redémarrage : le fichier n'est plus en mémoire.
      job = null
      toast(e.message)
    }
  }
  return [head('Importer un relevé'), dropZone(ctx), await history(ctx)]
}

function dropZone(ctx) {
  const alert = h('p', { class: 'error', role: 'alert' })
  const take = file => file && attempt(async () => {
    const info = await upload(file)
    job = { ...info, account_id: ctx.defaultAccount(), show: 'all', force: new Set(), skip_errors: false }
    await ctx.refresh()
  }, { alert })
  const zone = h('div', {
    class: 'drop',
    ondragover: () => zone.classList.add('over'), ondragleave: () => zone.classList.remove('over'),
    ondrop: e => { zone.classList.remove('over'); take(e.dataTransfer.files[0]) },
  }, h('h2', null, 'Déposer un fichier CSV'),
  h('p', { class: 'muted' }, 'Rien n’est enregistré avant votre accord : l’aperçu montre les erreurs et les doublons.'),
  h('label', { class: 'file' }, 'Choisir un fichier',
    h('input', { type: 'file', class: 'sr', accept: '.csv,.txt,.tsv,text/csv', onchange: e => take(e.target.files[0]) })), alert)
  return zone
}

async function history(ctx) {
  const list = await api('imports')
  return section('Imports précédents', null, list.length ? h('ul', { class: 'list' }, list.map(i => h('li', null,
    h('span', { class: 'grow' }, i.file_name, h('small', null, `${i.account}, ${plural(i.count, 'opération')}, importé le ${day(i.imported_on)}`)),
    button('Annuler l’import', () => confirm('Annuler cet import ?', `${plural(i.count, 'opération')} du fichier ${i.file_name} seront supprimées, avec leurs corrections.`,
      'Annuler l’import', async () => { await api('import_undo', { id: i.id }); await ctx.refresh() }), { class: 'small' }))))
    : h('p', { class: 'muted' }, 'Aucun import pour l’instant.'))
}

async function review(ctx) {
  const c = job.config
  if (!ctx.state.accounts.some(a => a.id === job.account_id)) job.account_id = ctx.defaultAccount()
  const preview = offset => api('import_preview', { account_id: job.account_id, config: c, show: job.show, offset })
  const results = h('div', { class: 'panel' })
  const columnsOf = p => p.columns.map((t, i) => [i, `${i + 1}. ${t || 'sans titre'}`])
  const p = await preview(0)

  const update = change => attempt(async () => {
    change()
    job.force.clear()
    await ctx.refresh()
  })
  const number = v => v === '' ? null : Number(v)
  const pick = (name, label, optional) => field({
    name, label, type: 'select', value: c[name], 'data-key': `col-${name}`,
    options: optional ? [['', 'Aucune'], ...columnsOf(p)] : columnsOf(p),
    onchange: e => update(() => { c[name] = number(e.target.value) }),
  })
  const choice = (name, label, options, parse = v => v) => field({
    name, label, type: 'select', options, value: c[name], 'data-key': `cfg-${name}`,
    onchange: e => update(() => { c[name] = parse(e.target.value) }),
  })
  const split = c.amount == null
  const config = section('Lecture du fichier', null, h('div', { class: 'grid three' },
    field({ name: 'account_id', label: 'Compte', type: 'select', options: ctx.accountOptions(), value: job.account_id, 'data-key': 'cfg-compte',
      onchange: e => update(() => { job.account_id = Number(e.target.value) }) }),
    choice('separator', 'Séparateur', SEPARATORS),
    choice('date_order', 'Format des dates', [['dmy', 'Jour, mois, année'], ['ymd', 'Année, mois, jour'], ['mdy', 'Mois, jour, année']]),
    choice('decimal', 'Signe décimal', [['comma', 'Virgule'], ['dot', 'Point']]),
    field({ name: 'first_row', label: 'Lignes d’en-tête à ignorer', type: 'number', min: 0, max: 1000, value: c.first_row, 'data-key': 'cfg-entete',
      onchange: e => update(() => { c.first_row = Math.max(0, Math.trunc(Number(e.target.value) || 0)) }) }),
    pick('date', 'Colonne date'), pick('label', 'Colonne libellé'),
    field({ name: 'mode', label: 'Montants', type: 'select', value: split ? 'split' : 'signed', 'data-key': 'cfg-mode',
      options: [['signed', 'Une colonne signée'], ['split', 'Débit et crédit séparés']],
      onchange: e => update(() => {
        const last = Math.max(1, p.columns.length - 1)
        Object.assign(c, e.target.value === 'split' ? { amount: null, debit: last - 1, credit: last } : { amount: last, debit: null, credit: null })
      }) }),
    split ? [pick('debit', 'Colonne débit'), pick('credit', 'Colonne crédit')] : pick('amount', 'Colonne montant'),
    pick('value_date', 'Date de valeur', true),
    pick('external_id', 'Identifiant bancaire', true)))

  const draw = page => {
    const rows = page.items.map(i => line(i, page.currency))
    const total = job.show === 'all' ? p.new + p.duplicate + p.error : p[job.show]
    const view = table('Aperçu des lignes', [['Ligne'], ['Date'], ['Libellé'], ['État'], ['Montant', 'num']], rows)
    const tbody = view.querySelector('tbody')
    let shown = rows.length
    const more = button('Afficher la suite', () => attempt(async () => {
      const next = await preview(shown)
      tbody.append(...next.items.map(i => line(i, next.currency)))
      shown += next.items.length
      more.hidden = shown >= total
    }, { buttons: [more] }), { hidden: shown >= total })
    results.replaceChildren(h('header', null, h('h2', null, 'Aperçu'),
      h('div', { class: 'tabs' }, [['all', 'Toutes', p.new + p.duplicate + p.error], ['new', 'Nouvelles', p.new], ['duplicate', 'Déjà présentes', p.duplicate], ['error', 'Erreurs', p.error]]
        .map(([key, text, n]) => button(`${text} (${n})`, () => attempt(async () => {
          job.show = key
          draw(await preview(0))
          results.querySelector('[aria-pressed=true]').focus()
        }), { class: 'small', 'aria-pressed': String(job.show === key) })))),
    rows.length ? view : h('p', { class: 'muted' }, 'Aucune ligne dans cette vue.'), more)
  }
  draw(p)

  const alert = h('p', { class: 'error', role: 'alert' })
  const count = h('span')
  const go = h('button', { class: 'primary', type: 'button', onclick: () => attempt(async () => {
    const r = await api('import_commit', { account_id: job.account_id, config: c, skip_errors: job.skip_errors, force: [...job.force] })
    job = null
    if (p.to) ctx.month = p.to.slice(0, 7)
    toast(`${plural(r.imported, 'opération importée', 'opérations importées')} dans ${r.account}.${r.linked ? ` ${plural(r.linked, 'virement relié', 'virements reliés')} à un autre compte.` : ''}`)
    ctx.go('operations')
  }, { alert, buttons: [go] }) }, count)
  const sync = () => {
    const n = p.new + job.force.size
    count.textContent = `Importer ${plural(n, 'opération')}`
    go.disabled = !n || (p.error > 0 && !job.skip_errors)
  }
  function line(i, currency) {
    const [text, cls] = LABELS[i.status]
    return h('tr', null, h('td', null, i.line), h('td', { class: 'nowrap' }, i.booked_on ? day(i.booked_on) : ''),
      h('td', { class: 'label' }, i.errors ? i.errors.join(' ; ') : i.label),
      h('td', null, h('span', { class: cls }, text), i.status === 'duplicate' && h('label', { class: 'tools hint' },
        h('input', { type: 'checkbox', checked: job.force.has(i.line), onchange: e => { job.force[e.target.checked ? 'add' : 'delete'](i.line); sync() } }), 'Importer quand même')),
      h('td', { class: i.amount && !isNegative(i.amount) ? 'num amount-in' : 'num' }, i.amount ? money(i.amount, currency, { sign: true }) : ''))
  }
  sync()
  return [
    head(`Importer ${job.name}`, button('Abandonner', () => attempt(async () => { job = null; await api('import_cancel'); await ctx.refresh() })), go),
    alert,
    job.encoding !== 'UTF-8' && h('p', { class: 'note' }, 'Ce fichier n’est pas en UTF-8. Il est lu en Windows-1252 : vérifier les accents dans l’aperçu.'),
    p.error > 0 && h('div', { class: 'note' }, field({ name: 'skip', type: 'checkbox', value: job.skip_errors,
      label: `Ignorer ${plural(p.error, 'ligne en erreur', 'lignes en erreur')} et importer le reste`,
      onchange: e => { job.skip_errors = e.target.checked; sync() } })),
    h('p', { class: 'muted', role: 'status' }, p.new
      ? `${plural(p.new, 'nouvelle opération', 'nouvelles opérations')} du ${day(p.from)} au ${day(p.to)} : ${money(p.income, p.currency)} d’entrées, ${money(p.expense, p.currency)} de sorties.`
      : 'Aucune nouvelle opération avec ces réglages.'),
    config, results,
  ]
}
