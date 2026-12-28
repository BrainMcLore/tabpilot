// Run from the project root after building release. Requires Node 22+ and target/test.webm (see README).
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import { readFileSync, mkdtempSync } from 'node:fs'
import { createServer } from 'node:http'
import { resolve } from 'node:path'
import { setTimeout as wait } from 'node:timers/promises'

const movie = readFileSync('target/test.webm')
const server = createServer((req, res) => {
  if (req.url === '/movie.webm') {
    const start = Number(req.headers.range?.match(/bytes=(\d+)/)?.[1] || 0)
    res.writeHead(206, {
      'content-type': 'video/webm',
      'accept-ranges': 'bytes',
      'content-length': movie.length - start,
      'content-range': 'bytes ' + start + '-' + (movie.length - 1) + '/' + movie.length,
    })
    return res.end(movie.subarray(start))
  }
  res.setHeader('content-type', 'text/html; charset=utf-8')
  if (req.url.startsWith('/menu?')) return res.end(readFileSync('tests/quality.html'))
  if (req.url === '/shell')
    return res.end(
      '<iframe src="http://localhost:' +
        server.address().port +
        '/menu?shell"></iframe><script>window.onmessage=e=>document.title=e.data</script>',
    )
  if (req.url === '/frame')
    return res.end(
      '<select aria-label="Quality" onchange="document.querySelector(\x27video\x27).volume=0.6"><option>Auto</option><option>720p</option><option>1080p</option></select><video controls width="480" src="/movie.webm"></video><button onclick="this.remove()">Skip ad</button><button onclick="this.remove()">Пропустити рекламу</button><button onclick="this.remove()">Ignorar anúncio</button><button onclick="this.remove()">Пропустить рекламу</button>',
    )
  res.end(
    '<title>Evening screening</title><body style="margin:0"><button style="width:100%;height:100px" onclick="document.title=123">Click</button><div><button data-voice="en" aria-pressed="true">Original</button><button data-voice="uk" onclick="document.title=this.textContent">Українська</button></div><iframe allowfullscreen width="800" height="420" src="http://localhost:' +
      server.address().port +
      '/frame"></iframe>',
  )
})
server.listen(0, '127.0.0.1')
await once(server, 'listening')
const env = {
  ...process.env,
  TABPILOT_PORT: '18787',
  TABPILOT_IP: '127.0.0.1',
  TABPILOT_NO_OPEN: '1',
  TABPILOT_NO_UPDATE: '1',
  TABPILOT_HEADLESS: '1',
  TABPILOT_DATA: mkdtempSync(resolve('target/test-')),
}
const child = spawn('target/release/tabpilot.exe', [], { env, stdio: ['ignore', 'pipe', 'inherit'] })
const base = 'http://127.0.0.1:18787'
async function post(route, body, key, status = 200) {
  const res = await fetch(base + '/' + route, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + key },
    body: JSON.stringify(body),
  })
  assert.equal(res.status, status)
  if (status === 200) return res.json()
}
const adminKey = (await once(child.stdout, 'data'))[0].toString().match(/#([a-f0-9]+)/)[1]
const admin = (action, browser) => post('admin', { action, browser }, adminKey)
try {
  const prefs = await admin('status')
  const { key } = await post('pair', { pin: prefs.pin })
  assert.equal(key, prefs.key)
  await post('control', { action: 'state' }, 'oops', 401)
  const run = async (action, data = {}) => {
    const r = (await post('control', { action, ...data }, key)).data
    assert.ok(!r.error, r.error)
    return r
  }
  for (const name of prefs.prefs.available) {
    console.log('Testing', name)
    await admin('select', name)
    await run('open', { url: 'http://127.0.0.1:' + server.address().port })
    let state
    for (let i = 0; i < 20; i++) {
      await wait(300)
      state = await run('state')
      if (state.media?.duration > 110) break
    }
    console.log(state)
    assert.ok(state.media.duration > 110)
    const tracks = (kind, key) => run('tracks', { id: state.active, kind, key })
    const quality = (await tracks('quality')).items
    assert.deepEqual(
      quality.map((o) => o.label),
      ['Auto', '720p', '1080p'],
    )
    assert.ok(quality[0].selected)
    await tracks('quality', quality[2].key)
    assert.ok((await tracks('quality')).items[2].selected)
    assert.equal((await run('state')).media.volume, 0.6)
    const audio = (await tracks('audio')).items
    assert.deepEqual(
      audio.map((o) => o.label),
      ['Original', 'Українська'],
    )
    await tracks('audio', audio[1].key)
    assert.equal((await run('state')).tabs[0].title, 'Українська')
    const stale = await post(
      'control',
      { action: 'tracks', id: state.active, kind: 'audio', key: 'stale' },
      key,
    )
    assert.equal(stale.data.error, 'tracksChanged')
    assert.equal(state.media.skip, true)
    for (let i = 0; i < 4; i++) {
      assert.equal((await run('state')).media.skip, true)
      await run('skip')
    }
    assert.equal((await run('state')).media.skip, false)
    await run('toggle')
    await wait(600)
    assert.equal((await run('state')).media.paused, false)
    await run('toggle')
    await run('seek', { value: 10 })
    assert.ok((await run('state')).media.time >= 10)
    await run('volume', { value: 0.35 })
    await run('mute')
    await run('speed', { value: 1.5 })
    const media = (await run('state')).media
    assert.equal(media.volume, 0.35)
    assert.equal(media.muted, true)
    assert.equal(media.rate, 1.5)
    assert.ok((await run('screen')).image.startsWith('/9j/'))
    await run('click', { id: state.active, x: 0.5, y: 0.03 })
    assert.equal((await run('state')).tabs[0].title, '123')
    await run('fullscreen')
    await wait(400)
    assert.ok((await run('state')).media.full)
    await run('fullscreen')
    await wait(300)
    assert.equal((await run('state')).media.full, false)
    for (const mode of ['nested', 'opened', 'shadow', 'direct', 'shell', 'hover', 'dub']) {
      const path = mode === 'shell' ? '/shell' : '/menu?' + mode
      await run('open', { url: 'http://127.0.0.1:' + server.address().port + path })
      await wait(350)
      if (mode === 'dub') {
        assert.equal((await tracks('quality')).items[0].label, '720p')
        const dub = (await tracks('audio')).items.find((item) => item.label === 'Дубляж')
        await tracks('audio', dub.key)
      }
      const list = (await tracks('quality')).items
      const labels = ['1080p Ultra', '1080p', '720p', '480p', '360p']
      if (mode === 'direct') labels.unshift('Авто')
      assert.deepEqual(
        list.map((i) => i.label),
        labels,
        mode,
      )
      assert.deepEqual(
        list.filter((i) => i.selected).map((i) => i.label),
        ['480p'],
        mode,
      )
      await tracks('quality', list.find((i) => i.label === '1080p Ultra').key)
      await wait(150)
      assert.equal((await run('state')).tabs[0].title, '1080p Ultra', mode)
      const checked = (await tracks('quality')).items.filter((i) => i.selected)
      assert.deepEqual(
        checked.map((i) => i.label),
        ['1080p Ultra'],
        mode,
      )
      console.log('Quality menu OK', mode)
    }
  }
  await admin('reset')
  await post('control', { action: 'state' }, key, 401)
  console.log('OK')
} finally {
  server.close()
  await admin('stop').catch(() => child.kill())
}
