// Во всех рамках страницы: видео ушло в окошко поверх остальных или вернулось. Плееры часто стоят во встроенных рамках,
// а окошко открывают и кнопкой самого сайта, поэтому следим за событиями, а не за своими просьбами.
(() => {
  const w = window.chrome?.webview, say = w?.postMessage.bind(w);
  if (!say) return;
  addEventListener("enterpictureinpicture", (e) => { if (e.isTrusted) say("violet:pip:on"); }, true);
  addEventListener("leavepictureinpicture", (e) => {
    if (!e.isTrusted) return;
    const v = e.target;
    say("violet:pip:left");
    // Закрытое крестиком движок ставит на паузу чуть позже; после «вернуться на вкладку» видео играет дальше
    setTimeout(() => say(v.paused ? "violet:pip:off" : "violet:pip:tab"), 300);
  }, true);
})();
