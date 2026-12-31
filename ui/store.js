// Магазин Chrome: его кнопки «Установить» и «Удалить» вызывают окно Edge. Здесь они вместо этого зовут меню Lumi.
// Сообщение ничего не ставит и не удаляет: согласие всегда спрашивает сам браузер.
(() => {
  try {
    const store = window.chrome?.webstorePrivate, web = window.chrome?.webview;
    if (top !== self || !store || !web) return;
    const post = web.postMessage.bind(web);
    // Странице отвечаем, будто от окна отказались: она возвращает кнопку в обычный вид
    const instead = (word, answer) => (...args) => {
      post(word);
      const done = args.findLast((a) => typeof a === "function");
      if (!done) return Promise.resolve(answer);
      setTimeout(() => done(answer), 0);
    };
    store.beginInstallWithManifest3 = instead("violet:install", "user_cancelled");
    store.install = instead("violet:install", "user_cancelled");
    const list = window.chrome.management;
    if (list) list.uninstall = instead("violet:uninstall");
  } catch { /* страница магазина работает и без этого */ }
})()
