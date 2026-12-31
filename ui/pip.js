// Показывает самое большое видео страницы поверх окон или возвращает его на место.
(async () => {
  try {
    if (document.pictureInPictureElement) { await document.exitPictureInPicture(); return "ok"; }
    const area = (v) => v.offsetWidth * v.offsetHeight * (v.paused ? 1 : 100), list = [...document.querySelectorAll("video")].filter((v) => v.readyState > 0 && area(v));
    if (!list.length) return "none";
    const v = list.sort((a, b) => area(b) - area(a))[0];
    v.disablePictureInPicture = false;
    await v.requestPictureInPicture();
    return "ok";
  } catch { return "no"; }
})()
