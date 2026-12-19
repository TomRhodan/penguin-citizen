/*
 * Penguin Citizen - Remote Deck: keep the screen on, fullscreen
 * Copyright (C) 2024-2026 TomRhodan <tomrhodan@gmail.com>
 * Licensed under GPL-3.0-or-later (see LICENSE).
 *
 * The Screen Wake Lock API needs a secure context (HTTPS or localhost). On a
 * plain-HTTP LAN address the established fallback is a muted, looping, inline
 * video started by the first tap. The video is a same-origin file
 * (`/deck-wake.mp4`, from `src/public/`): the deck server's CSP does not allow
 * `data:` media.
 */

const WAKE_VIDEO = '/deck-wake.mp4';

function startWakeLock() {
  let lock = null;
  const request = async () => {
    if (lock || document.visibilityState !== 'visible') return;
    try {
      lock = await navigator.wakeLock.request('screen');
      lock.addEventListener('release', () => {
        lock = null;
      });
    } catch {
      // Denied (battery saver, no user activation yet): retried on the next tap.
    }
  };
  request();
  document.addEventListener('pointerdown', request, { passive: true });
  document.addEventListener('visibilitychange', request);
}

function startWakeVideo() {
  const video = document.createElement('video');
  video.className = 'deck-wake-video';
  video.muted = true;
  video.loop = true;
  video.playsInline = true;
  video.setAttribute('muted', '');
  video.setAttribute('playsinline', '');
  video.setAttribute('aria-hidden', 'true');
  video.src = WAKE_VIDEO;
  document.body.append(video);
  const play = () => {
    if (video.paused) video.play().catch(() => {});
  };
  // Playback needs a user gesture; every tap re-arms it (e.g. after a lock screen).
  document.addEventListener('pointerdown', play, { passive: true });
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') play();
  });
}

/** Keeps the screen on while the deck is visible. */
export function keepAwake() {
  if ('wakeLock' in navigator && window.isSecureContext) startWakeLock();
  else startWakeVideo();
}

/** Wires `button` to toggle fullscreen, or hides it where the API is missing (iPhone). */
export function setupFullscreen(button) {
  const root = document.documentElement;
  const enter = root.requestFullscreen || root.webkitRequestFullscreen;
  const exit = document.exitFullscreen || document.webkitExitFullscreen;
  if (!enter || !exit) {
    button.hidden = true;
    return;
  }
  button.hidden = false;
  button.addEventListener('click', () => {
    const active = document.fullscreenElement || document.webkitFullscreenElement;
    const result = active ? exit.call(document) : enter.call(root);
    result?.catch?.(() => {});
  });
}
