// Runs in the player or its hosting page, only when the user requests a list
// or picks an item. Never pass URLs, code or CSS selectors from the phone.
async function tracks(video, all, visible, { kind, key }, qualityMenu) {
  const audio = kind === 'audio'
  const context = String(performance.timeOrigin) + '/' + kind + '/'
  if (key && !key.startsWith(context)) return { items: [] }
  const clean = (text) =>
    String(text ?? '')
      .trim()
      .replace(/\s+/g, ' ')
      .slice(0, 100)
  const language = (item) => clean(item.label || item.name || item.language || item.lang)
  const resolution = (item) => clean(item.label || (item.height ? item.height + 'p' : item.name))
  const marker = audio
    ? /\baudio\b|audio.?track|audio.?lang|soundtrack|dubbing|dubbed|voice|translator|translation|озвуч|перевод|переклад|дубляж|аудіо|аудио|звуков|áudio|dobragem|dublagem/i
    : /quality|resolution|качеств|якість|якості|разрешени|роздільн|qualidade|resolução/i
  const qualityLabel =
    /^(?:\d{3,4}\s*[pi](?:\s*(?:hd|fhd|uhd|4k|60))?|144|240|360|480|540|720|1080|1440|2160|4320|auto|авто|automático|[248]k|hd|sd|full hd)$/i
  const chosen = (el) =>
    el.matches(
      ':checked,.selected,.active,.is-active,.is-selected,[aria-current="true"],[aria-checked="true"],[aria-selected="true"],[aria-pressed="true"],[data-selected="true"]',
    )
  const description = (el) =>
    [el.id, el.className, el.name, el.getAttribute('aria-label'), el.title, el.labels?.[0]?.textContent]
      .join(' ')
      .trim()
  const items = []
  const actions = new Map()
  function add(source, index, text, selected, apply) {
    const label = clean(text)
    if (!label || items.length >= 64) return
    const id = context + JSON.stringify([source, index, label])
    items.push({ key: id, label, selected: !!selected })
    actions.set(id, apply)
  }
  function api() {
    if (!video) return
    for (const player of new Set([window.player, window.cdnplayer, window.playerjs])) {
      if (typeof player?.api !== 'function') continue
      const owner = document.getElementById(player.api('id'))
      if (owner?.contains(video)) {
        const command = audio ? 'audiotrack' : 'quality'
        const list = player.api(audio ? 'audiotracks' : 'qualities')
        const current = player.api(command)
        const options = typeof list === 'string' ? list.split(',') : list
        if (Array.isArray(options)) {
          options.forEach((item, i) => {
            const label = typeof item === 'object' ? language(item) || item.title : clean(item)
            add('playerjs', i, label, current === i || clean(current) === label, () => player.api(command, i))
          })
          if (items.length) return
        }
      }
    }
    const jwRoot = video.closest('.jwplayer')
    if (jwRoot?.id && typeof window.jwplayer === 'function') {
      const player = window.jwplayer(jwRoot.id)
      const list = audio ? player.getAudioTracks() : player.getQualityLevels()
      const current = audio ? player.getCurrentAudioTrack() : player.getCurrentQuality()
      list.forEach((item, i) =>
        add('jw', i, audio ? language(item) : resolution(item), current === i, () =>
          audio ? player.setCurrentAudioTrack(i) : player.setCurrentQuality(i),
        ),
      )
      if (items.length) return
    }
    const hls = [video.hls, window.hls, window.player?.hls, window.art?.hls].find(
      (h) => h && h.media === video,
    )
    if (hls) {
      if (audio) {
        hls.audioTracks.forEach((track, i) =>
          add('hls', i, language(track), hls.audioTrack === i, () => {
            hls.audioTrack = i
          }),
        )
      } else if (hls.levels.length) {
        const auto = hls.autoLevelEnabled ?? hls.currentLevel === -1
        add('hls', -1, 'Auto', auto, () => {
          hls.currentLevel = -1
        })
        hls.levels.forEach((level, i) =>
          add(
            'hls',
            i,
            resolution(level) || Math.round(level.bitrate / 1000) + ' kbps',
            !auto && hls.currentLevel === i,
            () => {
              hls.currentLevel = i
            },
          ),
        )
      }
      if (items.length) return
    }
    const vjsRoot = video.closest('.video-js')
    const vjs = vjsRoot?.id && window.videojs?.getPlayer?.(vjsRoot.id)
    if (audio) {
      const list = vjs?.audioTracks?.() || video.audioTracks
      if (!list) return
      Array.from(list).forEach((track, i) =>
        add('native', i, language(track) || '#' + (i + 1), track.enabled, () => {
          for (const other of Array.from(list)) other.enabled = other === track
        }),
      )
    } else if (vjs?.qualityLevels) {
      const levels = Array.from(vjs.qualityLevels())
      if (!levels.length) return
      const select = (i) =>
        levels.forEach((level, j) => {
          level.enabled = i === -1 || i === j
        })
      const auto = levels.every((l) => l.enabled)
      add('vjs', -1, 'Auto', auto, () => select(-1))
      levels.forEach((level, i) => add('vjs', i, resolution(level), !auto && level.enabled, () => select(i)))
    }
  }
  function controls() {
    for (const [n, select] of all('select:not(:disabled)').entries()) {
      const options = Array.from(select.options).filter(
        (o) => !o.matches(':disabled') && !o.hidden && o.label.trim(),
      )
      const hint = description(select)
      const isResolution = options.filter((o) => qualityLabel.test(clean(o.label))).length >= 2
      if (!(marker.test(hint) || (!audio && isResolution))) continue
      options.forEach((o) => {
        if (!o.value && !qualityLabel.test(o.label)) return
        add('select' + n, o.index, o.label, o.selected, () => {
          select.selectedIndex = o.index
          for (const event of ['input', 'change']) select.dispatchEvent(new Event(event, { bubbles: true }))
        })
      })
      if (items.length) return
    }
    const buttons = audio
      ? '[data-audio-track],[data-audio-id],[data-translator_id],[data-translator-id],[data-voice],.b-translator__item,.audio-track,.audio-option,.voice-option,.vjs-audio-button .vjs-menu-item,.jw-settings-submenu-audiotracks .jw-settings-content-item'
      : '[data-quality],[data-resolution],.quality-option,.quality-item,.vjs-quality-selector .vjs-menu-item,.jw-settings-submenu-quality .jw-settings-content-item,[data-plyr="quality"][value]'
    for (const [i, el] of all(buttons).entries()) {
      if (el.matches(':disabled,[aria-disabled="true"],input,select,option') || el.querySelector(buttons))
        continue
      const text = clean(
        el.getAttribute('aria-label') ||
          el.textContent ||
          el.title ||
          el.dataset.quality ||
          el.dataset.resolution,
      )
      if (!audio && (el.hasAttribute('aria-haspopup') || !/\d{3,4}|auto|авто|[248]k|hd|sd/i.test(text)))
        continue
      add('button', i, text, chosen(el), () => el.click())
    }
    if (items.length) return
    for (const group of all(
      '[role="listbox"],[role="radiogroup"],[role="menu"],.quality-list,.audio-list,.voice-list,.translations',
    )) {
      if (!marker.test(description(group))) continue
      const options = group.querySelectorAll(
        'button,[role="option"],[role="radio"],[role="menuitemradio"],li',
      )
      for (const [i, el] of options.entries()) {
        if (!audio && !qualityLabel.test(clean(el.textContent))) continue
        if (!el.matches(':disabled,[aria-disabled="true"]') && !el.querySelector('button'))
          add('menu', i, el.textContent, chosen(el), () => el.click())
      }
      if (items.length) return
    }
  }
  // YouTube creates its quality and audio menus only after opening Settings.
  async function settingsMenu() {
    const root = video?.closest('.html5-video-player')
    const gear = root?.querySelector('.ytp-settings-button')
    if (!gear) return
    const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
    const panel = () => Array.from(root.querySelectorAll('.ytp-settings-menu .ytp-panel')).find(visible)
    const open = gear.getAttribute('aria-expanded') === 'true'
    if (!open) {
      gear.click()
      await wait(100)
    }
    const heading = () => clean(panel()?.querySelector('.ytp-panel-title')?.textContent)
    if (!marker.test(heading())) {
      const row = Array.from(panel()?.querySelectorAll('.ytp-menuitem') || []).find((el) =>
        marker.test(clean(el.querySelector('.ytp-menuitem-label')?.textContent)),
      )
      if (!row) {
        if (!open) gear.click()
        return
      }
      row.click()
      await wait(240)
    }
    const choices = panel()?.querySelectorAll('.ytp-menuitem[role="menuitemradio"]') || []
    choices.forEach((el, i) =>
      add('yt', i, el.querySelector('.ytp-menuitem-label')?.textContent, chosen(el), () => el.click()),
    )
    if (!open && (!key || !actions.has(key))) gear.click()
  }
  // Opening a submenu can create data-quality buttons that weren't there
  // on the first scan. Resolve the choice through the same provider.
  const custom = !audio && key?.startsWith(context + '["custom",')
  if (!custom) {
    try {
      api()
    } catch {
      /* An optional integration may not be initialized. */
    }
    if (!items.length) controls()
    if (!items.length) await settingsMenu()
  }
  if (!audio && qualityMenu && !video?.closest('.html5-video-player') && items.length < 2) {
    const menu = await qualityMenu(video, all, chosen, clean, !!key)
    if (menu.length > items.length) {
      items.length = 0
      actions.clear()
      for (const [index, row] of menu.entries()) add('custom', index, row.label, row.selected, row.activate)
    }
  }
  if (!key) return { items }
  if (!actions.has(key)) return { items: [] }
  try {
    actions.get(key)()
    return { changed: true }
  } catch {
    return { error: 'rejected' }
  }
}
