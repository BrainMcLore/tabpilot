// Read the player's own settings, including menus built on demand. Only run
// for explicit quality requests, never while polling playback state.
async function qualityMenu(video, all, chosen, clean, selecting) {
  const shells =
    '[id^="oframe"], #cdnplayer, #player, .video-player, .player, [data-player], .plyr, .vjs-player, .video-js, .jwplayer, .art-video-player, [class*="player-container"]'
  const host = (el) => el.parentElement || el.getRootNode()?.host
  const mounted = (el) =>
    el.isConnected &&
    el.getClientRects().length > 0 &&
    !el.closest('[hidden],[inert],[aria-hidden="true"]') &&
    getComputedStyle(el).visibility !== 'hidden'
  const rootFor = () => {
    if (!video) {
      const candidates = all(shells).filter(mounted)
      return candidates.find((el) => el.querySelector('pjsdiv')) || candidates[0]
    }
    const root = host(video)?.closest(shells)
    if (root) return root
    // Include adjacent control bars, but don't search arbitrary page settings.
    let base = host(video)
    for (let i = 0; base && i < 4; i++, base = host(base)) {
      if (base === document.body || base === document.documentElement) break
      if (base.querySelector('button,[role="button"],pjsdiv,[title],[class*="control" i]')) return base
    }
    return video.getRootNode().host || (window !== window.top ? document.body : null)
  }
  const root = rootFor()
  if (!root) return []
  const settings =
    /(?:^|[\s_:#-])(?:settings?|gear|cog|options|config|настройки|налаштування|definições|configurações)(?:$|[\s_:#-])/i
  const quality =
    /^(?:(?:video|playback)\s+)?(?:quality|resolution|качество|разрешение|якість|роздільна здатність|qualidade|resolução)(?:\s*(?:видео|відео|do vídeo|de vídeo))?(?=$|[\s:›>→(0-9])/i
  const labels =
    /^(?:auto(?:matic|mático)?|авто(?:матически|матично)?|(?:[248]k|sd|hd|full\s*hd|uhd)|(?:(?:sd|hd|fhd|uhd|full\s*hd|ultra|[248]k)\s*)?(?:\d{3,4}\s*[x×]\s*)?(?:144|240|270|360|432|480|540|576|720|900|1080|1440|2160|4320)\s*[piр]?(?:\s*[-+·()\/]?\s*(?:ultra|premium|hdr(?:10)?|[248]k|sd|hd|fhd|uhd|full\s*hd|50|60|fps|\+|\)))*)(?:\s*\(\d{3,4}p\))?$/i
  const text = (el) =>
    clean(el.textContent || el.getAttribute('aria-label') || el.title)
      .replace(/^[✓✔•\s]+|[✓✔›»→>\s]+$/g, '')
      .trim()
  const disabled = (el) =>
    el.closest(
      'a[href]:not([href="#"]),[disabled],[aria-disabled="true"],[inert],.disabled,.locked,[data-locked="true"],[contenteditable="true"]',
    ) || el.matches('input,select,option,textarea,video,audio,script,style,svg,path,button[type=submit]')
  const wait = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
  function nodes() {
    const roots = root.shadowRoot ? [root, root.shadowRoot] : [root]
    const list = []
    for (const part of roots) {
      for (const el of part.querySelectorAll('*')) {
        if (el.shadowRoot) roots.push(el.shadowRoot)
        if (el instanceof HTMLElement && !disabled(el)) list.push(el)
        if (list.length > 1800) return list
      }
    }
    return list
  }
  // Prefer a compact group of siblings. A lone "480p" on the settings
  // button, a percentage, speed, season number or timecode is not a menu.
  function options(elements, current) {
    const groups = new Map()
    for (const el of elements) {
      if (el.childElementCount > 4 || el.textContent.length > 80) continue
      const label = text(el)
      if (!labels.test(label) || !mounted(el)) continue
      let row = el
      for (let depth = 0; depth < 4 && row && row !== root; depth++, row = row.parentElement) {
        const parent = row.parentElement
        if (!parent || !labels.test(text(row))) break
        if (!groups.has(parent)) groups.set(parent, new Map())
        groups.get(parent).set(row, text(row))
      }
    }
    for (const group of groups.values()) {
      if (group.size < 2 || group.size > 32) continue
      if (!Array.from(group.values()).some((name) => /\d{3}|[248]k|^hd$/i.test(name))) continue
      if (new Set(group.values()).size < 2) continue
      return Array.from(group, ([el, label]) => ({
        label,
        selected:
          chosen(el) ||
          !!el.querySelector('[aria-checked=true],.selected,.active,.checked') ||
          el.matches('.checked,.current,[data-active="true"]') ||
          (!!current && current === label),
        activate: () => press(el),
      }))
    }
    return []
  }
  function press(el) {
    const target = el.querySelector('button:not(:disabled),[role=menuitemradio],[role=option]') || el
    if (!mounted(target) || disabled(target)) throw Error('Control changed')
    if (!target.onclick && (target.onmousedown || target.onmouseup)) {
      target.dispatchEvent(new MouseEvent('mousedown', { bubbles: true, buttons: 1 }))
      target.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }))
    } else target.click()
  }
  function trigger(elements, isQuality) {
    let candidate = null,
      best = -1
    for (const el of elements) {
      if (el.childElementCount > 6 || el.textContent.length > 110) continue
      const caption = text(el)
      const title = clean(
        el.getAttribute('aria-label') ||
          el.title ||
          el.dataset.tooltip ||
          el.dataset.title ||
          el.dataset.hint,
      )
      const id = [
        el.id,
        el.className,
        el.dataset.action,
        el.dataset.control,
        el.dataset.plyr,
        el.getAttribute('aria-controls'),
        el.querySelector('use')?.getAttribute('href') || el.querySelector('use')?.getAttribute('xlink:href'),
      ].join(' ')
      const clickable = el.matches('button,[role=button],[role=menuitem],[aria-haspopup]') || !!el.onclick
      if (isQuality) {
        if (
          quality.test(caption) &&
          /(?:масштаб|масштабування|скорость|швидкість|субтитр|subtitle|speed|velocidade|legendas)/i.test(
            caption,
          )
        )
          continue
        if (
          !quality.test(caption) &&
          !quality.test(title) &&
          !(labels.test(caption) && (clickable || /quality|resolution/i.test(id)))
        )
          continue
      } else if (
        !settings.test(title) &&
        !settings.test(id) &&
        !/^(?:⚙️?|settings|настройки|налаштування|definições)$/i.test(caption)
      )
        continue
      if (!isQuality && !clickable && el.querySelector('button,[role=button],[role=menuitem],video')) continue
      if (!mounted(el)) continue
      const score =
        (clickable ? 4 : 0) +
        (getComputedStyle(el).cursor === 'pointer' ? 2 : 0) +
        (isQuality && quality.test(caption) && /\d{3}/.test(caption) ? 5 : 0) +
        (title ? 1 : 0)
      if (score > best) {
        candidate = el
        best = score
      }
    }
    return candidate
  }
  const inspect = () => {
    const elements = nodes()
    const rows = options(elements, current)
    return { rows, control: rows.length ? null : trigger(elements, true) }
  }
  // PlayerJS skins can draw every control as an untitled icon and only
  // reveal the setting's name in a shared tooltip on hover.
  async function tooltipGear() {
    const candidates = nodes().filter(
      (el) =>
        el.matches('pjsdiv,button,[role=button]') &&
        mounted(el) &&
        !text(el) &&
        getComputedStyle(el).cursor === 'pointer' &&
        el.offsetWidth >= 16 &&
        el.offsetWidth <= 64 &&
        el.offsetHeight <= 64,
    )
    const caption = (el) => /^(settings|настройки|налаштування|definições|configurações)$/i.test(text(el))
    for (const el of candidates.slice(-6).reverse()) {
      const before = new Set(nodes().filter((node) => mounted(node) && caption(node)))
      el.dispatchEvent(new MouseEvent('mouseover', { bubbles: true }))
      el.dispatchEvent(new MouseEvent('mouseenter'))
      await wait(50)
      const found = nodes().some((node) => !before.has(node) && mounted(node) && caption(node))
      if (found) return el
      el.dispatchEvent(new MouseEvent('mouseout', { bubbles: true }))
      el.dispatchEvent(new MouseEvent('mouseleave'))
    }
    return null
  }
  async function afterClick(el, allowControl) {
    press(el)
    let state
    for (const delay of [0, 40, 90, 160, 240]) {
      if (delay) await wait(delay)
      state = inspect()
      if (state.rows.length || (allowControl && state.control)) break
    }
    return state
  }
  let current = ''
  let state = inspect()
  if (state.rows.length) return state.rows
  let opened
  if (!state.control) {
    // Wake controls that disappear while watching.
    const surface = video || root
    surface.dispatchEvent(new MouseEvent('mousemove', { bubbles: true, composed: true }))
    const gear = trigger(nodes(), false) || (await tooltipGear())
    if (!gear) return []
    state = await afterClick(gear, true)
    opened = gear
  }
  if (!state.rows.length && state.control) {
    const row = state.control
    current = text(row)
      .replace(quality, '')
      .replace(/^[\s:]+/, '')
    if (!labels.test(current)) current = ''
    state = await afterClick(row, false)
    opened ||= row
  }
  // On selection we re-open the menu and apply the freshly matched item.
  if (
    (!selecting || !state.rows.length) &&
    opened &&
    (opened.matches('[aria-expanded=true]') || state.rows.length) &&
    mounted(opened) &&
    !opened.matches('[aria-expanded=false]')
  ) {
    press(opened)
  }
  return state.rows
}
