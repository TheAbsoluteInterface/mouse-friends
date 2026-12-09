const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
for (const toggle of document.querySelectorAll('.showcase-toggle')) {
  const demo = toggle.querySelector('video');
  const name = toggle.dataset.animation;
  const syncLabel = () => {
    toggle.setAttribute('aria-label', `${demo.paused ? 'Play' : 'Pause'} ${name}`);
  };

  toggle.addEventListener('click', () => {
    if (demo.paused) demo.play().catch(syncLabel);
    else demo.pause();
  });
  demo.addEventListener('play', syncLabel);
  demo.addEventListener('pause', syncLabel);
  motion.addEventListener('change', ({ matches }) => { if (matches) demo.pause(); });
  if (!motion.matches) demo.play().catch(syncLabel);
}
