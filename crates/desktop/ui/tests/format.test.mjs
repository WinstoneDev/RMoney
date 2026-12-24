import test from 'node:test'
import assert from 'node:assert/strict'
import { addMonths, money, ticks, toInput, today, plural } from '../js/format.js'

const plain = s => s.replace(/[\u00a0\u202f]/g, ' ')

test('montants exacts au-delà de la précision flottante', () => {
  assert.equal(plain(money('90071992547409.93', 'EUR')), '90 071 992 547 409,93 €')
  assert.equal(plain(money('-0.05', 'EUR')), '-0,05 €')
  assert.equal(plain(money('1500', 'JPY')), '1 500 JPY')
  assert.equal(plain(money('12.50', 'EUR', { sign: true })), '+12,50 €')
})
test('valeur de saisie', () => {
  assert.deepEqual(['-12.50', '100.00', '100', '0.00', '0.05', null].map(toInput), ['-12,5', '100', '100', '', '0,05', ''])
})
test('mois et dates', () => {
  assert.equal(addMonths('2026-01', -1), '2025-12')
  assert.equal(addMonths('2026-12', 1), '2027-01')
  assert.equal(today(new Date(2026, 0, 5, 23, 59)), '2026-01-05')
})
test('graduations rondes, zéro inclus', () => {
  assert.deepEqual(ticks(0, 2310), [0, 1000, 2000, 3000])
  assert.ok(ticks(-300, 100).includes(0))
  assert.ok(ticks(0, 0).length >= 2)
})
test('pluriel', () => assert.deepEqual([plural(0, 'mois', 'mois'), plural(1, 'opération'), plural(2, 'opération')], ['0 mois', '1 opération', '2 opérations']))
