import { api, button, confirm, dialog, empty, field, h } from '../core.js'
import { day, isNegative, money, plural, toInput } from '../format.js'
import { currencyPicker, head } from '../main.js'

const view = { months: 24, shock: 10 }

export default async function scenarios(ctx) {
  const s = await api('scenarios', { base: ctx.currency, ...view })
  const select = (key, label, options) => h('select', { 'aria-label': label, 'data-key': key, onchange: e => { view[key] = Number(e.target.value); ctx.refresh() } },
    options.map(([v, t]) => h('option', { value: v, selected: v === view[key] }, t)))
  const r = s.realized
  return [
    head('Scénarios', currencyPicker(),
      select('months', 'Horizon', [[12, 'Sur 1 an'], [24, 'Sur 2 ans'], [36, 'Sur 3 ans'], [60, 'Sur 5 ans']]),
      select('shock', 'Variation du change', [[5, 'Change ± 5 %'], [10, 'Change ± 10 %'], [20, 'Change ± 20 %']]),
      button('Ajouter', () => edit(ctx), { class: 'primary' })),
    h('section', { class: 'panel' }, h('header', null, h('h2', null, 'Réalisé'), h('span', { class: 'tag good' }, 'Constaté')),
      r.months ? h('p', null, `Moyenne sur ${plural(r.months, 'mois complet', 'mois complets')} : ${money(r.income, s.base)} d’entrées, ${money(r.expense, s.base)} de dépenses, soit `,
        h('b', null, `${money(r.net, s.base)} par mois`), '.')
        : h('p', { class: 'muted' }, 'Aucun mois complet dans cette devise pour établir une moyenne.')),
    s.items.length ? h('div', { class: 'cards' }, s.items.map(i => card(ctx, s, i)))
      : empty('Aucun scénario', 'Comparer par exemple une carrière publique et une mobilité internationale. Salaire, logement et taux de change sont ceux que vous saisissez.',
        button('Créer un scénario', () => edit(ctx), { class: 'primary' })),
  ]
}

function card(ctx, s, i) {
  const own = v => money(v, i.currency), base = v => money(v, s.base)
  const foreign = i.currency !== s.base, r = i.result
  const fact = (label, value, cls) => [h('dt', { class: cls }, label), h('dd', { class: cls }, value)]
  const optional = (label, v, sign = '') => Number(v) > 0 && fact(label, sign + own(v))
  return h('article', { class: 'panel' },
    h('header', null, h('h2', null, i.name), h('span', { class: 'tag' }, 'Projeté')),
    r.error ? h('p', { class: 'note' }, r.error) : [
      h('div', null, h('p', { class: 'muted' }, `Disponible après ${plural(s.months, 'mois', 'mois')}`),
        h('p', { class: 'big' }, base(r.available_base)),
        foreign && h('p', { class: 'hint' }, own(r.available))),
      foreign && h('p', null, `Change ± ${s.shock} % : de ${base(r.low)} à ${base(r.high)}`),
      isNegative(r.monthly_net) && h('p', { class: 'note' }, 'Les dépenses mensuelles dépassent les revenus.'),
      Number(r.car_saved) > 0 && h('p', null, `Épargne automobile : ${base(r.car_saved_base)}`,
        r.car_month ? `, cible atteinte au mois ${r.car_month}` : Number(i.car_target) > 0 && `, cible de ${own(i.car_target)} non atteinte`),
    ],
    h('dl', { class: 'facts' },
      fact('Salaire net mensuel', own(i.salary)), optional('Autres revenus', i.other_income), optional('Logement', i.housing, '−\u00a0'),
      optional('Vie courante', i.living, '−\u00a0'),
      !r.error && fact('Reste par mois', own(r.monthly_net), 'total'),
      optional('Épargne auto par mois', i.car_monthly), optional('Primes par an', i.bonus_yearly), optional('Installation', i.setup_cost, '−\u00a0'),
      foreign && fact('Taux saisi', i.rate ? `1 ${i.currency} = ${i.rate.replace('.', ',')} ${i.rate_base}` : 'Aucun'),
      foreign && i.rate_on && fact('Date du taux', day(i.rate_on))),
    i.notes && h('p', { class: 'hint' }, i.notes),
    h('div', { class: 'actions' }, button('Modifier les hypothèses', () => edit(ctx, i), { class: 'small' }),
      button('Supprimer', () => confirm(`Supprimer « ${i.name} » ?`, 'Ses hypothèses seront perdues.', 'Supprimer',
        async () => { await api('delete', { what: 'scenario', id: i.id }); await ctx.refresh() }), { class: 'small quiet' })))
}

function edit(ctx, i) {
  const amount = (name, label, hint) => field({ name, label, hint, type: 'amount', value: i && toInput(i[name]) })
  const base = ctx.currency
  dialog({
    title: i ? 'Modifier les hypothèses' : 'Nouveau scénario', intro: 'Montants positifs, dans la devise du scénario.',
    fields: [
      field({ name: 'name', label: 'Nom', value: i?.name, maxlength: 60, placeholder: 'Mobilité internationale' }),
      field({ name: 'currency', label: 'Devise', type: 'select', options: ctx.state.currencies.map(c => [c, c]), value: i?.currency ?? base }),
      amount('salary', 'Salaire net mensuel'), amount('bonus_yearly', 'Primes par an'),
      amount('other_income', 'Autres revenus mensuels'), amount('housing', 'Logement par mois'),
      amount('living', 'Vie courante par mois'), amount('setup_cost', 'Installation', 'Dépense unique.'),
      amount('car_monthly', 'Épargne auto par mois'), amount('car_target', 'Cible automobile', 'Vide : sans plafond.'),
      field({ name: 'rate', label: `Taux vers ${base}`, value: i?.rate_base === base ? i.rate?.replace('.', ',') : null, inputmode: 'decimal',
        hint: `Valeur en ${base} d’une unité de la devise. Inutile en ${base}.` }),
      field({ name: 'rate_on', label: 'Date du taux', type: 'date', value: i?.rate_base === base ? i.rate_on : null }),
      field({ name: 'notes', label: 'Notes', type: 'textarea', value: i?.notes, maxlength: 500, wide: true }),
    ],
    submit: async v => {
      const text = Object.fromEntries(Object.entries(v).map(([k, x]) => [k, x ?? '']))
      await api('scenario_save', { ...text, id: i?.id ?? null, base })
      await ctx.refresh()
    },
  })
}
