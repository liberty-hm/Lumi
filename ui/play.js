// Пульт для музыки на вкладке: что играет, пауза, вперёд, назад и громкость. Первый вызов ставит его на страницу, дальше он только отвечает.
// Страница о пульте знает не больше, чем о медиаклавишах: кнопки сайта запоминаем, когда он сам отдаёт их системе.
((ask, value) => {
  const key = Symbol.for("lumi.play");
  if (!window[key]) {
    const acts = new Map(), heard = new Set(), proto = HTMLMediaElement.prototype, native = Object.getOwnPropertyDescriptor(proto, "volume"), own = new WeakMap();
    let loud = 1, hooked = false, last = null;
    const wrap = (on, name, run) => { const was = on[name]; if (was) Object.defineProperty(on, name, { ...Object.getOwnPropertyDescriptor(on, name), value: { [name](...a) { run.call(this, ...a); return was.apply(this, a); } }[name] }); };
    wrap(window.MediaSession?.prototype ?? {}, "setActionHandler", (type, run) => { if (run) acts.set(type, run); else acts.delete(type); });
    // Сайт ставит свою громкость как обычно, а слышно её часть. Пока громкость здесь не трогали, всё остаётся как было
    const fit = (e) => { if (hooked) native.set.call(e, Math.min(1, Math.max(0, (own.get(e) ?? 1) * loud))); };
    const met = (e) => {
      if (![...heard].some((r) => r.deref() === e)) { for (const r of heard) if (!r.deref()) heard.delete(r); heard.add(new WeakRef(e)); if (!own.has(e)) own.set(e, native.get.call(e)); }
      fit(e);
    };
    // Часть плееров держит звук вне страницы, поэтому замечаем его по запуску
    wrap(proto, "play", function () { met(this); });
    document.addEventListener("playing", (e) => { if (e.target instanceof HTMLMediaElement) met(e.target); }, true);
    const all = () => { for (const e of document.querySelectorAll("video, audio")) met(e); return [...heard].map((r) => r.deref()).filter((e) => e && (e.currentSrc || e.srcObject)); };
    const main = () => {
      const list = all(), rank = (e) => (e.paused ? 0 : 4) + (e.muted ? 0 : 2) + (e === last ? 1 : 0);
      return (last = list.sort((a, b) => rank(b) - rank(a) || (b.duration || 0) - (a.duration || 0))[0] ?? null);
    };
    const call = (type) => { const run = acts.get(type); if (run) try { run({ action: type }); } catch {} return !!run; };
    Object.defineProperty(window, key, { value: (ask, value) => {
      const m = main();
      if (ask === "toggle") { const stop = m ? !m.paused : navigator.mediaSession?.playbackState === "playing"; if (!call(stop ? "pause" : "play") && m) stop ? m.pause() : m.play()?.catch(() => {}); }
      else if (ask === "prev") call("previoustrack");
      else if (ask === "next") call("nexttrack");
      else if (ask === "seek" && m && isFinite(m.duration)) m.currentTime = m.duration * value;
      else if (ask === "volume" && (hooked || value < 1)) {
        if (!hooked) {
          for (const e of all()) own.set(e, native.get.call(e));
          hooked = true;
          Object.defineProperty(proto, "volume", { ...native, get() { return own.get(this) ?? native.get.call(this); }, set(v) { native.set.call(this, v); own.set(this, native.get.call(this)); fit(this); } });
        }
        loud = value;
        all().forEach(fit);
      }
      const d = navigator.mediaSession?.metadata, size = (a) => parseInt(a.sizes) || 0, art = [...(d?.artwork ?? [])].sort((a, b) => size(a) - size(b));
      return { media: !!m || acts.size > 0 && !!d, title: d?.title || "", artist: d?.artist || "", art: (art.find((a) => size(a) >= 96) ?? art.at(-1))?.src ?? "",
        playing: m ? !m.paused : navigator.mediaSession?.playbackState === "playing", prev: acts.has("previoustrack"), next: acts.has("nexttrack"),
        time: m?.currentTime ?? 0, length: m && isFinite(m.duration) ? m.duration : 0, volume: !!m };
    } });
  }
  return ask ? window[key](ask, value) : null;
})
