import { api, attempt, button, confirm, dialog, empty, field, h, table, toast } from '../core.js'
import { day, isNegative, money, plural, today, toInput } from '../format.js'
import { head, monthPicker } from '../main.js'
import { firstRows } from '../paging.js'

const filter = { account_id: '', category: 'all', search: '', allMonths: false }
/** Lignes dépliées par « Afficher la suite », conservées tant que la vue ne change pas. */
let opened = { view: '', rows: 0 }

export default async function operations(ctx) {
  if (!ctx.state.accounts.length) {
    return [head('Opérations'), empty('Aucun compte', 'Créer un compte avant d’ajouter des opérations.',
      button('Voir les comptes', () => ctx.go('comptes'), { class: 'primary' }))]
  }
  if (!ctx.state.accounts.some(a => String(a.id) === filter.account_id)) filter.account_id = ''
  const query = offset => api('operations', {
    account_id: filter.account_id ? Number(filter.account_id) : null,
    category: filter.category, search: filter.search, month: filter.allMonths ? null : ctx.month, offset,
  })
  const body = h('div', { class: 'panel' })
  const load = async () => {
    const view = JSON.stringify([filter, filter.allMonths || ctx.month])
    if (opened.view !== view) opened = { view, rows: 0 }
    const first = await firstRows(query, opened.rows)
    body.replaceChildren(...results(ctx, first, query))
  }
  const set = key => e => {
    filter[key] = e.target.type === 'checkbox' ? e.target.checked : e.target.value
    return attempt(load)
  }
  let typing
  await load()
  return [
    head('Opérations',
      button('Relier les virements', () => attempt(async () => {
        const { linked } = await api('transfer_detect')
        toast(linked ? `${plural(linked, 'virement relié', 'virements reliés')} entre vos comptes.` : 'Aucun autre virement reconnu avec certitude.')
        await ctx.refresh()
      }), { disabled: ctx.state.accounts.length < 2 }),
      button('Créer un virement', () => newTransfer(ctx), { disabled: ctx.state.accounts.length < 2 }),
      button('Ajouter', () => editOperation(ctx), { class: 'primary' })),
    h('div', { class: 'tools filters', role: 'search' },
      filter.allMonths ? null : monthPicker(),
      h('label', { class: 'tools' }, h('input', { type: 'checkbox', checked: filter.allMonths, 'data-key': 'tous',
        onchange: e => { filter.allMonths = e.target.checked; ctx.refresh() } }), 'Tous les mois'),
      h('select', { 'aria-label': 'Compte', onchange: set('account_id') }, h('option', { value: '' }, 'Tous les comptes'),
        ctx.state.accounts.map(a => h('option', { value: a.id, selected: String(a.id) === filter.account_id }, a.name))),
      h('select', { 'aria-label': 'Catégorie', onchange: set('category') },
        [['all', 'Toutes les catégories'], ['none', 'Sans catégorie'], ['transfer', 'Virements reliés'],
          ...ctx.state.categories.map(c => [String(c.id), c.name])].map(([v, t]) =>
          h('option', { value: v, selected: v === filter.category }, t))),
      h('input', { type: 'search', placeholder: 'Rechercher un libellé', 'aria-label': 'Rechercher un libellé', value: filter.search,
        oninput: e => { clearTimeout(typing); typing = setTimeout(set('search'), 180, e) } })),
    body,
  ]
}

function results(ctx, first, query) {
  if (!first.count) return [h('p', { class: 'muted' }, 'Aucune opération ne correspond à ces filtres.')]
  const rows = first.items.map(o => row(ctx, o))
  const view = table('Opérations', [['Date'], ['Libellé'], ['Catégorie'], ['Montant', 'num']], rows)
  const tbody = view.querySelector('tbody')
  let shown = rows.length
  const more = button('Afficher la suite', () => attempt(async () => {
    const next = await query(shown)
    tbody.append(...next.items.map(o => row(ctx, o)))
    shown += next.items.length
    opened.rows = shown
    more.hidden = shown >= first.count || !next.items.length
  }, { buttons: [more] }), { hidden: shown >= first.count })
  return [
    h('p', { class: 'muted', role: 'status' }, plural(first.count, 'opération'), ' · ',
      first.totals.map(t => money(t.sum, t.currency)).join(' et ')),
    view, more,
  ]
}

function row(ctx, o) {
  return h('tr', null,
    h('td', { class: 'nowrap' }, day(o.booked_on), o.value_on && o.value_on !== o.booked_on && h('small', null, `valeur ${day(o.value_on)}`)),
    h('td', { class: 'label' }, button(o.label, () => editOperation(ctx, o), { 'data-key': `op${o.id}` }),
      h('small', null, o.account, o.counterpart && ` ⇄ ${o.counterpart}`, o.refund_of && ' · remboursement', o.refunded && ' · remboursé')),
    h('td', null, o.transfer_id ? h('span', { class: 'tag' }, 'Virement entre comptes')
      : button(o.category ?? 'Classer', () => classify(ctx, o), { class: 'quiet small', 'data-key': `cat${o.id}`, 'aria-label': `Catégorie de ${o.label} : ${o.category ?? 'aucune'}` })),
    h('td', { class: isNegative(o.amount) ? 'num' : 'num amount-in' }, money(o.amount, o.currency, { sign: true })))
}

