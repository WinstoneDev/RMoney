import { api, ApiError, attempt, button, dialog, field, h, section, toast } from '../core.js'
import { head } from '../main.js'
import { message, stopUpdates, updateActions } from '../update.js'

export default async function privacy(ctx) {
  const { mode, settings, dir, min_passphrase: min, currencies } = ctx.state
  const demo = mode === 'demo', vault = mode === 'vault'
  const setting = (key, label, options, hint) => field({ name: key, label, hint, type: 'select', options, value: settings[key], 'data-key': key,
    onchange: e => attempt(async () => {
      await api('setting', { key, value: e.target.value })
      if (key === 'currency') ctx.currency = e.target.value
      if (key === 'updates' && e.target.value === 'off') await stopUpdates()
      await ctx.refresh()
    }) })
  const pass = (name, label, hint) => field({ name, label, type: 'password', hint, wide: true })
  const twice = v => {
    if (v.passphrase !== v.again) throw new ApiError({ code: 'refused', message: 'Les deux phrases diffèrent.' })
  }
  const chosen = hint => [pass('passphrase', 'Phrase secrète', hint), pass('again', 'Répéter la phrase')]
  const done = (r, message) => { if (!r?.cancelled) toast(message) }

  const enable = () => dialog({
    title: 'Chiffrer mes données', action: 'Chiffrer',
    intro: 'La phrase sera demandée à chaque ouverture. Sans elle, personne ne peut récupérer les données, pas même RMoney.',
    fields: chosen(`Au moins ${min} caractères ; plusieurs mots sans lien conviennent bien.`),
    submit: async v => { twice(v); await api('vault_enable', { passphrase: v.passphrase ?? '' }); toast('Données chiffrées.'); await ctx.refresh() },
  })
  const change = () => dialog({
    title: 'Changer la phrase secrète', fields: [pass('current', 'Phrase actuelle'), ...chosen()],
    submit: async v => { twice(v); await api('vault_change', { current: v.current ?? '', passphrase: v.passphrase ?? '' }); toast('Phrase secrète changée.') },
  })
  const disable = () => dialog({
    title: 'Retirer le chiffrement', action: 'Retirer', danger: true, intro: 'Les données redeviendront lisibles par toute personne ayant accès à ce compte Windows ou Linux.',
    fields: [pass('current', 'Phrase actuelle')],
    submit: async v => { await api('vault_disable', { passphrase: v.current ?? '' }); await ctx.refresh() },
  })
  const backup = () => dialog({
    title: 'Sauvegarde chiffrée', action: 'Choisir l’emplacement', intro: 'La sauvegarde a sa propre phrase secrète. La conserver ailleurs que sur cet ordinateur.',
    fields: chosen(`Au moins ${min} caractères.`),
    submit: async v => { twice(v); done(await api('backup', { passphrase: v.passphrase ?? '' }), 'Sauvegarde enregistrée.') },
  })
  const restore = () => dialog({
    title: 'Restaurer une sauvegarde', action: 'Choisir le fichier', danger: true,
    intro: 'Toutes les données actuelles seront remplacées. Leur état actuel est conservé dans le dossier de données.',
    fields: [pass('passphrase', 'Phrase de la sauvegarde')],
    submit: async v => {
      const r = await api('restore', { passphrase: v.passphrase ?? '' })
      done(r, 'Sauvegarde restaurée.')
      if (!r.cancelled) await ctx.refresh()
    },
  })
  const csv = () => attempt(async () => done(await api('export_csv'), 'Export enregistré.'))

  const news = h('div', { class: 'grid one', role: 'status' })
  const redraw = () => {
    const focused = news.contains(document.activeElement)
    news.replaceChildren(h('p', null, message()), h('div', { class: 'actions' }, updateActions()))
    if (focused) news.querySelector('button')?.focus()
  }
  redraw()
  const follow = () => news.isConnected ? redraw() : removeEventListener('maj', follow)
  addEventListener('maj', follow)

  return [
    head('Confidentialité et réglages'),
    h('p', { class: 'note plain' }, 'Vos données restent sur cet ordinateur et aucune mesure d’usage n’est envoyée. La seule connexion possible est la recherche de mises à jour sur GitHub.'),
    h('div', { class: 'cards' },
      section('Verrouillage', h('span', { class: vault ? 'tag good' : 'tag' }, demo ? 'En mémoire' : vault ? 'Chiffré' : 'Non chiffré'),
        h('p', null, demo ? 'La démonstration garde tout en mémoire : rien à protéger.'
          : vault ? 'Les données sont chiffrées sur le disque et se verrouillent avec l’application.'
            : 'Les données sont lisibles sur le disque par toute personne ayant accès à votre session.'),
        vault ? [setting('autolock', 'Verrouiller après', [['0', 'Jamais'], ['5', '5 minutes'], ['10', '10 minutes'], ['30', '30 minutes']], 'Sans action de votre part.'),
          h('div', { class: 'actions' }, button('Changer la phrase', change, { class: 'small' }), button('Retirer le chiffrement', disable, { class: 'small' }))]
          : h('div', { class: 'actions' }, button('Chiffrer mes données', enable, { class: 'primary', disabled: demo }))),
      section('Sauvegarde et export', null,
        h('p', null, 'La sauvegarde contient tout et reste chiffrée. L’export CSV contient les opérations en clair, pour un tableur.'),
        h('div', { class: 'actions' }, button('Sauvegarder', backup, { class: 'primary' }), button('Restaurer', restore), button('Exporter en CSV', csv))),
      section('Préférences', null, h('div', { class: 'grid one' },
        setting('currency', 'Devise principale', currencies.map(c => [c, c])),
        setting('theme', 'Apparence', [['auto', 'Comme le système'], ['light', 'Claire'], ['dark', 'Sombre']]),
        setting('basis', 'Mois du budget', [['booked', 'Date d’opération'], ['value', 'Date de valeur']], 'Date qui rattache une opération à un mois.')),
      h('div', { class: 'actions' }, button('Reproposer les récurrences ignorées', () => attempt(async () => {
        await api('recurrence_restore_ignored')
        toast('Elles réapparaîtront dans les prévisions.')
      }), { class: 'small' }))),
      !demo && section('Mises à jour', null,
        setting('updates', 'Mises à jour automatiques', [['on', 'Activées'], ['off', 'Désactivées']], 'RMoney consulte GitHub au démarrage puis chaque jour. GitHub voit votre adresse IP, comme pour toute visite, mais aucune donnée de RMoney.'),
        settings.updates === 'on' && news),
      !demo && section('Emplacement', null, h('p', { class: 'muted' }, 'Dossier des données :'), h('code', { class: 'path' }, dir))),
  ]
}
