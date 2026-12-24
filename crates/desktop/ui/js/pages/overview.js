import { api, button, empty, h, section } from '../core.js'
import { day, isNegative, money, month, shortDay } from '../format.js'
import { monthly } from '../charts.js'
import { currencyPicker, head, monthPicker } from '../main.js'
import { editAccount } from './accounts.js'

export const gapsNote = gaps => gaps.length > 0 && h('div', { class: 'note', role: 'note' },
  h('strong', null, 'Mois incomplet'), gaps.length === 1 ? ` : ${gaps[0]}.` : h('ul', null, gaps.map(g => h('li', null, g))))

export default async function overview(ctx) {
  if (!ctx.state.accounts.length) {
    return [head('Bienvenue dans RMoney'), empty('Commencer par un compte',
      'Indiquer son nom et son solde de départ. L’import d’un relevé CSV vient ensuite. Tout reste sur cet ordinateur.',
      button('Créer un compte', () => editAccount(ctx), { class: 'primary' }))]
  }
  const [b, t] = await Promise.all([
    api('budget', { month: ctx.month, currency: ctx.currency }),
    api('treasury', { currency: ctx.currency, months: 1 }),
  ])
  const top = b.categories.filter(c => isNegative(c.total)).slice(0, 6)
  const accounts = ctx.state.accounts.filter(a => a.currency === ctx.currency)
  const stat = (label, value, key) =>
    h('p', { class: 'stat' }, h('span', null, key && h('i', { class: `swatch ${key}` }), label), h('strong', null, value))
  return [
    head('Vue d’ensemble', currencyPicker(), monthPicker()),
    gapsNote(b.gaps),
    h('section', { class: 'panel hero' },
      h('p', { class: 'lead' }, h('span', null, `Solde du budget, ${month(b.month)}`),
        h('strong', null, money(b.net, b.currency))),
      stat('Entrées', money(b.income, b.currency), 'income'),
      stat('Dépenses', money(b.expense, b.currency), 'expense')),
    h('div', { class: 'columns' },
      section('Douze mois', null, monthly(b.history, b.currency)),
      section('Comptes', button('Gérer', () => ctx.go('comptes'), { class: 'quiet small' }),
        accounts.length ? h('ul', { class: 'list' }, accounts.map(a => h('li', null,
          h('span', { class: 'grow' }, a.name, h('small', null, a.last_on ? `Dernière opération le ${day(a.last_on)}` : 'Aucune opération')),
          h('b', null, money(a.balance, a.currency)))))
          : h('p', { class: 'muted' }, `Aucun compte en ${ctx.currency}.`))),
    h('div', { class: 'columns' },
      section('Principales dépenses', button('Voir le budget', () => ctx.go('budget'), { class: 'quiet small' }),
        top.length ? h('ul', { class: 'list' }, top.map(c => h('li', null, h('span', { class: 'grow' }, c.name),
          h('b', null, money(c.total, b.currency)))))
          : h('p', { class: 'muted' }, 'Aucune dépense ce mois-ci.')),
      section('Trente prochains jours', button('Prévisions', () => ctx.go('previsions'), { class: 'quiet small' }),
        t.events.length ? h('ul', { class: 'list' }, t.events.slice(0, 6).map(e => h('li', null,
          h('span', { class: 'grow' }, e.label, h('small', null, shortDay(e.on), e.late && ' · en retard')),
          h('b', null, money(e.amount, t.currency, { sign: true })))))
          : h('p', { class: 'muted' }, 'Aucune échéance confirmée.'))),
  ]
}
