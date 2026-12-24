import { api, attempt, button, dialog, empty, field, h, section, toast } from '../core.js'
import { isNegative, money, month, toInput } from '../format.js'
import { meter } from '../charts.js'
import { currencyPicker, head, monthPicker } from '../main.js'
import { gapsNote } from './overview.js'

export default async function budget(ctx) {
  const b = await api('budget', { month: ctx.month, currency: ctx.currency })
  const m = v => money(v, b.currency)
  const expenses = b.categories.filter(c => c.kind === 'expense')
  const income = b.categories.filter(c => c.kind === 'income' && Number(c.total) !== 0)
  return [
    head('Budget', currencyPicker(), monthPicker()),
    gapsNote(b.gaps),
    h('section', { class: 'panel hero' },
      h('p', { class: 'lead' }, h('span', null, `Reste en ${month(b.month)}`), h('strong', null, m(b.net))),
      h('p', { class: 'stat' }, h('span', null, 'Entrées'), h('strong', null, m(b.income))),
      h('p', { class: 'stat' }, h('span', null, 'Dépenses'), h('strong', null, m(b.expense))),
      h('p', { class: 'stat' }, h('span', null, 'Enveloppes'), h('strong', null, m(b.allocated)))),
    section('Dépenses et enveloppes', button('Nouvelle catégorie', () => editCategory(ctx), { class: 'small' }),
      h('p', { class: 'hint' }, `Une enveloppe saisie ici vaut à partir de ${month(b.month)} et pour les mois suivants. Vider le champ la retire.`),
      expenses.length ? h('div', null, expenses.map(c => line(ctx, b, c))) : empty('Aucune catégorie', 'Créer une catégorie de dépense.')),
    income.length > 0 && section('Entrées', null, h('ul', { class: 'list' }, income.map(c =>
      h('li', null, h('span', { class: 'grow' }, c.name), h('b', null, m(c.total)))))),
  ]
}

function line(ctx, b, c) {
  const spent = -Number(c.total)
  const over = c.left && isNegative(c.left)
  const note = c.envelope && (over ? `Dépassement de ${money(c.left.slice(1), b.currency)}` : `Reste ${money(c.left, b.currency)}`)
  const shown = isNegative(c.total) ? c.total.slice(1) : Number(c.total) ? `-${c.total}` : c.total
  return h('div', { class: 'budget-row' },
    h('span', null, c.name, note && [' ', h('span', { class: over ? 'tag bad' : 'tag' }, note)]),
    h('b', { class: 'num' }, money(shown, b.currency)),
    c.id == null ? h('span', { class: 'hint' }, 'À classer') : h('input', {
      inputmode: 'decimal', autocomplete: 'off', placeholder: 'Enveloppe', value: toInput(c.envelope), 'data-key': `env${c.id}`,
      'aria-label': `Enveloppe mensuelle ${c.name}`,
      onchange: e => attempt(async () => {
        await api('envelope_set', { category_id: c.id, currency: b.currency, month: b.month, amount: e.target.value })
        toast('Enveloppe enregistrée.')
        await ctx.refresh()
      }),
    }),
    c.envelope && meter(spent, Number(c.envelope), `${c.name} : ${note}`))
}

export function editCategory(ctx, c) {
  dialog({
    title: c ? 'Modifier la catégorie' : 'Nouvelle catégorie',
    fields: [
      field({ name: 'name', label: 'Nom', value: c?.name, maxlength: 40 }),
      field({ name: 'kind', label: 'Nature', type: 'select', options: [['expense', 'Dépense'], ['income', 'Entrée'], ['transfer', 'Hors budget (entre mes comptes)']], value: c?.kind }),
    ],
    submit: async v => {
      await api('category_save', { ...v, id: c?.id ?? null, name: v.name ?? '' })
      await ctx.refresh()
    },
  })
}
