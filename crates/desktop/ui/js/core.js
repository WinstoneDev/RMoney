// Appels au moteur, création d'éléments, dialogues et formulaires.
import { today } from './format.js'

export class ApiError extends Error {
  constructor({ code, message }) {
    super(message)
    this.code = code
  }
}

let onLocked = () => {}
export const whenLocked = f => { onLocked = f }

async function read(response) {
  const body = await response.json()
  if (response.ok) return body
  const error = new ApiError(body)
  if (error.code === 'locked') onLocked()
  throw error
}

export async function api(cmd, args = {}) {
  return read(await fetch('/api', { method: 'POST', body: JSON.stringify({ today: today(), cmd, ...args }) }))
}

/** Commande de la fenêtre, sans passer par les données. */
export const post = async path => read(await fetch(path, { method: 'POST' }))

export async function upload(file) {
  // WebKit ne transmet pas un fichier tel quel à un protocole interne.
  const body = await file.arrayBuffer()
  return read(await fetch('/import', {
    method: 'POST', headers: { 'x-file-name': encodeURIComponent(file.name) }, body,
  }))
}

/**
 * Crée un élément. Les enfants texte passent par des nœuds texte : un libellé
 * bancaire n'est jamais interprété comme du HTML.
 */
export function h(tag, props, ...children) {
  const svg = tag.startsWith('svg:')
  const el = svg
    ? document.createElementNS('http://www.w3.org/2000/svg', tag.slice(4))
    : document.createElement(tag)
  for (const [key, value] of Object.entries(props ?? {})) {
    if (value == null || value === false) continue
    if (key.startsWith('on')) el.addEventListener(key.slice(2), value)
    else if (key === 'vars') for (const [k, v] of Object.entries(value)) el.style.setProperty(k, v)
    else if (key === 'value') el.value = value
    else el.setAttribute(key, value === true ? '' : value)
  }
  el.append(...children.flat(3).filter(c => c != null && c !== false))
  return el
}

let toastTimer
export function toast(message) {
  const box = document.querySelector('#toast')
  box.textContent = message
  box.classList.add('shown')
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => box.classList.remove('shown'), 4500)
}

let serial = 0
const uid = () => `c${++serial}`

/**
 * Champ étiqueté. `type` : text, date, month, amount, password, number, select,
 * checkbox ou textarea.
 */
export function field({ name, label, type = 'text', value, options, hint, wide, ...rest }) {
  const id = uid()
  const hintId = hint ? `${id}-aide` : null
  const common = { id, name, 'aria-describedby': hintId, ...rest }
  let input
  if (type === 'select') {
    input = h('select', common, options.map(([v, text]) =>
      h('option', { value: v ?? '', selected: String(v ?? '') === String(value ?? '') }, text)))
  } else if (type === 'textarea') {
    input = h('textarea', { rows: 2, ...common })
    input.value = value ?? ''
  } else if (type === 'checkbox') {
    input = h('input', { type, checked: !!value, ...common })
    return h('div', { class: 'field check wide' }, input, h('label', { for: id }, label),
      hint && h('p', { id: hintId, class: 'hint' }, hint))
  } else {
    const amount = type === 'amount'
    input = h('input', {
      type: amount ? 'text' : type, inputmode: amount ? 'decimal' : null, autocomplete: 'off',
      // Visible seulement si le moteur n'a pas de sélecteur de date.
      placeholder: type === 'date' ? 'AAAA-MM-JJ' : null, ...common,
    })
    if (value != null) input.value = value
  }
  return h('div', { class: wide ? 'field wide' : 'field' }, h('label', { for: id }, label), input,
    hint && h('p', { id: hintId, class: 'hint' }, hint))
}

/** Valeurs d'un formulaire ; un champ vide devient `null`. */
export function values(form) {
  const out = {}
  for (const el of form.elements) {
    if (!el.name) continue
    out[el.name] = el.type === 'checkbox' ? el.checked : el.value === '' ? null : el.value
  }
  return out
}

/** Exécute une action en affichant l'erreur au bon endroit et sans double envoi. */
export async function attempt(action, { alert, buttons = [] } = {}) {
  if (alert) alert.textContent = ''
  for (const b of buttons) b.disabled = true
  try {
    await action()
    return true
  } catch (e) {
    if (alert) alert.textContent = e.message
    else toast(e.message)
    if (!(e instanceof ApiError)) console.error(e)
    return false
  } finally {
    for (const b of buttons) b.disabled = false
  }
}

/**
 * Dialogue modal avec formulaire. `submit` reçoit les valeurs ; une erreur
 * reste affichée sans fermer. `extra` ajoute des actions secondaires.
 */
export function dialog({ title, intro, fields = [], action = 'Enregistrer', danger, submit, extra = [], onclose }) {
  const titleId = uid()
  const opener = document.activeElement?.dataset?.key
  const alert = h('p', { class: 'error', role: 'alert' })
  const ok = h('button', { class: danger ? 'danger' : 'primary', type: 'submit' }, action)
  const cancel = h('button', { type: 'button', onclick: () => box.close() }, submit ? 'Annuler' : 'Fermer')
  const form = h('form', {
    class: 'grid', novalidate: true,
    onsubmit: async e => {
      e.preventDefault()
      const done = await attempt(() => submit(values(form)), { alert, buttons: [ok] })
      if (done) box.close()
    },
  }, fields, extra.length ? h('div', { class: 'extra wide' }, extra) : null, alert,
  h('div', { class: 'actions wide' }, cancel, submit && ok))
  const box = h('dialog', { 'aria-labelledby': titleId },
    h('h2', { id: titleId }, title), intro && h('div', { class: 'intro' }, intro), form)
  box.addEventListener('close', () => {
    box.remove()
    // La page a pu être reconstruite : retrouver le bouton d'origine.
    if (document.activeElement === document.body) {
      const back = opener && document.querySelector(`main [data-key="${CSS.escape(opener)}"]`)
      ;(back || document.querySelector('main')).focus({ preventScroll: true })
    }
    onclose?.()
  })
  document.body.append(box)
  box.showModal()
  return box
}

export const confirm = (title, intro, action, submit) =>
  dialog({ title, intro, action, danger: true, submit })

export const button = (label, onclick, props = {}) => h('button', { type: 'button', onclick, ...props }, label)

export const empty = (title, text, ...actions) =>
  h('div', { class: 'empty' }, h('h2', null, title), h('p', null, text), h('div', { class: 'actions' }, actions))

export const section = (title, tools, ...body) =>
  h('section', { class: 'panel' }, h('header', null, h('h2', null, title), tools && h('div', { class: 'tools' }, tools)), body)

/** Tableau : `columns` = [titre, classe]. */
export const table = (caption, columns, rows) =>
  h('div', { class: 'scroll', tabindex: 0, role: 'region', 'aria-label': caption },
    h('table', null, h('caption', { class: 'sr' }, caption),
      h('thead', null, h('tr', null, columns.map(([t, c]) => h('th', { scope: 'col', class: c }, t)))),
      h('tbody', null, rows)))
