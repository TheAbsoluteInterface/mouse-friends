(() => {
  const ruler = document.querySelector('#scroll-ruler');
  const scrolling = document.scrollingElement;
  // Don't replace the native scrollbar if the matching stylesheet failed to load.
  if (!ruler || !scrolling || getComputedStyle(ruler).getPropertyValue('--ruler-ready').trim() !== 'yes') return;
  const slider = ruler.querySelector('.ruler-input');
  const track = ruler.querySelector('.ruler-track');
  const marker = ruler.querySelector('.ruler-marker');
  let frame = 0;
  let previous = -1;

  const scrollRange = () => Math.max(0, scrolling.scrollHeight - scrolling.clientHeight);
  const toPercent = (value) => { scrolling.scrollTop = scrollRange() * Math.max(0, Math.min(100, value)) / 100; };

  function update() {
    frame = 0;
    const active = scrollRange() > 1;
    ruler.hidden = !active;
    const root = document.documentElement;
    if (active) root.dataset.scrollRuler = 'on';
    else delete root.dataset.scrollRuler;
    const max = scrollRange();
    const progress = max ? Math.min(100, Math.max(0, 100 * scrolling.scrollTop / max)) : 0;
    track.style.setProperty('--scroll', `${progress}%`);
    const percent = Math.round(progress);
    if (percent === previous) return;
    slider.value = percent;
    slider.setAttribute('aria-valuetext', `${percent}% of page`);
    marker.textContent = `${percent}%`;
    previous = percent;
  }

  function schedule() {
    if (!frame) frame = requestAnimationFrame(update);
  }

  slider.addEventListener('input', () => { toPercent(Number(slider.value)); schedule(); });
  slider.addEventListener('keydown', (event) => {
    if (event.altKey || event.ctrlKey || event.metaKey) return;
    const delta = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1, PageDown: 10, PageUp: -10 }[event.key];
    if (delta === undefined) return;
    event.preventDefault();
    toPercent(Number(slider.value) + delta);
  });
  window.addEventListener('scroll', schedule, { passive: true });
  window.addEventListener('resize', schedule);
  window.addEventListener('pageshow', schedule);
  if ('ResizeObserver' in window) new ResizeObserver(schedule).observe(document.body);
  update();
})();
