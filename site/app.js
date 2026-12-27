'use strict';

const root = document.documentElement;
const one = selector => document.querySelector(selector);
const all = selector => [...document.querySelectorAll(selector)];
const languages = all('[data-lang]');
const query = new URLSearchParams(location.search);
const preference = 'invora-site-language';
const translations = [];
for (const [key, attr] of [['en', null], ['alt-en', 'alt'], ['label-en', 'aria-label'], ['content-en', 'content']]) {
  for (const node of all(`[data-${key}]`)) {
    translations.push({ node, attr, vi: attr ? node.getAttribute(attr) : node.textContent, en: node.getAttribute(`data-${key}`) });
  }
}

const slider = one('#compare-divider');
const comparison = one('#compare-stage');
function showAssembly() {
  const percent = Number(slider.value);
  const vi = root.lang === 'vi';
  const exploded = vi ? 'Tách rời' : 'Exploded';
  const assembled = vi ? 'Ghép lại' : 'Assembled';
  slider.setAttribute('aria-valuetext', percent === 100 ? exploded : percent === 0 ? assembled : `${exploded} ${percent}%`);
  comparison.style.setProperty('--cut', `${percent}%`);
}

function setLanguage(lang, save) {
  if (!['vi','en'].includes(lang)) lang = 'vi';
  root.lang = lang;
  for (const entry of translations) {
    if (entry.attr) entry.node.setAttribute(entry.attr, entry[lang]);
    else entry.node.textContent = entry[lang];
  }
  for (const button of languages) button.setAttribute('aria-pressed', String(button.dataset.lang === lang));
  one('#docs').href = `https://github.com/devbaoo/invora-print-studio${lang === 'en' ? '/blob/main/README.en.md' : '#readme'}`;
  showAssembly();
  if (save) {
    try { localStorage.setItem(preference, lang); } catch { /* Storage may be unavailable. */ }
    const url = new URL(location.href);
    url.searchParams.set('lang', lang);
    try { history.replaceState(null, '', url); } catch { /* Local file preview. */ }
  }
}
let saved;
try { saved = localStorage.getItem(preference); } catch { /* First visit or private window. */ }
setLanguage(query.get('lang') || saved || 'vi', false);
for (const button of languages) button.addEventListener('click', () => setLanguage(button.dataset.lang, true));

const menuButton = one('#menu-toggle');
const menu = one('#menu');
function toggleMenu(open) {
  menu.classList.toggle('open', open);
  menuButton.setAttribute('aria-expanded', String(open));
}
menuButton.addEventListener('click', () => {
  const open = !menu.classList.contains('open');
  toggleMenu(open);
  if (open) menu.querySelector('a').focus();
});
menu.addEventListener('click', () => toggleMenu(false));
document.addEventListener('keydown', event => {
  if (event.key === 'Escape' && menu.classList.contains('open')) {
    toggleMenu(false);
    menuButton.focus();
  }
});
for (const name of ['focusin','pointerdown']) document.addEventListener(name, event => {
  if (!event.target.closest('#menu, #menu-toggle')) toggleMenu(false);
});

for (const button of all('[data-theme]')) button.addEventListener('click', () => {
  const path = button.dataset.theme === 'light' ? 'assets/studio/edit-light.webp' : 'assets/studio/edit-dark.webp';
  one('#editor').src = path;
  one('#editor-zoom').href = path;
  for (const item of all('[data-theme]')) item.setAttribute('aria-pressed', String(item === button));
});
slider.addEventListener('input', showAssembly);
for (const button of all('[data-position]')) button.addEventListener('click', () => {
  slider.value = button.dataset.position;
  showAssembly();
});

const tabs = all('[role="tab"]');
function activate(tab, syncHash = false) {
  if (syncHash) {
    const url = new URL(location.href);
    url.hash = tab.id.replace('-tab', '');
    try { history.replaceState(null, '', url); } catch { /* Preserve local navigation. */ }
  }
  for (const button of tabs) {
    const selected = button === tab;
    button.tabIndex = selected ? 0 : -1;
    button.setAttribute('aria-selected', String(selected));
    document.getElementById(button.getAttribute('aria-controls')).hidden = !selected;
  }
}
for (const [i, tab] of tabs.entries()) {
  tab.addEventListener('click', () => activate(tab, true));
  tab.addEventListener('keydown', event => {
    const next = { ArrowRight: i+1, ArrowLeft: i-1, Home: 0, End: tabs.length-1 }[event.key];
    if (next == null) return;
    event.preventDefault();
    const item = tabs[(next + tabs.length) % tabs.length];
    activate(item, true);
    item.focus();
  });
}
function selectLinkedTab() {
  const id = { '#preset': 'preset-tab', '#plate': 'plate-tab', '#cost': 'cost-tab' }[location.hash];
  if (id) {
    activate(document.getElementById(id));
    if (location.hash !== '#cost') one('#cost').scrollIntoView({ behavior: 'instant' });
  }
}
activate(one('#cost-tab'));
selectLinkedTab();
window.addEventListener('hashchange', selectLinkedTab);
one('a[href="#cost"]').addEventListener('click', () => activate(one('#cost-tab')));

const viewer = one('#photo-viewer');
const zoom = one('#photo-toggle');
const photo = one('#photo');
for (const link of all('[data-zoom]')) link.addEventListener('click', event => {
  if (!viewer.showModal || event.ctrlKey || event.metaKey || event.shiftKey || event.altKey) return;
  event.preventDefault();
  const label = link.querySelector('img')?.alt || (root.lang === 'en' ? link.dataset.captionEn : link.dataset.caption);
  one('#photo-title').textContent = label;
  photo.alt = label;
  photo.src = link.href;
  zoom.setAttribute('aria-pressed', 'false');
  viewer.showModal();
  zoom.parentElement.scrollTo(0,0);
});
zoom.addEventListener('click', () => {
  const full = zoom.getAttribute('aria-pressed') !== 'true';
  zoom.setAttribute('aria-pressed', String(full));
  const pane = zoom.parentElement;
  pane.scrollTo((pane.scrollWidth - pane.clientWidth) / 2, (pane.scrollHeight - pane.clientHeight) / 2);
});
one('#viewer-close').addEventListener('click', () => viewer.close());
viewer.addEventListener('click', event => { if (event.target === viewer) viewer.close(); });
root.classList.add('js');
