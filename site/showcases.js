const motion = window.matchMedia('(prefers-reduced-motion: reduce)');
function setupDemo(toggle) {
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
  if (!motion.matches && demo.querySelector('source')) demo.play().catch(syncLabel);
}

document.querySelectorAll('.showcase-toggle').forEach(setupDemo);

// Keep the original clip in place and transfer playback position on expand/close.
const dialog = document.querySelector('.demo-dialog');
if (dialog?.showModal) {
  const large = dialog.querySelector('video');
  let original;
  for (const panel of document.querySelectorAll('.showcase')) {
    const expand = panel.querySelector('.expand');
    expand.hidden = false;
    expand.addEventListener('click', () => {
      original = panel.querySelector('video');
      const playing = !original.paused;
      original.pause();
      dialog.querySelector('strong').textContent = panel.querySelector('figcaption span').textContent;
      dialog.style.setProperty('--bar', getComputedStyle(panel).getPropertyValue('--bar'));
      large.src = original.querySelector('source').src;
      large.poster = original.poster;
      large.currentTime = original.currentTime;
      dialog.showModal();
      if (playing) large.play().catch(() => {});
    });
  }
  dialog.querySelector('.close').addEventListener('click', () => dialog.close());
  dialog.addEventListener('click', e => { if (e.target === dialog) dialog.close(); });
  dialog.addEventListener('close', () => {
    const playing = !large.paused;
    large.pause();
    original.currentTime = large.currentTime;
    if (playing) original.play().catch(() => {});
  });
}

const choices = document.querySelector('.choices');
function selectPreview(selected) {
  for (const button of choices.children) {
    button.setAttribute('aria-pressed', button === selected);
    document.getElementById(button.getAttribute('aria-controls')).hidden = button !== selected;
  }
}
selectPreview(choices.firstElementChild);
choices.hidden = false;
for (const button of choices.children) button.addEventListener('click', () => selectPreview(button));

for (const copy of document.querySelectorAll('[data-copy]')) {
  const target = document.getElementById(copy.dataset.copy);
  const original = copy.textContent;
  copy.hidden = false;
  copy.setAttribute('aria-live', 'polite');
  let reset;
  copy.addEventListener('click', async () => {
    clearTimeout(reset);
    try {
      await navigator.clipboard.writeText(target.textContent);
      copy.textContent = 'Copied!';
    } catch {
      window.getSelection().selectAllChildren(target);
      copy.textContent = 'Copy selected text';
    }
    reset = setTimeout(() => { copy.textContent = original; }, 2200);
  });
}
