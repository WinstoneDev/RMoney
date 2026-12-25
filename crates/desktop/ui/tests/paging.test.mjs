import test from 'node:test'
import assert from 'node:assert/strict'
import { firstRows } from '../js/paging.js'

const source = total => async offset => ({
  count: total, items: Array.from({ length: Math.max(0, Math.min(100, total - offset)) }, (_, i) => offset + i),
})

test('les lignes déjà dépliées sont toutes relues', async () => {
  assert.equal((await firstRows(source(670), 0)).items.length, 100)
  assert.equal((await firstRows(source(670), 300)).items.length, 300)
  const all = await firstRows(source(125), 125)
  assert.deepEqual(all.items, Array.from({ length: 125 }, (_, i) => i))
})

test('la lecture s’arrête quand la liste a raccourci', async () => {
  assert.equal((await firstRows(source(124), 125)).items.length, 124)
  assert.equal((await firstRows(source(0), 300)).items.length, 0)
  let calls = 0
  const stuck = async offset => { calls++; return { count: 500, items: offset ? [] : [1] } }
  assert.equal((await firstRows(stuck, 300)).items.length, 1)
  assert.equal(calls, 2)
})