function classify(ctx, o) {
  dialog({
    title: 'Classer l’opération', intro: `${o.label}, ${money(o.amount, o.currency)}`,
    fields: [
      field({ name: 'category_id', label: 'Catégorie', type: 'select', options: ctx.categoryOptions(), value: o.category_id, wide: true }),
      field({ name: 'always', label: `Toujours classer « ${o.merchant} » ainsi`, type: 'checkbox',
        hint: 'Crée une règle, appliquée aux prochains imports et aux opérations encore sans catégorie.' }),
    ],
    submit: async v => {
      const r = await api('categorize', { id: o.id, category_id: v.category_id && Number(v.category_id), always: v.always })
      if (r.applied) toast(`${plural(r.applied, 'autre opération classée', 'autres opérations classées')}.`)
      await ctx.refresh()
    },
  })
}

export function editOperation(ctx, o) {
  const linked = o && (o.transfer_id || o.refund_of)
  const box = dialog({
    title: o ? 'Modifier l’opération' : 'Ajouter une opération',
    fields: [
      field({ name: 'label', label: 'Libellé', value: o?.label, maxlength: 300, wide: true }),
      field({ name: 'amount', label: 'Montant', type: 'amount', value: o && toInput(o.amount), placeholder: '-24,50', hint: 'Négatif pour une dépense.' }),
      field({ name: 'account_id', label: 'Compte', type: 'select', options: ctx.accountOptions(), value: o?.account_id ?? (filter.account_id || ctx.defaultAccount()) }),
      field({ name: 'booked_on', label: 'Date', type: 'date', value: o?.booked_on ?? today() }),
      field({ name: 'value_on', label: 'Date de valeur', type: 'date', value: o?.value_on, hint: 'Facultative.' }),
      field({ name: 'category_id', label: 'Catégorie', type: 'select', options: ctx.categoryOptions(o ? undefined : 'Selon les règles'), value: o?.category_id, wide: true }),
    ],
    extra: o ? [
      linked && button('Délier', () => attempt(async () => {
        await api('unlink', { id: o.id })
        box.close()
        await ctx.refresh()
      })),
      !linked && !o.refunded && button('Lier à un virement', () => { box.close(); pickTransfer(ctx, o) }),
      !linked && !isNegative(o.amount) && button('C’est un remboursement', () => { box.close(); pickRefund(ctx, o) }),
      button('Supprimer', () => {
        box.close()
        confirm('Supprimer cette opération ?', `${o.label}, ${money(o.amount, o.currency)}. Un import ultérieur du même relevé la proposera de nouveau.`,
          'Supprimer', async () => { await api('operation_delete', { id: o.id }); await ctx.refresh() })
      }, { class: 'danger' }),
    ] : [],
    submit: async v => {
      await api('operation_save', { ...v, id: o?.id ?? null, account_id: Number(v.account_id),
        amount: v.amount ?? '', label: v.label ?? '', booked_on: v.booked_on ?? '', category_id: v.category_id && Number(v.category_id) })
      if (!o && v.booked_on.slice(0, 7) !== ctx.month) ctx.month = v.booked_on.slice(0, 7)
      await ctx.refresh()
    },
  })
}

function pick(title, intro, none, items, choose) {
  const box = dialog({
    title, intro: items.length ? intro : none,
    fields: items.length ? [h('ul', { class: 'list wide' }, items.map(i => h('li', null,
      button([h('span', null, i.label, h('small', null, `${i.account}, ${day(i.booked_on)}`)), h('b', null, money(i.amount, i.currency))],
        () => attempt(async () => { await choose(i); box.close() }), { class: 'pick' }))))] : [],
  })
}

async function pickTransfer(ctx, o) {
  await attempt(async () => pick('Lier à un virement', 'Choisir l’écriture correspondante. Les deux sortiront du budget.',
    'Aucune écriture de sens opposé dans un autre compte à dix jours près.', await api('transfer_candidates', { id: o.id }),
    async i => { await api('transfer_link', { a: o.id, b: i.id }); await ctx.refresh() }))
}

async function pickRefund(ctx, o) {
  await attempt(async () => pick('Lier à l’achat remboursé', 'Le remboursement réduira cette dépense au lieu de compter comme une entrée.',
    'Aucun achat d’un montant suffisant dans les douze mois précédents.', await api('refund_candidates', { id: o.id }),
    async i => { await api('refund_link', { id: o.id, purchase: i.id }); await ctx.refresh() }))
}

function newTransfer(ctx) {
  const accounts = ctx.accountOptions(), from = ctx.defaultAccount()
  dialog({
    title: 'Virement entre comptes', intro: 'Crée deux écritures liées, sans effet sur le budget.', action: 'Créer',
    fields: [
      field({ name: 'from', label: 'Depuis', type: 'select', options: accounts, value: from }),
      field({ name: 'to', label: 'Vers', type: 'select', options: accounts, value: accounts.find(([id]) => id !== from)?.[0] }),
      field({ name: 'amount', label: 'Montant', type: 'amount' }),
      field({ name: 'received', label: 'Montant reçu', type: 'amount', hint: 'Seulement entre deux devises.' }),
      field({ name: 'on', label: 'Date', type: 'date', value: today() }),
      field({ name: 'label', label: 'Libellé', value: 'Virement entre comptes' }),
    ],
    submit: async v => {
      await api('transfer_create', { ...v, from: Number(v.from), to: Number(v.to), amount: v.amount ?? '', on: v.on ?? '', label: v.label ?? '' })
      await ctx.refresh()
    },
  })
}

