// Уходя с вкладки: видео, которое смотрят, продолжается в окошке поверх остальных. Вернулись — встаёт на место.
// Ответ: "on" — ушло в окошко, "" — уходить нечему.
(async (ask) => {
  const now = document.pictureInPictureElement;
  if (ask === "back") { if (now) await document.exitPictureInPicture().catch(() => {}); return ""; }
  // Ждём, чем кончится: "tab" — в окошке нажали «вернуться на вкладку», "" — просто закрыли
  if (ask === "wait") {
    if (!now) return "";
    await new Promise((r) => now.addEventListener("leavepictureinpicture", r, { once: true }));
    // Закрытое крестиком движок ставит на паузу чуть позже
    await new Promise((r) => setTimeout(r, 300));
    return now.paused ? "" : "tab";
  }
  if (now || !document.pictureInPictureEnabled) return "";
  // Только то, что и правда смотрят: со звуком, крупное и на виду. Музыка без картинки и реклама сбоку не считаются
  const seen = (v) => { const r = v.getBoundingClientRect(), w = Math.min(r.right, innerWidth) - Math.max(r.left, 0), h = Math.min(r.bottom, innerHeight) - Math.max(r.top, 0); return w > 0 && h > 0 ? w * h : 0; };
  const v = [...document.querySelectorAll("video")].filter((v) => !v.paused && !v.ended && !v.muted && v.volume > 0 && v.videoWidth > 0 && v.offsetWidth >= 240 && seen(v) > 30000 && v.checkVisibility({ opacityProperty: true, visibilityProperty: true })).sort((a, b) => seen(b) - seen(a))[0];
  if (!v || v.disablePictureInPicture) return "";
  try { await v.requestPictureInPicture(); return "on"; } catch { return ""; }
})
