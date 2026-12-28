'use strict'
const $ = (id) => document.getElementById(id)
const pc = !!$('desktop')
const store = pc ? 'tabpilot-pc' : 'tabpilot-phone'
const languageKey = store + '-language'
const savedLanguage = localStorage.getItem(languageKey)
let language = Object.hasOwn(locales, savedLanguage) ? savedLanguage : 'en'
function tr(id) {
  return Object.hasOwn(locales.en, id) ? locales[language][id] : locales[language].failed
}
function translate() {
  document.documentElement.lang = language
  $('language').value = language
  $('langCode').textContent = language.split('-')[0].toUpperCase()
  for (const el of document.querySelectorAll('[data-i18n]')) el.textContent = tr(el.dataset.i18n)
  for (const attr of ['aria-label', 'title', 'alt', 'placeholder']) {
    for (const el of document.querySelectorAll('[data-' + attr + ']')) {
      el.setAttribute(attr, tr(el.getAttribute('data-' + attr)))
    }
  }
  $('toast').hidden = true
}
$('language').onchange = () => {
  language = $('language').value
  localStorage.setItem(languageKey, language)
  translate()
  document.dispatchEvent(new Event('localechange'))
}
translate()
let key = location.hash.slice(1) || sessionStorage.getItem(store)
if (location.hash) history.replaceState(null, '', location.pathname)
if (key) sessionStorage.setItem(store, key)
function icon(el, name) {
  const box = el.matches('i') ? el : el.querySelector('i')
  if (box.firstChild && box.dataset.icon === name) return
  box.dataset.icon = name
  box.innerHTML = '<svg aria-hidden="true"><use href="/icons.svg#' + name + '"></use></svg>'
}
document.querySelectorAll('i[data-icon]').forEach((i) => icon(i, i.dataset.icon))
let toastTimer
function toast(text) {
  $('toast').textContent = text
  $('toast').hidden = false
  clearTimeout(toastTimer)
  toastTimer = setTimeout(() => ($('toast').hidden = true), 3600)
}
async function post(route, body) {
  const res = await fetch('/' + route, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json', Authorization: 'Bearer ' + (key || '') },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(20000),
  })
  if (res.status === 429) throw Error(tr('rateLimit'))
  if (res.status === 401) {
    if (route === 'pair') throw Error(tr('invalidCode'))
    if (!pc) logout()
    throw Error(pc ? tr('newLink') : tr('newCode'))
  }
  if (!res.ok) throw Error(tr('failed'))
  return res.json()
}
const message = (e) => (e instanceof TypeError || e.name === 'TimeoutError' ? tr('network') : e.message)
function desktop() {
  let prev,
    stopped = false,
    restarting = false,
    seq = 0
  function showUpdate(d) {
    $('version').textContent = d.version
    const ready = d.update.state === 'ready'
    const failed = d.update.state === 'failed'
    $('updateBar').hidden = !ready && !failed
    $('restart').hidden = !ready
    $('retry').hidden = !failed
    $('updateText').textContent = ready
      ? tr('updateReady').replace('{version}', d.update.version)
      : tr('updateFailed')
  }
  async function update(action = 'status', browser) {
    if (stopped) return
    const id = ++seq
    try {
      const d = await post('admin', { action, browser })
      if (id !== seq || stopped) return
      $('desktop').hidden = false
      $('notice').hidden = true
      showUpdate(d)
      document.body.classList.toggle('ready', d.online)
      $('connection').lastElementChild.textContent = d.online ? tr('online') : tr('waiting')
      $('browser').value = d.prefs.selected
      for (const o of $('browser').options) {
        o.disabled = !d.prefs.available.includes(o.value)
        o.title = o.disabled ? tr('missing') : ''
      }
      if (prev !== d.key) {
        $('qr').src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(d.qr)
        $('address').firstElementChild.textContent = d.base
        $('code').textContent = d.pin.slice(0, 3) + ' ' + d.pin.slice(3)
        $('localRemote').href = '/#' + d.key
        prev = d.key
      }
    } catch (e) {
      if (!stopped) {
        $('desktop').hidden = true
        $('notice').hidden = false
        $('notice').textContent = message(e)
      }
    }
  }
  $('address').onclick = async () => {
    try {
      await navigator.clipboard.writeText($('address').firstElementChild.textContent)
      toast(tr('copied'))
    } catch {
      toast(tr('manualCopy'))
    }
  }
  $('browser').onchange = () => {
    if (confirm(tr('switchPrompt'))) update('select', $('browser').value)
    else update()
  }
  $('reset').onclick = () => {
    if (confirm(tr('resetPrompt'))) update('reset')
  }
  $('retry').onclick = () => update('checkUpdate')
  $('restart').onclick = () => finish(true)
  $('stop').onclick = () => finish(false)
  async function finish(restart) {
    if (stopped || !confirm(restart ? tr('restartPrompt') : tr('stopPrompt'))) return
    restarting = restart
    stopped = true
    try {
      await post('admin', { action: restart ? 'restart' : 'stop' })
      $('notice').textContent = restart ? tr('restarting') : tr('stopped')
      $('updateBar').hidden = true
      $('notice').hidden = false
      $('desktop').hidden = true
      document.querySelector('footer').hidden = true
      $('stop').hidden = true
    } catch (e) {
      stopped = false
      toast(message(e))
    }
  }
  document.addEventListener('localechange', () => {
    if (stopped) $('notice').textContent = restarting ? tr('restarting') : tr('stopped')
    else update()
  })
  update()
  setInterval(() => {
    if (!document.hidden) update()
  }, 3000)
}
function logout() {
  sessionStorage.removeItem(store)
  key = null
  $('remote').hidden = $('leave').hidden = true
  $('login').hidden = false
  $('screen').hidden = true
  $('screen').removeAttribute('src')
  $('choices').close()
  $('pin').value = ''
}
function time(t) {
  const s = Math.floor(t || 0),
    m = Math.floor(s / 60)
  const pad = (n) => String(n).padStart(2, '0')
  return (m >= 60 ? Math.floor(m / 60) + ':' + pad(m % 60) : m) + ':' + pad(s % 60)
}
function remote() {
  let polling = false,
    busy = 0,
    active,
    version = 0,
    drag = '',
    snapshot = false,
    tabKey = ''
  const ticks = Array.from({ length: 61 }, () => $('ticks').appendChild(document.createElement('b')))
  function progress(pos, duration) {
    ticks.forEach((b, i) => b.classList.toggle('on', duration > 0 && i <= (60 * pos) / duration))
    $('time').textContent = time(pos)
    $('duration').textContent = time(duration)
  }
  function show() {
    $('login').hidden = true
    $('remote').hidden = $('leave').hidden = false
    poll()
  }
  async function run(action, fields = {}) {
    const current = key
    const { browser, data } = await post('control', { action, ...fields })
    if (current !== key) throw Error(tr('ended'))
    $('connected').textContent = browser
    $('leave').classList.remove('off')
    if (data.error) throw Error(tr(data.error))
    return data
  }
  let lastState
  function render(d) {
    lastState = d
    if (active !== d.active) {
      $('choices').close()
      zoom(false)
      active = d.active
      $('screen').hidden = true
      $('tabs').hidden = true
    }
    const tabs = d.tabs || [],
      current = tabs.find((t) => t.id === active)
    $('host').textContent = current?.host || tr('pcTab')
    $('title').textContent = current?.title || (active ? tr('loading') : tr('idle'))
    $('tabsBtn').disabled = !active
    const next = JSON.stringify([language, active, tabs])
    if (next !== tabKey) {
      tabKey = next
      $('tabs').replaceChildren()
      for (const t of tabs) {
        const btn = document.createElement('button')
        btn.textContent = t.title || t.host || tr('blank')
        if (t.id === active) btn.className = 'selected'
        btn.onclick = () => {
          $('tabs').hidden = true
          send('tab', { id: t.id })
        }
        $('tabs').append(btn)
      }
      const close = document.createElement('button')
      close.textContent = tr('close')
      close.onclick = () => {
        if (confirm(tr('closePrompt'))) send('closeTab')
      }
      $('tabs').append(close)
    }
    const m = d.media || {},
      playing = m.paused === false
    icon($('play'), playing ? 'pause' : 'play')
    $('play').ariaLabel = playing ? tr('pause') : tr('play')
    $('full').ariaLabel = tr(m.full ? 'exitFull' : 'full')
    $('fullLabel').textContent = tr(m.full ? 'exitFull' : 'full')
    $('mute').ariaLabel = tr(m.muted ? 'unmute' : 'mute')
    icon($('full'), m.full ? 'minimize' : 'maximize')
    icon($('mute'), m.muted || m.volume === 0 ? 'volume-x' : 'volume-2')
    $('skip').classList.toggle('ready', !!m.skip)
    if (drag !== 'position') {
      $('position').max = m.duration || 1
      $('position').value = m.time || 0
      $('position').disabled = !m.duration
      progress(m.time || 0, m.duration || 0)
    }
    if (drag !== 'volume') {
      $('volume').value = Math.round((m.volume ?? 1) * 100)
      $('vol').textContent = m.muted ? '0%' : $('volume').value + '%'
    }
    if (document.activeElement !== $('speed')) $('speed').value = (m.rate || 1) + '×'
  }
  async function capture() {
    if (snapshot || !active || $('preview').hidden || document.hidden) return
    snapshot = true
    try {
      const data = await run('screen')
      if (active === data.id && data.image) {
        $('screen').src = 'data:image/jpeg;base64,' + data.image
        $('screen').hidden = false
      }
    } catch (e) {
      if ($('screen').hidden && key) toast(message(e))
    } finally {
      snapshot = false
    }
  }
  async function poll() {
    if (!key || document.hidden || polling || busy) return
    polling = true
    const stamp = version
    try {
      const d = await run('state')
      if (stamp === version) {
        render(d)
        capture()
      }
    } catch (e) {
      if (key) {
        $('connected').textContent = tr('offline')
        $('leave').classList.add('off')
      } else toast(message(e))
    } finally {
      polling = false
    }
  }
  async function send(action, fields = {}) {
    if (!active && action !== 'open') {
      toast(tr('openFirst'))
      $('url').focus()
      return false
    }
    busy++
    version++
    try {
      await run(action, fields)
      if (action === 'skip') toast(tr('skipped'))
      return true
    } catch (e) {
      toast(message(e))
      return false
    } finally {
      busy--
      setTimeout(poll, 160)
    }
  }
  $('pair').onsubmit = async (e) => {
    e.preventDefault()
    try {
      key = (await post('pair', { pin: $('pin').value })).key
      sessionStorage.setItem(store, key)
      show()
    } catch (e) {
      toast(message(e))
    }
  }
  $('leave').onclick = () => {
    if (confirm(tr('disconnectPrompt'))) {
      logout()
      location.reload()
    }
  }
  $('open').onsubmit = async (e) => {
    e.preventDefault()
    const btn = $('open').querySelector('button')
    btn.disabled = true
    btn.textContent = tr('loading')
    $('url').blur()
    if (await send('open', { url: $('url').value })) {
      $('url').value = ''
      toast(tr('sent'))
    }
    btn.disabled = false
    btn.textContent = tr('open')
  }
  $('type').onsubmit = async (e) => {
    e.preventDefault()
    if (await send('type', { text: $('text').value })) $('text').value = ''
  }
  $('tabsBtn').onclick = () => {
    $('tabs').hidden = !$('tabs').hidden
  }
  const choices = $('choices')
  let requestNo = 0
  choices.onclose = () => {
    requestNo++
  }
  $('dismiss').onclick = () => choices.close()
  $('showPreview').onclick = () => {
    choices.close()
    if ($('preview').hidden) $('view').click()
    $('view').scrollIntoView({ block: 'start' })
  }
  async function choose(kind) {
    if (!active) return toast(tr('openFirst'))
    const request = ++requestNo
    const id = active
    $('choicesTitle').textContent = tr(kind)
    const list = $('options')
    list.textContent = tr('loading')
    choices.showModal()
    try {
      const { items } = await run('tracks', { id, kind })
      if (request !== requestNo || !choices.open) return
      list.replaceChildren()
      if (!items?.length) {
        list.textContent = tr(kind === 'quality' ? 'noQuality' : 'noAudio')
        return
      }
      for (const item of items) {
        const button = document.createElement('button')
        button.textContent = item.label
        button.setAttribute('aria-pressed', String(item.selected))
        if (item.selected) {
          const mark = document.createElement('i')
          icon(mark, 'check')
          button.append(mark)
        }
        button.onclick = async () => {
          choices.close()
          await send('tracks', { id, kind, key: item.key })
        }
        list.append(button)
      }
    } catch (e) {
      if (request === requestNo) list.textContent = message(e)
    }
  }
  $('quality').onclick = () => choose('quality')
  $('readQuality').onclick = () => choose('quality')
  $('audio').onclick = () => choose('audio')
  function zoom(enabled) {
    const viewport = $('viewport')
    viewport.classList.toggle('zoomed', enabled)
    $('zoom').setAttribute('aria-pressed', String(enabled))
    const label = enabled ? 'zoomOut' : 'zoom'
    $('zoomLabel').dataset.i18n = label
    $('zoomLabel').textContent = tr(label)
    icon($('zoom'), enabled ? 'shrink' : 'expand')
    viewport.scrollLeft = (viewport.scrollWidth - viewport.clientWidth) / 2
    viewport.scrollTop = (viewport.scrollHeight - viewport.clientHeight) / 2
  }
  $('zoom').onclick = () => zoom(!$('viewport').classList.contains('zoomed'))
  $('view').onclick = () => {
    if (!active) {
      toast(tr('openPreview'))
      return
    }
    const open = $('preview').hidden
    $('preview').hidden = !open
    $('view').setAttribute('aria-expanded', String(open))
    if (open) capture()
    else {
      $('screen').hidden = true
      zoom(false)
    }
  }
  $('screen').onclick = (e) => {
    const b = $('screen').getBoundingClientRect()
    send('click', { id: active, x: (e.clientX - b.left) / b.width, y: (e.clientY - b.top) / b.height })
  }
  for (const el of document.querySelectorAll('[data-cmd]')) {
    el.onclick = () => send(el.dataset.cmd, el.dataset.value ? { value: Number(el.dataset.value) } : {})
  }
  for (const id of ['position', 'volume']) {
    const el = $(id)
    el.oninput = () => {
      drag = id
      if (id === 'position') progress(Number(el.value), Number(el.max))
      else $('vol').textContent = el.value + '%'
    }
    el.onchange = async () => {
      await send(id, { value: Number(el.value) / (id === 'volume' ? 100 : 1) })
      drag = ''
    }
    el.onpointercancel = () => {
      drag = ''
    }
  }
  $('speed').onchange = () => send('speed', { value: parseFloat($('speed').value) })
  document.addEventListener('localechange', () => {
    if (lastState) render(lastState)
    if ($('leave').classList.contains('off')) $('connected').textContent = tr('offline')
  })
  document.addEventListener('visibilitychange', poll)
  if (key) show()
  else logout()
  setInterval(poll, 1800)
}
if (pc) desktop()
else remote()
