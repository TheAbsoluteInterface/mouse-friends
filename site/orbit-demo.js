// Keep playback opt-in for visitors who prefer reduced motion.
const demo = document.querySelector('#orbit-demo video');
const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
if (demo && !motion.matches) {
  demo.play().catch(() => {}); // The native controls remain available if autoplay is blocked.
}
