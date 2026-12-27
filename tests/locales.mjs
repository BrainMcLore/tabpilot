// Run with Node.js from the repository root.
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const read = (file) => readFileSync('web/' + file, 'utf8')
const locales = JSON.parse(read('locales.json'))
assert.deepEqual(Object.keys(locales).sort(), ['en', 'pt-PT', 'ru', 'uk'])
const keys = Object.keys(locales.en).sort()
for (const [locale, strings] of Object.entries(locales)) {
  assert.deepEqual(Object.keys(strings).sort(), keys, locale)
  for (const key of keys) assert.ok(strings[key].trim(), locale + ' ' + key)
}
for (const page of ['pc.html', 'remote.html']) {
  const html = read(page)
  assert.match(html, /<html lang="en">/)
  for (const [, key] of html.matchAll(/data-(?:i18n|title|aria-label|alt|placeholder)="(\w+)"/g)) {
    assert.ok(locales.en[key], page + ' ' + key)
  }
}
for (const [, key] of read('app.js').matchAll(/tr\('(\w+)'\)/g)) assert.ok(locales.en[key], key)
console.log(keys.length + ' messages in each of four languages')
