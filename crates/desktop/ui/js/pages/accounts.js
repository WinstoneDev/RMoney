import { api, button, confirm, dialog, empty, field, h, section, table } from '../core.js'
import { day, isNegative, money, plural, today, toInput } from '../format.js'
import { head } from '../main.js'
import { editCategory } from './budget.js'

export default async function accounts(ctx) {
  const rules = await api('rules')
  const list = ctx.state.accounts
  return [
    head('Comptes', button('Ajouter un compte', () => editAccount(ctx), { class: 'primary' })),
    list.length ? h('div', { class: 'cards' }, list.map(a => card(ctx, a)))
      : empty('Aucun compte', 'Un compte porte une devise et un solde de départ.'),
    h('div', { class: 'cards' },
      section('Catégories', button('Ajouter', () => editCategory(ctx), { class: 'small' }), h('ul', { class: 'list' }, ctx.state.categories.map(c => h('li', null,
        h('span', { class: 'grow' }, c.name, c.kind !== 'expense' && h('small', null, c.kind === 'income' ? 'Entrée' : 'Hors budget')),
        button('Modifier', () => editCategory(ctx, c), { class: 'small quiet', 'aria-label': `Modifier ${c.name}` }),
        button('Supprimer', () => confirm(`Supprimer « ${c.name} » ?`, 'Ses opérations deviendront sans catégorie ; ses règles et enveloppes seront supprimées.', 'Supprimer',
          async () => { await api('delete', { what: 'category', id: c.id }); await ctx.refresh() }), { class: 'small quiet', 'aria-label': `Supprimer ${c.name}` }))))),
      section('Règles de classement', button('Ajouter', () => addRule(ctx), { class: 'small' }), rules.length ? h('ul', { class: 'list' }, rules.map(r => h('li', null,
        h('span', { class: 'grow' }, r.pattern, h('small', null, r.category)),
        button('Supprimer', () => confirm(`Supprimer la règle « ${r.pattern} » ?`, 'Les opérations déjà classées le restent.', 'Supprimer',
          async () => { await api('delete', { what: 'rule', id: r.id }); await ctx.refresh() }), { class: 'small quiet', 'aria-label': `Supprimer la règle ${r.pattern}` }))))
        : h('p', { class: 'muted' }, 'Une règle classe les opérations dont le libellé contient un mot donné.'))),
  ]
}

function card(ctx, a) {
  const m = v => money(v, a.currency)
  const [last] = a.statements
  return h('article', { class: 'panel' },
    h('header', null, h('h2', null, a.name), h('span', { class: 'tag' }, a.currency)),
    h('div', null, h('p', { class: 'big' }, m(a.balance)),
      h('p', { class: 'hint' }, `${plural(a.count, 'opération')} · ${m(a.opening)} au ${day(a.opening_on)}`)),
    last ? h('p', null, h('span', { class: last.balanced ? 'tag good' : 'tag bad' }, last.balanced ? 'Rapproché' : `Écart de ${m(last.gap)}`),
      ` avec la banque au ${day(last.on)}`)
      : h('p', { class: 'muted' }, 'Aucun solde bancaire saisi.'),
    h('div', { class: 'actions' },
      button('Rapprocher', () => reconcile(ctx, a), { class: 'small' }),
      button('Modifier', () => editAccount(ctx, a), { class: 'small', 'aria-label': `Modifier ${a.name}` })))
}

function reconcile(ctx, a) {
  const m = v => money(v, a.currency)
  dialog({
    title: `Rapprocher ${a.name}`, intro: 'Saisir le solde indiqué par la banque en fin de journée. L’écart se recalcule si une opération change.',
    fields: [
      field({ name: 'on', label: 'Date du solde', type: 'date', value: today() }),
      field({ name: 'balance', label: 'Solde bancaire', type: 'amount' }),
      a.statements.length > 0 && h('div', { class: 'wide' }, table('Soldes saisis', [['Date'], ['Banque', 'num'], ['RMoney', 'num'], ['Écart', 'num']],
        a.statements.map(s => h('tr', null, h('td', null, day(s.on)), h('td', { class: 'num' }, m(s.balance)), h('td', { class: 'num' }, m(s.computed)),
          h('td', { class: 'num' }, s.balanced ? 'aucun' : m(s.gap)))))),
      a.statements.some(s => !s.balanced) && h('p', { class: 'hint wide' },
        'Écart positif : une entrée manque ou une dépense est en trop. Écart négatif : une dépense manque ou une entrée est en trop.'),
    ].filter(Boolean),
    submit: async v => {
      await api('statement_save', { account_id: a.id, on: v.on ?? '', balance: v.balance ?? '' })
      await ctx.refresh()
    },
  })
}

export function editAccount(ctx, a) {
  const box = dialog({
    title: a ? 'Modifier le compte' : 'Nouveau compte',
    fields: [
      field({ name: 'name', label: 'Nom', value: a?.name, maxlength: 60, placeholder: 'Compte courant' }),
      field({ name: 'currency', label: 'Devise', type: 'select', options: ctx.state.currencies.map(c => [c, c]), value: a?.currency ?? ctx.currency }),
      field({ name: 'opening_on', label: 'Suivi à partir du', type: 'date', value: a?.opening_on ?? `${today().slice(0, 4)}-01-01` }),
      field({ name: 'opening', label: 'Solde ce matin-là', type: 'amount', value: a && (isNegative(a.opening) || Number(a.opening) ? toInput(a.opening) : '0'),
        hint: 'Les opérations antérieures à cette date n’y sont pas ajoutées.' }),
    ],
    extra: a ? [button('Supprimer', () => {
      box.close()
      confirm(`Supprimer « ${a.name} » ?`, 'Possible seulement si le compte ne contient aucune opération.', 'Supprimer',
        async () => { await api('account_delete', { id: a.id }); await ctx.refresh() })
    }, { class: 'danger' })] : [],
    submit: async v => {
      await api('account_save', { ...v, id: a?.id ?? null, name: v.name ?? '', opening: v.opening ?? '', opening_on: v.opening_on ?? '' })
      await ctx.refresh()
    },
  })
}

function addRule(ctx) {
  dialog({
    title: 'Nouvelle règle',
    fields: [
      field({ name: 'pattern', label: 'Le libellé contient', hint: 'Sans tenir compte des accents ni des majuscules.' }),
      field({ name: 'category_id', label: 'Catégorie', type: 'select', options: ctx.state.categories.map(c => [c.id, c.name]) }),
    ],
    submit: async v => {
      await api('rule_save', { pattern: v.pattern ?? '', category_id: Number(v.category_id) })
      await ctx.refresh()
    },
  })
}
