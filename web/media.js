async function media(action, value, tracks, qualityMenu) {
  const roots = [document]
  // Open shadow roots are common on web-component based players.
  for (const root of roots) {
    for (const node of root.querySelectorAll('*')) {
      if (node.shadowRoot) roots.push(node.shadowRoot)
    }
  }
  const all = (selector) => roots.flatMap((root) => Array.from(root.querySelectorAll(selector)))
  const visible = (el) => {
    const b = el.getBoundingClientRect()
    return (
      b.width > 0 &&
      b.height > 0 &&
      b.right > 0 &&
      b.bottom > 0 &&
      b.left < innerWidth &&
      b.top < innerHeight &&
      el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })
    )
  }
  const skipSelector =
    '.ytp-ad-skip-button,.ytp-skip-ad-button,.ytp-ad-skip-button-modern,.vjs-skip-button,.ima-skip-button,.jw-skip.jw-skippable'
  const skip = all(
    skipSelector +
      ',button,[role="button"],[class*="skip" i],[aria-label*="пропуст" i],[aria-label*="skip" i],[aria-label*="ignorar" i],[aria-label*="saltar" i],[aria-label*="pular" i]',
  ).find((el) => {
    if (el.matches(':disabled,[aria-disabled="true"]') || !visible(el)) return false
    const label = (el.getAttribute('aria-label') || el.innerText || el.title || '')
      .trim()
      .replace(/\s+/g, ' ')
    if (/\d|через|seconds|секунд|segundos/i.test(label)) return false
    return (
      el.matches(skipSelector) ||
      /^(пропустить( рекламу| объявление| ролик)?|пропустити( рекламу| оголошення| ролик)?|skip( ads?| advertisement)?|(ignorar|saltar|pular)( (o |os )?anúncios?| publicidade)?)\s*[›»→]?$/i.test(
        label,
      )
    )
  })
  if (action === 'skip') {
    if (!skip) return { error: 'noSkip' }
    skip.click()
    return { clicked: true }
  }
  const result = { skip: !!skip, main: window === window.top, full: !!document.fullscreenElement }
  let video
  for (const el of all('video,audio')) {
    const rect = el.getBoundingClientRect()
    const score =
      (el.paused ? 0 : 1e9) +
      (visible(el) ? 1e8 : 0) +
      (el.readyState > 0 ? 1e7 : 0) +
      Math.min(rect.width * rect.height, 9e6)
    if (!video || score > result.score) {
      video = el
      result.score = score
    }
  }
  if (action === 'tracks') return tracks(video, all, visible, value, qualityMenu)
  // Some embedded players mount their controls before creating the video.
  if (
    !video &&
    !result.main &&
    document.querySelector('[id^="oframe"], #cdnplayer, pjsdiv, [data-player], .video-player, #player')
  ) {
    result.shell = true
  }
  if (action === 'exitFull') {
    if (document.fullscreenElement) await document.exitFullscreen()
    return {}
  }
  if (!video) return result
  const v = video
  const attempt = (task) => Promise.race([task, new Promise((resolve) => setTimeout(resolve, 650))])
  try {
    switch (action) {
      case 'toggle':
        if (v.paused) await attempt(v.play())
        else v.pause()
        break
      case 'mute':
        v.muted = !v.muted
        break
      case 'volume':
        v.volume = value
        v.muted = false
        break
      case 'speed':
        v.playbackRate = value
        break
      case 'seek':
      case 'position':
        if (!Number.isFinite(v.duration)) return { error: 'noSeek' }
        v.currentTime = Math.max(0, Math.min(v.duration, action === 'seek' ? v.currentTime + value : value))
        break
      case 'fullscreen':
        if (document.fullscreenElement) await attempt(document.exitFullscreen())
        else if (document.fullscreenEnabled && v instanceof HTMLVideoElement) {
          const player = v.closest('.html5-video-player, .jwplayer, .video-js, .plyr, .vjs-player') || v
          await attempt(player.requestFullscreen())
        } else return { error: 'noFull' }
        break
    }
  } catch {
    return { error: 'rejected' }
  }
  return {
    ...result,
    paused: v.paused,
    muted: v.muted,
    volume: v.volume,
    rate: v.playbackRate,
    time: v.currentTime,
    duration: Number.isFinite(v.duration) ? v.duration : 0,
    full: !!document.fullscreenElement,
  }
}
