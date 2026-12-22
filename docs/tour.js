const pages = ['Processes', 'CPU', 'Memory', 'GPU', 'Disk', 'Network', 'Battery', 'Startup', 'Services', 'Settings'];
const topEdges = [60,112,164,216,268,320,372,433,472,643];
const screenImage = document.getElementById('screen');
const caption = document.getElementById('view');
const sidebar = document.getElementById('hotspots');
let index = 0;
function select(next) {
  index = (next + pages.length) % pages.length;
  const name = pages[index];
  screenImage.src = 'view-' + index + '.png';
  screenImage.alt = 'Taskline showing ' + name + ' with sample data';
  caption.textContent = name;
  Array.from(sidebar.children).forEach((button, i) => {
    button.setAttribute('aria-pressed', String(i === index));
  });
}
pages.forEach((name, i) => {
  const button = document.createElement('button');
  button.setAttribute('aria-label', 'Preview ' + name);
  button.setAttribute('aria-pressed', String(i === index));
  button.style.top = topEdges[i] / 6.9 + '%';
  button.style.height = (i >= 1 && i <= 6 ? 48 : 35) / 6.9 + '%';
  button.onclick = () => select(i);
  sidebar.appendChild(button);
});
document.getElementById('next').onclick = () => select(index + 1);
document.getElementById('prev').onclick = () => select(index - 1);
document.querySelector('figure').addEventListener('keydown', event => {
  if (event.key === 'ArrowLeft' || event.key === 'ArrowRight') {
    event.preventDefault();
    select(index + (event.key === 'ArrowLeft' ? -1 : 1));
    if (sidebar.contains(document.activeElement)) sidebar.children[index].focus();
  }
});
