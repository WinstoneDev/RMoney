// Autocontrôle lancé par `rmoney-desktop --check`, sur des données fictives.
import { api, upload } from './core.js'
import { today } from './format.js'

const wait = ms => new Promise(done => setTimeout(done, ms))

async function until(what, test) {
  for (let i = 0; i < 200; i++) {
    if (test()) return
    await wait(50)
  }
  throw new Error(what)
}

async function run() {
  const main = document.querySelector('main')
  const ready = () => !main.hasAttribute('aria-busy') && main.querySelector('h1')
  await until('accueil', ready)
  for (const link of [...document.querySelectorAll('nav a')]) {
    const page = link.getAttribute('href')
    location.hash = page
    await until(`page ${page}`, () => ready()
      && document.querySelector('nav a[aria-current]')?.getAttribute('href') === page)
  }
  // Un vrai fichier traverse la vue web : c'est là que les moteurs diffèrent.
  const text = `Date;Libellé;Montant\n${today()};Contrôle é;-12,34\n`
  const info = await upload(new File([text], 'contrôle é.csv'))
  const { accounts } = await api('state')
  await api('import_commit', { account_id: accounts[0].id, config: info.config })
  const [last] = (await api('imports')).filter(i => i.file_name === 'contrôle é.csv')
  if (last?.count !== 1) throw new Error('import')
}

const report = body => fetch('/check', { method: 'POST', body })
run().then(() => report('ok'), e => report(`échec : ${e.message}`))
