// Mises à jour : vérification au démarrage puis chaque jour, installation à la
// fermeture ou tout de suite à la demande.
import { attempt, button, h, post, toast } from './core.js'

const DAY = 24 * 60 * 60_000
export const update = { state: 'idle', version: '' }
let timer
let changed = () => {}

async function look(path) {
  Object.assign(update, await post(`/update/${path}`))
  changed()
}

/** Lance la surveillance une seule fois. Hors ligne, on réessaiera sans rien dire. */
export function watchUpdates(onchange) {
  if (timer) return
  changed = onchange
  const quietly = () => look('check').catch(() => {})
  timer = setInterval(quietly, DAY)
  quietly()
}

export async function stopUpdates() {
  clearInterval(timer)
  timer = null
  Object.assign(update, { state: 'idle', version: '' })
  await post('/update/cancel')
}

export const checkNow = (path = 'check') => attempt(async () => {
  await look(path)
  toast(message())
})

const restart = () => attempt(() => post('/update/restart'))

export function message() {
  switch (update.state) {
    case 'current': return 'RMoney est à jour.'
    case 'ready': return `La version ${update.version} est prête. Elle s’installera à la fermeture de RMoney.`
    case 'failed': return `La version ${update.version} n’a pas pu s’installer. Réessayer, ou la télécharger sur github.com/WinstoneDev/RMoney/releases.`
    case 'unavailable': return 'Cette copie n’a pas été posée par un installateur : elle ne se met pas à jour seule.'
    default: return 'Pas encore vérifié.'
  }
}

/** Actions possibles dans l'état présent. */
export function updateActions() {
  if (update.state === 'ready') return [button('Redémarrer maintenant', restart, { class: 'primary small', 'data-key': 'maj' })]
  if (update.state === 'unavailable') return []
  const retry = update.state === 'failed'
  return [button(retry ? 'Réessayer' : 'Vérifier maintenant', e => {
    e.target.disabled = true
    return checkNow(retry ? 'retry' : 'check').finally(() => { e.target.disabled = false })
  }, { class: 'small', 'data-key': 'maj' })]
}

/** Rappel discret dans le menu, seulement s'il y a quelque chose à faire. */
export function updateNotice() {
  if (update.state === 'ready') {
    return [h('span', { class: 'tag good' }, `Version ${update.version} prête`),
      button('Redémarrer', restart, { class: 'small', title: message() })]
  }
  if (update.state === 'failed') return [h('a', { href: '#confidentialite' }, 'Mise à jour en échec')]
  return []
}
