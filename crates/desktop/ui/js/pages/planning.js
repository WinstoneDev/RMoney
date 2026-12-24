import { api, attempt, button, confirm, dialog, field, h, section, table } from '../core.js'
import { day, isNegative, money, PERIODS, today, toInput } from '../format.js'
import { balance } from '../charts.js'
import { currencyPicker, head } from '../main.js'

const view = { months: 3, envelopes: false }
const SOURCES = { recurrence: 'Récurrence', reserve: 'Réserve', envelope: 'Enveloppe', dated: 'Opération datée' }

export default async function planning(ctx) {
  const [t, r, s] = await Promise.all([
    api('treasury', { currency: ctx.currency, ...view }), api('recurrences'), api('reserves', { currency: ctx.currency }),
  ])
  const m = (v, o) => money(v, t.currency, o)
  const low = t.lowest
  return [
    head('Prévisions', currencyPicker(),
      h('select', { 'aria-label': 'Horizon', 'data-key': 'horizon', onchange: e => { view.months = Number(e.target.value); ctx.refresh() } },
        [[1, '1 mois'], [3, '3 mois'], [6, '6 mois'], [12, '12 mois']].map(([v, text]) => h('option', { value: v, selected: v === view.months }, text)))),
    section('Trésorerie', h('label', { class: 'tools' }, h('input', { type: 'checkbox', checked: view.envelopes, 'data-key': 'enveloppes',
      onchange: e => { view.envelopes = e.target.checked; ctx.refresh() } }), 'Compter les enveloppes'),
    h('div', { class: 'hero' },
      h('p', { class: 'stat' }, h('span', null, 'Solde aujourd’hui'), h('strong', null, m(t.balance))),
      h('p', { class: 'stat' }, h('span', null, `Point bas, le ${day(low[0])}`), h('strong', null, m(low[1]))),
      isNegative(low[1]) && h('span', { class: 'tag bad' }, 'Découvert prévu')),
    balance(t.past, t.points, t.until, t.currency),
    h('p', { class: 'hint' }, `Projection établie sur les échéances confirmées${view.envelopes ? ' et les enveloppes, placées en fin de mois' : ' ; les dépenses courantes n’y figurent pas'}.`)),
    r.candidates.length > 0 && section('Récurrences à confirmer', null,
      h('p', { class: 'hint' }, 'Détectées dans vos opérations. Elles n’entrent dans les prévisions qu’après confirmation.'),
      h('ul', { class: 'list' }, r.candidates.map(c => h('li', null,
        h('span', { class: 'grow' }, c.merchant, h('small', null, `${PERIODS[c.period]}, vue ${c.count} fois, dernière le ${day(c.last_on)} · ${c.account}`)),
        h('b', null, money(c.amount, c.currency)),
        button('Confirmer', () => editRecurrence(ctx, { ...c, label: c.merchant, anchor: c.last_on }), { class: 'small primary' }),
        button('Ignorer', () => attempt(async () => { await api('recurrence_ignore', { account_id: c.account_id, merchant: c.merchant }); await ctx.refresh() }), { class: 'small' }))))),
    h('div', { class: 'columns' },
      section('Échéancier', null, t.events.length ? table('Échéances prévues', [['Date'], ['Libellé'], ['Montant', 'num']], t.events.map(e => h('tr', null,
        h('td', { class: 'nowrap' }, day(e.on), e.late && h('small', null, 'en retard')),
        h('td', null, e.label, h('small', null, SOURCES[e.source])), h('td', { class: 'num' }, m(e.amount, { sign: true })))))
        : h('p', { class: 'muted' }, 'Aucune échéance sur cette période.')),
      h('div', { class: 'cards' },
        section('Récurrences', button('Ajouter', () => editRecurrence(ctx), { class: 'small', disabled: !ctx.state.accounts.length }),
          r.confirmed.length ? h('ul', { class: 'list' }, r.confirmed.map(c => h('li', null,
            h('span', { class: 'grow' }, c.label, h('small', null, c.next_on ? `${PERIODS[c.period]}, prochaine le ${day(c.next_on)}` : PERIODS[c.period]),
              c.ended_on && h('span', { class: 'tag' }, `Résiliée le ${day(c.ended_on)}`)),
            h('b', null, money(c.amount, c.currency)),
            button('Modifier', () => editRecurrence(ctx, c), { class: 'small quiet', 'aria-label': `Modifier ${c.label}` }))))
            : h('p', { class: 'muted' }, 'Aucune récurrence confirmée.')),
        section('Réserves', button('Ajouter', () => editReserve(ctx), { class: 'small' }),
          s.items.length ? [h('p', null, 'À mettre de côté chaque mois : ', h('b', null, m(s.monthly))),
            h('ul', { class: 'list' }, s.items.map(x => h('li', null,
              h('span', { class: 'grow' }, x.name, h('small', null, `${m(x.saved)} sur ${m(x.target)}`,
                x.next_due && `, pour le ${day(x.next_due)}`, !x.overdue && Number(x.monthly) > 0 && ` · ${m(x.monthly)} par mois`),
              x.overdue && h('span', { class: 'tag warn' }, 'Échéance passée')),
              button('Modifier', () => editReserve(ctx, x), { class: 'small quiet', 'aria-label': `Modifier ${x.name}` }))))]
            : h('p', { class: 'muted' }, 'Prévoir ici une dépense annuelle ou une épargne de précaution.')))),
  ]
}

