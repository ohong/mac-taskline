const pages = ['Processes', 'CPU', 'Memory', 'GPU', 'Disk', 'Network', 'Battery', 'Startup', 'Services', 'Settings'];
const topEdges = [60,109,157,205,253,301,349,410,446,642];
const caption = document.getElementById('view');
const sidebar = document.getElementById('hotspots');
const figure = document.querySelector('figure');
const preview = figure.querySelector('.window');
const reduced = matchMedia('(prefers-reduced-motion: reduce)');
let screenImage = document.getElementById('screen');
let index = 0;
let generation = 0;
let outgoing;

function mark(active) {
  caption.textContent = pages[active];
  Array.from(sidebar.children).forEach((button, i) => {
    button.setAttribute('aria-pressed', String(i === active));
  });
}

async function select(next, pointer = false) {
  const request = ++generation;
  index = (next + pages.length) % pages.length;
  const slide = new Image();
  slide.width = 2140;
  slide.height = 1380;
  slide.alt = 'Taskline showing ' + pages[index] + ' with sample data';
  slide.src = 'view-' + index + '.png?v=2';
  try {
    await slide.decode();
  } catch {
    if (request === generation) caption.textContent = 'Preview unavailable';
    return;
  }
  if (request !== generation) return;
  outgoing?.remove();
  const previous = screenImage;
  previous.removeAttribute('id');
  slide.id = 'screen';
  previous.replaceWith(slide);
  screenImage = slide;
  mark(index);
  if (pointer && previous.src !== slide.src) {
    previous.className = 'outgoing';
    previous.alt = '';
    slide.after(previous);
    outgoing = previous;
    const fade = previous.animate([{ opacity: 1 }, { opacity: 0 }], {
      duration: reduced.matches ? 100 : 180, easing: 'cubic-bezier(0.23, 1, 0.32, 1)'
    });
    fade.onfinish = fade.oncancel = () => previous.remove();
  }
}

pages.forEach((name, i) => {
  const button = document.createElement('button');
  button.setAttribute('aria-label', 'Preview ' + name);
  button.style.top = topEdges[i] / 6.9 + '%';
  button.style.height = (i >= 1 && i <= 6 ? 44 : 32) / 6.9 + '%';
  button.onclick = event => select(i, event.detail > 0);
  sidebar.appendChild(button);
});
mark(0);
document.getElementById('next').onclick = event => select(index + 1, event.detail > 0);
document.getElementById('prev').onclick = event => select(index - 1, event.detail > 0);
figure.addEventListener('keydown', event => {
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    select(index + (event.key === 'ArrowLeft' ? -1 : 1));
    if (sidebar.contains(document.activeElement)) sidebar.children[index].focus();
  }
});

// Read the untransformed parent so the tilt never feeds back into its own position.
function updateTilt() {
  const visible = (innerHeight - figure.getBoundingClientRect().top) / (innerHeight * .75);
  const angle = 14 * (1 - Math.max(0, Math.min(1, visible)));
  preview.style.transform = angle ? 'rotateX(' + angle.toFixed(2) + 'deg)' : '';
}
function syncMotion() {
  if (reduced.matches) {
    removeEventListener('scroll', updateTilt);
    removeEventListener('resize', updateTilt);
    preview.style.transform = '';
  } else {
    addEventListener('scroll', updateTilt, { passive: true });
    addEventListener('resize', updateTilt);
    updateTilt();
  }
}
reduced.addEventListener('change', syncMotion);
syncMotion();
