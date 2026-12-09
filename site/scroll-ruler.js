const ruler = document.querySelector('#scroll-ruler');
const scrolling = document.scrollingElement;
const slider = ruler.querySelector('.ruler-input');
const track = ruler.querySelector('.ruler-track');
const marker = ruler.querySelector('.ruler-marker');
const root = document.documentElement;
let frame = 0;
let previous = -1;

function range() {
  return Math.max(0, scrolling.scrollHeight - scrolling.clientHeight);
}

function update() {
  frame = 0;
  const max = range();
  const active = max > 1;
  ruler.hidden = !active;
  if (active) root.dataset.scrollRuler = 'on';
  else delete root.dataset.scrollRuler;
  const progress = active ? Math.max(0, Math.min(100, 100 * scrolling.scrollTop / range())) : 0;
  track.style.setProperty('--scroll', `${progress}%`);
  const percent = Math.round(progress);
  if (percent !== previous) {
    slider.value = percent;
    slider.setAttribute('aria-valuetext', `${percent}% of page`);
    marker.textContent = `${percent}%`;
    previous = percent;
  }
}

function schedule() {
  if (!frame) frame = requestAnimationFrame(update);
}

slider.addEventListener('input', () => { scrolling.scrollTop = range() * Number(slider.value) / 100; });
slider.addEventListener('keydown', (event) => {
  if (event.altKey || event.ctrlKey || event.metaKey) return;
  const delta = { ArrowDown: 1, ArrowRight: 1, ArrowUp: -1, ArrowLeft: -1, PageDown: 10, PageUp: -10 }[event.key];
  if (delta === undefined) return;
  event.preventDefault();
  scrolling.scrollTop = range() * Math.max(0, Math.min(100, Number(slider.value) + delta)) / 100;
});
window.addEventListener('scroll', schedule, { passive: true });
window.addEventListener('resize', schedule);
window.addEventListener('pageshow', schedule);
new ResizeObserver(schedule).observe(document.body);
update();