const remove = (ctx, what, id, name, close) => button('Supprimer', () => {
  close()
  confirm(`Supprimer « ${name} » ?`, 'Les opérations enregistrées ne changent pas.', 'Supprimer',
    async () => { await api('delete', { what, id }); await ctx.refresh() })
}, { class: 'danger' })

function editRecurrence(ctx, c) {
  const id = c?.id
  const box = dialog({
    title: id ? 'Modifier la récurrence' : c ? 'Confirmer la récurrence' : 'Ajouter une récurrence', action: id ? 'Enregistrer' : 'Confirmer',
    fields: [
      field({ name: 'label', label: 'Libellé', value: c?.label, maxlength: 80, wide: true }),
      field({ name: 'amount', label: 'Montant', type: 'amount', value: c && toInput(c.amount), placeholder: '-9,99' }),
      field({ name: 'period', label: 'Périodicité', type: 'select', options: Object.entries(PERIODS), value: c?.period ?? 'monthly' }),
      field({ name: 'account_id', label: 'Compte', type: 'select', options: ctx.accountOptions(), value: c?.account_id ?? ctx.defaultAccount() }),
      field({ name: 'anchor', label: 'Une échéance connue', type: 'date', value: c?.anchor ?? today() }),
      field({ name: 'category_id', label: 'Catégorie', type: 'select', options: ctx.categoryOptions(id ? undefined : 'Selon les opérations'), value: c?.category_id }),
      field({ name: 'ended_on', label: 'Résiliée à partir du', type: 'date', value: c?.ended_on, hint: 'Aucune échéance prévue dès cette date.' }),
    ],
    extra: id ? [
      !c.ended_on && button('Résilier aujourd’hui', () => attempt(async () => {
        await api('recurrence_end', { id, on: today() })
        box.close()
        await ctx.refresh()
      })),
      remove(ctx, 'recurrence', id, c.label, () => box.close()),
    ] : [],
    submit: async v => {
      await api('recurrence_save', { ...v, id: id ?? null, merchant: c?.merchant ?? null, account_id: Number(v.account_id),
        category_id: v.category_id && Number(v.category_id), label: v.label ?? '', amount: v.amount ?? '', anchor: v.anchor ?? '' })
      await ctx.refresh()
    },
  })
}

function editReserve(ctx, x) {
  const box = dialog({
    title: x ? 'Modifier la réserve' : 'Ajouter une réserve',
    fields: [
      field({ name: 'name', label: 'Nom', value: x?.name, maxlength: 60, wide: true, placeholder: 'Assurance auto' }),
      field({ name: 'target', label: `Montant visé (${x?.currency ?? ctx.currency})`, type: 'amount', value: x && toInput(x.target) }),
      field({ name: 'saved', label: 'Déjà réservé', type: 'amount', value: x && toInput(x.saved) }),
      field({ name: 'due_on', label: 'Échéance', type: 'date', value: x?.due_on, hint: 'Vide : épargne sans dépense prévue.' }),
      field({ name: 'yearly', label: 'Revient chaque année', type: 'checkbox', value: x?.yearly }),
    ],
    extra: x ? [remove(ctx, 'reserve', x.id, x.name, () => box.close())] : [],
    submit: async v => {
      await api('reserve_save', { ...v, id: x?.id ?? null, currency: x?.currency ?? ctx.currency, name: v.name ?? '', target: v.target ?? '', saved: v.saved ?? '' })
      await ctx.refresh()
    },
  })
}
