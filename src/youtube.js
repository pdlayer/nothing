// YouTube serves its ads from its own servers, inside the same player data
// as the video, so blocking requests cannot remove them. This runs in the
// page before YouTube's scripts and strips the ad fields from the player
// data wherever it arrives: the initial page data, JSON.parse and
// response.json(). Nothing it does may throw into YouTube's own code. If an ad still starts, it is skipped.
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
    const data = parse.apply(this, args);
    try {
      return prune(data);
    } catch (_) {
      return data;
    }
  };

  let initial;
  try {
    Object.defineProperty(window, 'ytInitialPlayerResponse', {
      configurable: true,
      get: () => initial,
      set: (value) => { initial = prune(value); },
    });
  } catch (_) {}

  // Player API responses are read with response.json(), which does not go
  // through JSON.parse. Pruning the parsed result keeps the Response itself
  // untouched: rebuilding it lost its url and type, which YouTube checks.
  const json = Response.prototype.json;
  Response.prototype.json = function (...args) {
    return json.apply(this, args).then((data) => {
      try {
        return prune(data);
      } catch (_) {
        return data;
      }
    });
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
