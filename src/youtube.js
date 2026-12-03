// YouTube serves its ads from its own servers, inside the same player data
// as the video, so blocking requests cannot remove them. This runs in the
// page before YouTube's scripts and strips the ad fields from the player
// data wherever it arrives: the initial page data, JSON.parse and fetch
// responses from the player API. If an ad still starts, it is skipped.
(() => {
  'use strict';
  const KEYS = ['adPlacements', 'adSlots', 'playerAds', 'adBreakHeartbeatParams'];
  const prune = (data) => {
    if (!data || typeof data !== 'object') return data;
    for (const key of KEYS) {
      if (key in data) delete data[key];
    }
    if (data.playerResponse) prune(data.playerResponse);
    return data;
  };

  const parse = JSON.parse;
  JSON.parse = function (...args) {
    return prune(parse.apply(this, args));
  };

  let initial;
  try {
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
      configurable: true,
      get: () => initial,
      set: (value) => { initial = prune(value); },
    });
  } catch (_) {}

  const PLAYER = /\/youtubei\/v1\/(player|next|reel)/;
  const realFetch = window.fetch;
  window.fetch = async function (...args) {
    const response = await realFetch.apply(this, args);
    const target = args[0] instanceof Request ? args[0].url : String(args[0]);
    if (!PLAYER.test(target)) return response;
    try {
      const data = prune(await response.clone().json());
      const headers = new Headers(response.headers);
      headers.delete('content-length');
      headers.delete('content-encoding');
      return new Response(JSON.stringify(data), {
        status: response.status,
        statusText: response.statusText,
        headers,
      });
    } catch (_) {
      return response;
    }
  };

  // YouTube answers ad blocking with an "Experiencing interruptions?"
  // notice in the bottom-left corner ("Возникли неполадки?" in Russian).
  // Since late 2026 it is a snackbar-view-model rather than the old toast,
  // and its help link is often missing, so it is recognised by its text in
  // any of the common languages. Only that notice is hidden; other notices
  // ("Saved to Watch later", "Link copied") stay. The empty box it leaves
  // lets clicks through.
  const NOTICE = /interruptions\?|неполадки\?|перебои|unterbrechungen|interrupciones|interruzioni|przerwy/i;
  const hideNotices = (root) => {
    for (const notice of root.querySelectorAll('snackbar-view-model, tp-yt-paper-toast')) {
      if (notice.dataset.nothingChecked === notice.textContent) continue;
      notice.dataset.nothingChecked = notice.textContent;
      if (NOTICE.test(notice.textContent || '') || notice.querySelector('a[href*="answer/3037019"]')) {
        notice.style.setProperty('display', 'none', 'important');
        const box = notice.closest('.ytSnackbarContainerSnackbarContainer');
        if (box) box.style.setProperty('pointer-events', 'none', 'important');
      }
    }
  };
  const watched = new WeakSet();
  setInterval(() => {
    for (const host of document.querySelectorAll('snackbar-container, ytd-popup-container')) {
      if (watched.has(host)) continue;
      watched.add(host);
      new MutationObserver(() => hideNotices(host)).observe(host, {
        childList: true,
        subtree: true,
        characterData: true,
      });
      hideNotices(host);
    }
  }, 1000);

  // Last resort: jump to the end of an ad that still plays and press Skip.
  setInterval(() => {
    if (document.hidden) return;
    const player = document.querySelector('.html5-video-player.ad-showing');
    if (!player) return;
    const video = player.querySelector('video');
    if (video && Number.isFinite(video.duration) && video.duration > 0) {
      video.currentTime = video.duration;
    }
    const skip = player.querySelector('.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern');
    if (skip) skip.click();
  }, 300);
})();
