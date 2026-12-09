const toggle = document.querySelector('#orbit-demo .orbit-toggle');
const demo = toggle.querySelector('video');
const motion = window.matchMedia('(prefers-reduced-motion: reduce)');

function syncLabel() {
  toggle.setAttribute('aria-label', demo.paused ? 'Play orbit animation' : 'Pause orbit animation');
}

toggle.addEventListener('click', () => {
  if (demo.paused) demo.play().catch(syncLabel);
  else demo.pause();
});
demo.addEventListener('play', syncLabel);
demo.addEventListener('pause', syncLabel);
motion.addEventListener('change', ({ matches }) => { if (matches) demo.pause(); });
if (!motion.matches) demo.play().catch(syncLabel);
