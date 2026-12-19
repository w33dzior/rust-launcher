import { landscape } from './art.js';
import { RANGES, compute, dayBars, hourBars, instanceRows, fmtHours } from './stats.js';

// ---------- Most do Rusta (albo dane przykładowe w zwykłej przeglądarce) ----------
const T = window.__TAURI__;
const invoke = T ? T.core.invoke : mockInvoke;
const listen = T ? T.event.listen : () => {};
const win = T ? T.window.getCurrentWindow() : null;

const S = {
  view: 'home',
  tab: 'overview',
  status: { account: null, busy: false, running: null, version: '' },
  instances: [],
  selected: null,
  covers: new Map(),
  log: [],
  progress: null,
  // Przeglądarka modów
  mods: { target: null, query: '', category: '', sort: 'relevance', offset: 0, res: null, loading: false, error: '', installing: new Set() },
  // Mody zainstalowane w otwartej instancji
  instMods: null,
  // Historia sesji do statystyk
  sessions: [],
  statsRange: '30',
};

const CATEGORIES = [
  ['', 'Wszystkie'],
  ['optimization', 'Optymalizacja'],
  ['utility', 'Narzędzia'],
  ['decoration', 'Dekoracje'],
  ['adventure', 'Przygoda'],
  ['technology', 'Technologia'],
  ['magic', 'Magia'],
  ['worldgen', 'Generowanie świata'],
  ['mobs', 'Moby'],
  ['storage', 'Przechowywanie'],
  ['equipment', 'Ekwipunek'],
  ['food', 'Jedzenie'],
  ['transportation', 'Transport'],
  ['game-mechanics', 'Mechanika gry'],
  ['library', 'Biblioteki'],
];
const SORTS = [['relevance', 'Trafność'], ['downloads', 'Pobrania'], ['follows', 'Obserwujący'], ['updated', 'Ostatnio zaktualizowane'], ['newest', 'Najnowsze']];

const $ = (sel, el = document) => el.querySelector(sel);
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

const ICON = {
  back: '<svg viewBox="0 0 24 24"><path d="M19 12H5M11 18l-6-6 6-6"/></svg>',
  grid: '<svg viewBox="0 0 24 24"><circle cx="6" cy="6" r="1.6"/><circle cx="12" cy="6" r="1.6"/><circle cx="18" cy="6" r="1.6"/><circle cx="6" cy="12" r="1.6"/><circle cx="12" cy="12" r="1.6"/><circle cx="18" cy="12" r="1.6"/><circle cx="6" cy="18" r="1.6"/><circle cx="12" cy="18" r="1.6"/><circle cx="18" cy="18" r="1.6"/></svg>',
  plus: '<svg viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></svg>',
  sliders: '<svg viewBox="0 0 24 24"><path d="M4 7h10M18 7h2M4 17h4M12 17h8"/><circle cx="16" cy="7" r="2"/><circle cx="10" cy="17" r="2"/></svg>',
  folder: '<svg viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2Z"/></svg>',
};

// ---------- Formatowanie ----------
const loaderName = (l) => (l === 'fabric' ? 'Fabric' : 'Vanilla');
const title = (i) => (i.loader === 'fabric' ? `${i.mc_version} Fabric` : i.mc_version);

function fmtDuration(secs) {
  if (!secs) return '0 min';
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  if (h === 0) return m === 0 ? 'poniżej minuty' : `${m} min`;
  return m ? `${h} h ${m} min` : `${h} h`;
}
function fmtAgo(ts) {
  if (!ts) return 'jeszcze nie';
  const d = new Date(ts * 1000);
  const days = Math.floor((startOfDay(new Date()) - startOfDay(d)) / 86400000);
  if (days <= 0) return 'dziś';
  if (days === 1) return 'wczoraj';
  if (days < 7) return `${days} dni temu`;
  return d.toLocaleDateString('pl-PL', { day: 'numeric', month: 'long', year: 'numeric' });
}
const startOfDay = (d) => new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime();
const fmtDate = (ts) => new Date(ts * 1000).toLocaleDateString('pl-PL', { day: 'numeric', month: 'long', year: 'numeric' });

function cover(inst, w = 960, h = 540) {
  return S.covers.get(inst.id) || landscape(inst.id, w, h);
}

async function loadCovers() {
  await Promise.all(
    S.instances.map(async (i) => {
      if (S.covers.has(i.id)) return;
      try {
        const c = await invoke('instance_cover', { id: i.id });
        if (c) S.covers.set(i.id, c);
      } catch { /* brak zrzutów – zostaje krajobraz */ }
    }),
  );
}

// ---------- Tło z płynnym przejściem ----------
let bgFront = 0;
let bgUrl = '';
function setBackground(url) {
  if (url === bgUrl) return;
  bgUrl = url;
  const layers = document.querySelectorAll('.bg-img');
  bgFront = 1 - bgFront;
  layers[bgFront].style.backgroundImage = url ? `url("${url}")` : 'none';
  layers[bgFront].classList.add('on');
  layers[1 - bgFront].classList.remove('on');
}

// ---------- Renderowanie ----------
function selectedInstance() {
  return S.instances.find((i) => i.id === S.selected) || S.instances[0] || null;
}

function playButton(inst, big = true) {
  const st = S.status;
  const cls = `btn primary ${big ? 'big' : ''}`;
  if (!st.account) return `<button class="${cls}" data-action="login">Zaloguj się, żeby grać</button>`;
  if (st.running === inst.id) return `<button class="btn ${big ? 'big' : ''} running" disabled>W grze</button>`;
  if (st.busy) return `<button class="${cls}" disabled>Przygotowuję…</button>`;
  if (st.running) return `<button class="${cls}" disabled>Gra już działa</button>`;
  return `<button class="${cls}" data-action="launch" data-id="${esc(inst.id)}">Graj</button>`;
}

function card(inst, on) {
  const badge = inst.loader === 'fabric' ? '<span class="badge fabric">Fabric</span>' : '';
  return `<button class="card ${on ? 'on' : ''}" data-action="select" data-id="${esc(inst.id)}"
      style="background-image:url('${cover(inst, 540, 360)}')" title="${esc(inst.name)}">
    ${badge}
    <span class="c-title">${esc(title(inst))}<span class="c-sub">${esc(inst.name)}</span></span>
  </button>`;
}

function viewHome() {
  const inst = selectedInstance();
  if (!inst) {
    setBackground(landscape('rust-launcher-welcome'));
    return `<section class="home">
      <div class="hero">
        <h1>Twoja pierwsza gra</h1>
        <p class="sub">Utwórz instancję: wybierz wersję Minecrafta i zdecyduj, czy chcesz grać z modami (Fabric).</p>
        <div class="hero-actions"><button class="btn primary big" data-action="new">Nowa instancja</button></div>
      </div>
      <div class="strip">${tileNew()}</div>
    </section>`;
  }
  setBackground(cover(inst));
  const top = S.instances.slice(0, 3);
  if (!top.find((i) => i.id === inst.id)) top[2] = inst;
  const meta = inst.last_played
    ? `Czas gry: ${fmtDuration(inst.playtime_secs)}. Ostatnio: ${fmtAgo(inst.last_played)}.`
    : 'Jeszcze nie grano w tej instancji.';
  return `<section class="home">
    <div class="hero">
      <h1>${esc(title(inst))}</h1>
      <p class="sub">${esc(inst.name)}</p>
      <div class="hero-actions">
        ${playButton(inst)}
        <button class="icon-btn" data-action="open" data-id="${esc(inst.id)}" title="Szczegóły instancji" aria-label="Szczegóły instancji">${ICON.sliders}</button>
      </div>
      <p class="meta">${meta}</p>
    </div>
    <div class="strip">
      ${top.map((i) => card(i, i.id === inst.id)).join('')}
      <button class="tile" data-action="go" data-view="instances" title="Wszystkie instancje"><div>${ICON.grid}<span>Wszystkie</span></div></button>
      ${tileNew()}
    </div>
  </section>`;
}

const tileNew = () =>
  `<button class="tile" data-action="new" title="Nowa instancja"><div>${ICON.plus}<span>Nowa</span></div></button>`;

function viewInstances() {
  const inst = selectedInstance();
  if (inst) setBackground(cover(inst));
  const panel = inst
    ? `<aside class="panel">
        <div class="p-cover" style="background-image:url('${cover(inst, 640, 360)}')"></div>
        <h2>${esc(inst.name)}</h2>
        <div class="badges"><span class="badge">${esc(inst.mc_version)}</span><span class="badge ${inst.loader === 'fabric' ? 'fabric' : ''}">${loaderName(inst.loader)}</span></div>
        <dl class="facts">
          <dt>Czas gry</dt><dd>${fmtDuration(inst.playtime_secs)}</dd>
          <dt>Sesje</dt><dd>${inst.sessions}</dd>
          <dt>Ostatnio</dt><dd>${fmtAgo(inst.last_played)}</dd>
          ${inst.loader_version ? `<dt>Fabric Loader</dt><dd>${esc(inst.loader_version)}</dd>` : ''}
        </dl>
        <div class="actions">${playButton(inst, false)}<button class="btn" data-action="open" data-id="${esc(inst.id)}">Szczegóły</button></div>
      </aside>`
    : `<aside class="panel"><p class="empty-note">Nie masz jeszcze instancji. Utwórz pierwszą przyciskiem „Nowa”.</p></aside>`;
  return `<section class="page">
    <button class="back" data-action="go" data-view="home">${ICON.back} Wróć do głównej</button>
    <h1>Instancje</h1>
    <p class="lead">Każda instancja to osobna gra z własną wersją, modami, światami i ustawieniami.</p>
    <div class="split">
      <div class="grid">${S.instances.map((i) => card(i, inst && i.id === inst.id)).join('')}${tileNew()}</div>
      ${panel}
    </div>
  </section>`;
}

function viewInstance() {
  const inst = selectedInstance();
  if (!inst) {
    S.view = 'instances';
    return viewInstances();
  }
  setBackground(cover(inst));
  const desc = inst.loader === 'fabric'
    ? `Minecraft ${inst.mc_version} z Fabric Loader ${inst.loader_version ?? ''}. Mody wrzucasz do folderu „mods” tej instancji.`
    : `Minecraft ${inst.mc_version} bez modów.`;
  const tabList = [['overview', 'Przegląd'], ...(inst.loader === 'fabric' ? [['mods', 'Mody']] : []), ['logs', 'Logi'], ['settings', 'Ustawienia']];
  if (!tabList.some(([k]) => k === S.tab)) S.tab = 'overview';
  const tabs = tabList
    .map(([k, l]) => `<button class="${S.tab === k ? 'on' : ''}" data-action="tab" data-tab="${k}">${l}</button>`)
    .join('');
  let body = '';
  if (S.tab === 'overview') {
    const avg = inst.sessions ? Math.round(inst.playtime_secs / inst.sessions) : 0;
    body = `<div class="box">
      <h3>Przegląd</h3>
      <p class="hint">Historia grania w ${esc(inst.name)}</p>
      <div class="stats">
        <div class="stat"><div class="k">Czas gry</div><div class="v">${fmtDuration(inst.playtime_secs)}</div></div>
        <div class="stat"><div class="k">Sesje</div><div class="v">${inst.sessions}</div></div>
        <div class="stat"><div class="k">Średnio na sesję</div><div class="v">${fmtDuration(avg)}</div></div>
        <div class="stat"><div class="k">Ostatnio grano</div><div class="v">${fmtAgo(inst.last_played)}</div></div>
        <div class="stat"><div class="k">Utworzono</div><div class="v" style="font-size:18px">${fmtDate(inst.created)}</div></div>
      </div>
      <h3 style="margin:24px 0 16px">Ostatnie 30 dni</h3>
      ${dayBars(compute(S.sessions, S.instances, '30', inst.id).days, 140)}
    </div>`;
  } else if (S.tab === 'mods') {
    body = `<div class="box tab-body">
      <div class="row" style="margin-bottom:14px"><div style="flex:1"><h3>Mody</h3><p class="hint" style="margin:0">Wyłączony mod zostaje w folderze, ale gra go nie wczytuje. Usunięte trafiają do „mods-usuniete”.</p></div>
      <button class="btn" data-action="folder-mods" data-id="${esc(inst.id)}">Otwórz folder</button>
      <button class="btn primary" data-action="browse-mods" data-id="${esc(inst.id)}">Dodaj mody</button></div>
      <div class="mod-list" id="inst-mods">${instModsHtml()}</div>
    </div>`;
  } else if (S.tab === 'logs') {
    body = `<div class="box tab-body">
      <div class="row" style="margin-bottom:12px"><div style="flex:1"><h3>Logi</h3><p class="hint" style="margin:0">Komunikaty launchera i gry z tej sesji.</p></div>
      <button class="btn" data-action="copy-log">Kopiuj</button></div>
      <pre class="log" id="log">${logHtml()}</pre>
    </div>`;
  } else {
    const ram = inst.ram_mb ?? 4096;
    body = `<div class="box">
      <div class="form">
        <div class="field"><label for="i-name">Nazwa</label><input id="i-name" class="input" value="${esc(inst.name)}" maxlength="60"></div>
        <div class="field">
          <label class="check"><input type="checkbox" id="i-ram-on" ${inst.ram_mb ? 'checked' : ''}> Własny przydział pamięci RAM</label>
          <div class="row" style="margin-top:10px"><input type="range" class="range" id="i-ram" min="1024" max="16384" step="512" value="${ram}" ${inst.ram_mb ? '' : 'disabled'}><span class="range-val" id="i-ram-val">${(ram / 1024).toFixed(1)} GB</span></div>
        </div>
        <div><button class="btn primary" data-action="save-instance" data-id="${esc(inst.id)}">Zapisz zmiany</button></div>
      </div>
      <div class="danger-zone">
        <h3>Usuń instancję</h3>
        <p class="hint">Folder instancji ze światami i modami trafi do folderu „usuniete” launchera, skąd można go odzyskać.</p>
        <button class="btn danger" data-action="delete" data-id="${esc(inst.id)}">Usuń „${esc(inst.name)}”</button>
      </div>
    </div>`;
  }
  return `<section class="page">
    <button class="back" data-action="go" data-view="instances">${ICON.back} Wróć do instancji</button>
    <div class="detail-head">
      <div><h1>${esc(inst.name)}</h1><p class="lead">${esc(desc)}</p></div>
      <div class="detail-actions">
        <button class="icon-btn" data-action="folder" data-id="${esc(inst.id)}" title="Otwórz folder instancji" aria-label="Otwórz folder instancji">${ICON.folder}</button>
        ${playButton(inst)}
      </div>
    </div>
    <div class="tabs">${tabs}</div>
    ${body}
  </section>`;
}

// ---------- Statystyki ----------
function viewStats() {
  const inst = selectedInstance();
  if (inst) setBackground(cover(inst));
  const r = S.statsRange;
  const st = compute(S.sessions, S.instances, r);
  const ranges = RANGES.map(
    ([k, l]) => `<button class="${r === k ? 'on' : ''}" data-action="stats-range" data-range="${k}" aria-pressed="${r === k}">${l}</button>`,
  ).join('');
  const dayTitle = r === 'all' ? 'Czas gry dziennie, ostatnie 90 dni' : 'Czas gry dziennie';
  const note = st.hasHistory
    ? ''
    : `<p class="hint">Wykresy zapełnią się po pierwszej sesji w tej wersji launchera. Wcześniejszy czas gry jest wliczony w „Cały czas”.</p>`;
  return `<section class="page">
    <h1>Statystyki</h1>
    <div class="stats-head">
      <p class="lead">Ile i kiedy grasz, we wszystkich instancjach.</p>
      <div class="seg-tabs" role="group" aria-label="Zakres czasu">${ranges}</div>
    </div>
    ${note}
    <div class="stat-tiles">
      <div class="stat hero"><div class="k">Czas gry</div><div class="v">${fmtHours(st.total)}</div></div>
      <div class="stat"><div class="k">Sesje</div><div class="v">${st.sessions}</div></div>
      <div class="stat"><div class="k">Średnia sesja</div><div class="v">${fmtHours(st.avg)}</div></div>
      <div class="stat"><div class="k">Najdłuższa sesja</div><div class="v">${fmtHours(st.longest)}</div></div>
      <div class="stat"><div class="k">Dni z grą</div><div class="v">${st.daysPlayed}</div></div>
      <div class="stat"><div class="k">Seria dni z rzędu</div><div class="v">${st.streak}</div></div>
    </div>
    <div class="box chart-box">
      <h3>${dayTitle}</h3>
      ${dayBars(st.days, 190)}
    </div>
    <div class="stats-grid">
      <div class="box chart-box"><h3>Instancje</h3><p class="hint">Czas gry w każdej instancji</p>${instanceRows(st.instances)}</div>
      <div class="box chart-box"><h3>Pora dnia</h3><p class="hint">O której godzinie grasz najczęściej</p>${hourBars(st.hours)}</div>
    </div>
  </section>`;
}

async function refreshSessions() {
  try {
    S.sessions = await invoke('get_sessions');
  } catch {
    S.sessions = [];
  }
}

// ---------- Mody ----------
const fabricInstances = () => S.instances.filter((i) => i.loader === 'fabric');
const fmtCount = (n) =>
  n >= 1e6 ? `${(n / 1e6).toFixed(1).replace('.', ',')} mln` : n >= 1e3 ? `${Math.round(n / 1e3)} tys.` : String(n);

function modsTarget() {
  const list = fabricInstances();
  let t = list.find((i) => i.id === S.mods.target);
  if (!t) {
    const sel = selectedInstance();
    t = sel && sel.loader === 'fabric' ? sel : list[0];
    S.mods.target = t?.id ?? null;
  }
  return t ?? null;
}

function viewMods() {
  const target = modsTarget();
  if (target) setBackground(cover(target));
  if (!target) {
    return `<section class="page">
      <h1>Mody</h1>
      <p class="lead">Mody instalujesz do instancji z Fabric. Nie masz jeszcze takiej instancji.</p>
      <div class="box empty-mods">
        <h3>Utwórz instancję z Fabric</h3>
        <p class="hint">W oknie nowej instancji wybierz wersję gry i zaznacz „Fabric”. Potem wróć tutaj i wybierz mody.</p>
        <button class="btn primary" data-action="new">Nowa instancja</button>
      </div>
    </section>`;
  }
  const m = S.mods;
  const options = fabricInstances()
    .map((i) => `<option value="${esc(i.id)}" ${i.id === target.id ? 'selected' : ''}>${esc(i.name)} (${esc(i.mc_version)})</option>`)
    .join('');
  const cats = CATEGORIES.map(
    ([k, l]) => `<button class="${m.category === k ? 'on' : ''}" data-action="mod-cat" data-cat="${k}">${l}</button>`,
  ).join('');
  const sorts = SORTS.map(([k, l]) => `<option value="${k}" ${m.sort === k ? 'selected' : ''}>${l}</option>`).join('');
  return `<section class="page">
    <h1>Mody</h1>
    <p class="lead">Mody z Modrinth zgodne z wybraną instancją. Wymagane biblioteki, np. Fabric API, launcher doinstaluje sam.</p>
    <div class="mods-bar">
      <label class="target">Instaluj do <select class="select" id="m-target">${options}</select></label>
      <div class="search"><svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>
        <input class="input" id="m-query" placeholder="Szukaj modów, np. Sodium" value="${esc(m.query)}" autocomplete="off"></div>
      <select class="select sort" id="m-sort" aria-label="Sortowanie">${sorts}</select>
    </div>
    <div class="mods-layout">
      <nav class="cats" aria-label="Kategorie">${cats}</nav>
      <div class="mod-results" id="mod-results">${modResultsHtml()}</div>
    </div>
  </section>`;
}

function modResultsHtml() {
  const m = S.mods;
  if (m.error) return `<p class="empty-note">Nie udało się pobrać listy z Modrinth: ${esc(m.error)}</p>`;
  if (!m.res) return `<p class="empty-note">Ładowanie modów…</p>`;
  const hits = m.res.hits ?? [];
  if (!hits.length) return `<p class="empty-note">Brak modów dla tej wersji gry. Zmień wyszukiwanie albo kategorię.</p>`;
  const installed = new Set(m.res.installed ?? []);
  const cards = hits
    .map((h) => {
      const isIn = installed.has(h.project_id);
      const busy = m.installing.has(h.project_id);
      const btn = isIn
        ? `<button class="btn small done" disabled>Zainstalowany</button>`
        : busy
          ? `<button class="btn small" disabled>Instaluję…</button>`
          : `<button class="btn small primary" data-action="mod-install" data-pid="${esc(h.project_id)}" data-title="${esc(h.title)}">Zainstaluj</button>`;
      const icon = h.icon_url
        ? `<img class="mod-icon" src="${esc(h.icon_url)}" alt="" loading="lazy">`
        : `<div class="mod-icon blank">${esc((h.title || '?')[0])}</div>`;
      return `<article class="mod">
        ${icon}
        <div class="mod-body">
          <h3>${esc(h.title)}</h3>
          <p class="by">${esc(h.author)} · ${fmtCount(h.downloads)} pobrań</p>
          <p class="desc">${esc(h.description)}</p>
        </div>
        <div class="mod-side">${btn}<button class="link" data-action="open-url" data-url="https://modrinth.com/mod/${esc(h.slug)}">Strona moda</button></div>
      </article>`;
    })
    .join('');
  const total = m.res.total_hits ?? 0;
  const page = Math.floor(m.offset / 24) + 1;
  const pages = Math.max(1, Math.ceil(total / 24));
  return `${cards}
    <div class="pager">
      <button class="btn small" data-action="mod-page" data-dir="-1" ${page <= 1 ? 'disabled' : ''}>Poprzednia</button>
      <span>Strona ${page} z ${pages}</span>
      <button class="btn small" data-action="mod-page" data-dir="1" ${page >= pages ? 'disabled' : ''}>Następna</button>
    </div>`;
}

let searchSeq = 0;
async function runModSearch() {
  const m = S.mods;
  const target = modsTarget();
  if (!target) return;
  const seq = ++searchSeq;
  m.error = '';
  m.res = null;
  const box = $('#mod-results');
  if (box) box.innerHTML = modResultsHtml();
  try {
    const res = await invoke('search_mods', { id: target.id, query: m.query, category: m.category || null, sort: m.sort, offset: m.offset });
    if (seq !== searchSeq) return;
    m.res = res;
  } catch (e) {
    if (seq !== searchSeq) return;
    m.error = String(e);
  }
  const el = $('#mod-results');
  if (el) {
    el.innerHTML = modResultsHtml();
    el.scrollTop = 0;
  }
}

async function installMod(pid, title, instId) {
  const m = S.mods;
  m.installing.add(pid);
  if ($('#mod-results')) $('#mod-results').innerHTML = modResultsHtml();
  try {
    const titles = await invoke('install_mod', { id: instId, projectId: pid });
    const extra = titles.filter((t) => t !== title);
    toast(`Zainstalowano ${title}${extra.length ? ` oraz ${extra.join(', ')}` : ''}.`, 'ok');
    if (m.res && m.target === instId) m.res.installed = [...(m.res.installed ?? []), pid];
  } catch (e) {
    toast(String(e));
  }
  m.installing.delete(pid);
  if ($('#mod-results')) $('#mod-results').innerHTML = modResultsHtml();
  if (S.view === 'instance' && S.tab === 'mods') loadInstMods();
}

async function loadInstMods() {
  const inst = selectedInstance();
  if (!inst) return;
  try {
    S.instMods = await invoke('list_mods', { id: inst.id });
  } catch (e) {
    S.instMods = [];
    toast(String(e));
  }
  const el = $('#inst-mods');
  if (el) el.innerHTML = instModsHtml();
}

function instModsHtml() {
  const list = S.instMods;
  if (!list) return `<p class="empty-note">Ładowanie…</p>`;
  if (!list.length) return `<p class="empty-note">Ta instancja nie ma jeszcze modów.</p>`;
  return list
    .map((mod) => {
      const icon = mod.icon_url
        ? `<img class="mod-icon sm" src="${esc(mod.icon_url)}" alt="" loading="lazy">`
        : `<div class="mod-icon sm blank">${esc(mod.title[0] ?? '?')}</div>`;
      const sub = [mod.version_number, mod.dependency ? 'wymagany przez inny mod' : null, mod.project_id ? null : 'dodany ręcznie']
        .filter(Boolean)
        .join(' · ');
      return `<div class="mod-row ${mod.enabled ? '' : 'off'}">
        ${icon}
        <div class="mod-body"><b>${esc(mod.title)}</b><span>${esc(sub)}</span></div>
        <label class="switch" title="${mod.enabled ? 'Wyłącz mod' : 'Włącz mod'}">
          <input type="checkbox" data-action="mod-toggle" data-file="${esc(mod.filename)}" ${mod.enabled ? 'checked' : ''}><i></i>
        </label>
        <button class="icon-btn" data-action="mod-remove" data-file="${esc(mod.filename)}" data-title="${esc(mod.title)}" title="Usuń mod" aria-label="Usuń ${esc(mod.title)}">
          <svg viewBox="0 0 24 24"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3"/></svg>
        </button>
      </div>`;
    })
    .join('');
}

function logHtml() {
  return S.log
    .slice(-800)
    .map((l) => {
      const cls = l.startsWith('BŁĄD') ? 'err' : l.startsWith('Zalogowano') || l.startsWith('Uruchamiam') ? 'ok' : '';
      return cls ? `<span class="${cls}">${esc(l)}</span>` : esc(l);
    })
    .join('\n');
}

function renderAccount() {
  const a = S.status.account;
  const el = $('#account');
  if (!a) {
    el.innerHTML = `<button class="login-btn" data-action="login" ${S.status.busy ? 'disabled' : ''}>Zaloguj się</button>`;
    return;
  }
  el.innerHTML = `<button class="avatar-btn" data-action="settings" title="Konto i ustawienia">
    <canvas class="avatar" id="avatar" width="8" height="8"></canvas><span class="avatar-name">${esc(a.name)}</span></button>`;
  drawHead($('#avatar'), a.uuid);
}

let skinCache = {};
async function drawHead(canvas, uuid) {
  const g = canvas.getContext('2d');
  g.fillStyle = '#2a3248';
  g.fillRect(0, 0, 8, 8);
  try {
    if (!(uuid in skinCache)) skinCache[uuid] = await invoke('skin_url', { uuid });
    const url = skinCache[uuid];
    if (!url) return;
    const img = new Image();
    img.onload = () => {
      g.imageSmoothingEnabled = false;
      g.drawImage(img, 8, 8, 8, 8, 0, 0, 8, 8); // twarz
      g.drawImage(img, 40, 8, 8, 8, 0, 0, 8, 8); // nakrycie głowy
    };
    img.src = url;
  } catch { /* zostaje szare tło */ }
}

function render() {
  document.body.classList.toggle('dim', S.view !== 'home');
  document.querySelectorAll('.nav button').forEach((b) => {
    b.classList.toggle('on', b.dataset.view === S.view || (S.view === 'instance' && b.dataset.view === 'instances'));
  });
  const v = S.view === 'home' ? viewHome() : S.view === 'instances' ? viewInstances() : S.view === 'mods' ? viewMods() : S.view === 'stats' ? viewStats() : viewInstance();
  $('#view').innerHTML = v;
  renderAccount();
  const log = $('#log');
  if (log) log.scrollTop = log.scrollHeight;
}

function renderProgress() {
  const p = S.progress;
  const el = $('#progress');
  el.hidden = !p;
  if (!p) return;
  $('.p-label', el).textContent = p.label;
  $('.p-bar i', el).style.width = `${Math.round(p.frac * 100)}%`;
}

function toast(text, kind = 'err') {
  const t = document.createElement('div');
  t.className = `toast ${kind}`;
  t.innerHTML = `<b>${kind === 'err' ? 'Błąd' : 'Gotowe'}:</b> ${esc(text)}`;
  $('#toasts').append(t);
  setTimeout(() => t.remove(), kind === 'err' ? 9000 : 4000);
}

// ---------- Okna dialogowe ----------
function modal(html, onMount) {
  const root = $('#modal-root');
  root.innerHTML = `<div class="overlay" data-action="close-modal-bg"><div class="dialog" role="dialog" aria-modal="true">${html}</div></div>`;
  onMount?.($('.dialog', root));
  $('.dialog input, .dialog select, .dialog button', root)?.focus();
}
const closeModal = () => ($('#modal-root').innerHTML = '');

async function openNew() {
  let loader = 'vanilla';
  modal(`<h2>Nowa instancja</h2>
    <p class="hint">Każda instancja ma własny folder na mody, światy i ustawienia.</p>
    <div class="form">
      <div class="field"><label for="n-name">Nazwa</label><input id="n-name" class="input" placeholder="Np. Survival z przyjaciółmi" maxlength="60"></div>
      <div class="field"><label for="n-ver">Wersja gry</label>
        <select id="n-ver" class="select"><option>Ładowanie listy wersji…</option></select>
        <label class="check" style="margin-top:10px"><input type="checkbox" id="n-snap"> Pokaż snapshoty</label>
      </div>
      <div class="field"><label>Mody</label>
        <div class="seg">
          <button class="on" data-loader="vanilla"><b>Vanilla</b><span>Czysty Minecraft, bez modów</span></button>
          <button data-loader="fabric"><b>Fabric</b><span>Loader do modów, np. Sodium</span></button>
        </div>
      </div>
    </div>
    <div class="error" id="n-err" hidden></div>
    <div class="buttons"><button class="btn" data-action="close-modal">Anuluj</button><button class="btn primary" id="n-create">Utwórz instancję</button></div>`,
  (d) => {
    const sel = $('#n-ver', d);
    const fill = async () => {
      try {
        const r = await invoke('list_versions', { snapshots: $('#n-snap', d).checked });
        sel.innerHTML = r.versions
          .map((v) => `<option value="${esc(v.id)}">${esc(v.id)}${v.kind === 'snapshot' ? ' (snapshot)' : ''}</option>`)
          .join('');
        sel.value = r.latest;
      } catch (e) {
        sel.innerHTML = '<option value="">Nie udało się pobrać listy</option>';
        showErr(String(e));
      }
    };
    const showErr = (m) => { const el = $('#n-err', d); el.hidden = !m; el.textContent = m; };
    fill();
    $('#n-snap', d).onchange = fill;
    d.querySelectorAll('.seg button').forEach((b) => {
      b.onclick = () => {
        loader = b.dataset.loader;
        d.querySelectorAll('.seg button').forEach((x) => x.classList.toggle('on', x === b));
      };
    });
    $('#n-create', d).onclick = async (ev) => {
      const btn = ev.currentTarget;
      if (!sel.value) return;
      btn.disabled = true;
      btn.textContent = 'Tworzę…';
      showErr('');
      try {
        const inst = await invoke('create_instance', { name: $('#n-name', d).value, mcVersion: sel.value, loader });
        closeModal();
        await refreshInstances();
        S.selected = inst.id;
        render();
        toast(`Utworzono „${inst.name}”. Kliknij „Graj”, żeby pobrać grę.`, 'ok');
      } catch (e) {
        showErr(String(e));
        btn.disabled = false;
        btn.textContent = 'Utwórz instancję';
      }
    };
  });
}

async function openSettings() {
  const s = await invoke('get_settings');
  const a = S.status.account;
  modal(`<h2>Ustawienia</h2>
    <p class="hint">Rust Launcher ${esc(S.status.version)}</p>
    <div class="section-title">Konto</div>
    <div class="row">
      ${a ? `<span style="flex:1">Zalogowano jako <b>${esc(a.name)}</b></span><button class="btn" data-action="logout">Wyloguj</button>`
          : `<span style="flex:1;color:var(--muted)">Nie jesteś zalogowany.</span><button class="btn primary" data-action="login">Zaloguj się</button>`}
    </div>
    <div class="section-title">Domyślna pamięć RAM</div>
    <div class="row"><input type="range" class="range" id="s-ram" min="1024" max="16384" step="512" value="${s.ram_mb}"><span class="range-val" id="s-ram-val">${(s.ram_mb / 1024).toFixed(1)} GB</span></div>
    <p class="hint" style="margin:8px 0 0">Większość wersji działa dobrze z 4–6 GB. Instancja może mieć własne ustawienie.</p>
    <div class="section-title">Pliki</div>
    <button class="btn" data-action="folder">Otwórz folder launchera</button>
    <details class="adv"><summary>Zaawansowane</summary>
      <div class="field"><label for="s-cid">Własny Client ID z Azure (puste = wbudowany)</label><input id="s-cid" class="input" value="${esc(s.client_id)}" placeholder="7031958b-2e6d-4288-a299-2600c3321ddc"></div>
    </details>
    <div class="buttons"><button class="btn" data-action="open-url" data-url="https://github.com/w33dzior/rust-launcher">GitHub</button><button class="btn primary" id="s-save">Zapisz</button></div>`,
  (d) => {
    const r = $('#s-ram', d);
    r.oninput = () => ($('#s-ram-val', d).textContent = `${(r.value / 1024).toFixed(1)} GB`);
    $('#s-save', d).onclick = async () => {
      await invoke('save_settings', { settings: { ...s, ram_mb: Number(r.value), client_id: $('#s-cid', d).value.trim() } });
      closeModal();
      toast('Zapisano ustawienia.', 'ok');
    };
  });
}

function showDevice(dev) {
  if (!dev) {
    if ($('#device-dialog')) closeModal();
    return;
  }
  modal(`<div id="device-dialog"><h2>Zaloguj się w przeglądarce</h2>
    <p class="hint">Otworzyliśmy stronę Microsoftu. Wpisz na niej ten kod i zaakceptuj logowanie.</p>
    <div class="code">${esc(dev.code)}</div>
    <div class="buttons" style="justify-content:space-between">
      <button class="btn" data-action="cancel-login">Anuluj</button>
      <div class="row"><button class="btn" data-action="copy" data-text="${esc(dev.code)}">Kopiuj kod</button>
      <button class="btn primary" data-action="open-url" data-url="${esc(dev.uri)}">Otwórz stronę</button></div>
    </div></div>`);
}

function confirmDelete(inst) {
  modal(`<h2>Usunąć „${esc(inst.name)}”?</h2>
    <p class="hint">Instancja zniknie z launchera. Jej folder (światy, mody, zrzuty) zostanie przeniesiony do folderu „usuniete”, skąd możesz go odzyskać ręcznie.</p>
    <div class="buttons"><button class="btn" data-action="close-modal">Anuluj</button><button class="btn danger" id="d-ok">Usuń instancję</button></div>`,
  (d) => {
    $('#d-ok', d).onclick = async () => {
      try {
        await invoke('delete_instance', { id: inst.id });
        closeModal();
        S.covers.delete(inst.id);
        await refreshInstances();
        S.selected = S.instances[0]?.id ?? null;
        S.view = 'instances';
        render();
        toast(`Usunięto „${inst.name}”.`, 'ok');
      } catch (e) {
        closeModal();
        toast(String(e));
      }
    };
  });
}

// ---------- Akcje ----------
async function act(el) {
  const a = el.dataset.action;
  const id = el.dataset.id;
  switch (a) {
    case 'go':
      S.view = el.dataset.view;
      render();
      if (S.view === 'mods' && !S.mods.res) runModSearch();
      break;
    case 'select': S.selected = id; render(); break;
    case 'open': S.selected = id; S.view = 'instance'; S.tab = 'overview'; render(); break;
    case 'tab':
      S.tab = el.dataset.tab;
      if (S.tab === 'mods') S.instMods = null;
      render();
      if (S.tab === 'mods') loadInstMods();
      break;
    case 'stats-range': S.statsRange = el.dataset.range; render(); break;
    case 'mod-cat': S.mods.category = el.dataset.cat; S.mods.offset = 0; render(); runModSearch(); break;
    case 'mod-page': S.mods.offset = Math.max(0, S.mods.offset + Number(el.dataset.dir) * 24); runModSearch(); break;
    case 'mod-install': installMod(el.dataset.pid, el.dataset.title, S.mods.target); break;
    case 'browse-mods': S.mods.target = id; S.mods.offset = 0; S.mods.res = null; S.view = 'mods'; render(); runModSearch(); break;
    case 'folder-mods': invoke('open_folder', { id }).catch((e) => toast(String(e))); break;
    case 'mod-remove': {
      const inst = selectedInstance();
      try {
        await invoke('remove_mod', { id: inst.id, filename: el.dataset.file });
        toast(`Usunięto ${el.dataset.title}.`, 'ok');
        if (S.mods.target === inst.id) S.mods.res = null;
      } catch (e) { toast(String(e)); }
      loadInstMods();
      break;
    }
    case 'new': openNew(); break;
    case 'settings': openSettings(); break;
    case 'close-modal': closeModal(); break;
    case 'launch':
      try { await invoke('launch', { id }); } catch (e) { toast(String(e)); }
      break;
    case 'login':
      closeModal();
      try { await invoke('login'); } catch (e) { toast(String(e)); }
      break;
    case 'cancel-login': await invoke('cancel_login'); closeModal(); break;
    case 'logout': await invoke('logout'); closeModal(); break;
    case 'folder': invoke('open_folder', { id: id ?? null }).catch((e) => toast(String(e))); break;
    case 'open-url': invoke('open_url', { url: el.dataset.url }).catch((e) => toast(String(e))); break;
    case 'copy': navigator.clipboard.writeText(el.dataset.text); el.textContent = 'Skopiowano'; break;
    case 'copy-log': navigator.clipboard.writeText(S.log.join('\n')); toast('Skopiowano log do schowka.', 'ok'); break;
    case 'delete': confirmDelete(selectedInstance()); break;
    case 'save-instance': {
      const on = $('#i-ram-on').checked;
      try {
        await invoke('update_instance', { id, name: $('#i-name').value, ramMb: on ? Number($('#i-ram').value) : null });
        await refreshInstances();
        render();
        toast('Zapisano instancję.', 'ok');
      } catch (e) { toast(String(e)); }
      break;
    }
    case 'win-min': win?.minimize(); break;
    case 'win-max': win?.toggleMaximize(); break;
    case 'win-close': win?.close(); break;
  }
}

document.addEventListener('click', (ev) => {
  if (ev.target.dataset?.action === 'close-modal-bg') {
    if (!$('#device-dialog')) closeModal();
    return;
  }
  const el = ev.target.closest('[data-action]');
  if (el && !el.disabled) act(el);
});
document.addEventListener('dblclick', (ev) => {
  const card = ev.target.closest('.card');
  if (card) act(Object.assign(document.createElement('i'), { dataset: { action: 'open', id: card.dataset.id } }));
});
// Podpowiedzi nad słupkami wykresów
document.addEventListener('mouseover', (ev) => {
  const el = ev.target.closest('[data-tip]');
  const tip = $('#tip');
  if (!el) { tip.hidden = true; return; }
  tip.textContent = el.dataset.tip;
  tip.hidden = false;
  const r = el.getBoundingClientRect();
  const w = tip.offsetWidth;
  tip.style.left = `${Math.min(window.innerWidth - w - 8, Math.max(8, r.left + r.width / 2 - w / 2))}px`;
  tip.style.top = `${Math.max(8, r.top - tip.offsetHeight - 8)}px`;
});
document.addEventListener('mouseleave', () => ($('#tip').hidden = true));

let queryTimer;
document.addEventListener('change', (ev) => {
  const t = ev.target;
  if (t.id === 'm-target') { S.mods.target = t.value; S.mods.offset = 0; render(); runModSearch(); }
  if (t.id === 'm-sort') { S.mods.sort = t.value; S.mods.offset = 0; runModSearch(); }
  if (t.dataset?.action === 'mod-toggle') {
    const inst = selectedInstance();
    invoke('set_mod_enabled', { id: inst.id, filename: t.dataset.file, enabled: t.checked })
      .catch((e) => toast(String(e)))
      .finally(loadInstMods);
  }
});
document.addEventListener('input', (ev) => {
  if (ev.target.id === 'm-query') {
    S.mods.query = ev.target.value;
    S.mods.offset = 0;
    clearTimeout(queryTimer);
    queryTimer = setTimeout(runModSearch, 300);
  }
  if (ev.target.id === 'i-ram') $('#i-ram-val').textContent = `${(ev.target.value / 1024).toFixed(1)} GB`;
  if (ev.target.id === 'i-ram-on') $('#i-ram').disabled = !ev.target.checked;
});
document.addEventListener('keydown', (ev) => {
  if (ev.key === 'Escape' && $('#modal-root').innerHTML && !$('#device-dialog')) closeModal();
});

// ---------- Dane i zdarzenia ----------
async function refreshInstances() {
  S.instances = await invoke('list_instances');
  await loadCovers();
}

async function init() {
  S.status = await invoke('get_status');
  S.log = await invoke('get_log');
  await refreshInstances();
  await refreshSessions();
  S.selected = S.instances[0]?.id ?? null;
  if (location.hash === '#mody') S.view = 'mods';
  if (location.hash === '#statystyki') S.view = 'stats';
  render();
  if (S.view === 'mods') runModSearch();

  listen('status', (e) => { S.status = { ...S.status, ...e.payload }; render(); });
  listen('progress', (e) => { S.progress = e.payload; renderProgress(); });
  listen('device', (e) => showDevice(e.payload));
  listen('error', (e) => toast(e.payload));
  listen('instances-changed', async () => { await refreshInstances(); await refreshSessions(); render(); });
  listen('log', (e) => {
    S.log.push(e.payload);
    if (S.log.length > 5000) S.log.splice(0, 1000);
    const log = $('#log');
    if (log) {
      const stick = log.scrollTop + log.clientHeight >= log.scrollHeight - 30;
      log.innerHTML = logHtml();
      if (stick) log.scrollTop = log.scrollHeight;
    }
  });
}

init();

// ---------- Dane przykładowe do podglądu w przeglądarce (bez Tauri) ----------
function mockSessions(now) {
  // Przykładowa (zmyślona) historia tylko do podglądu wyglądu
  const ids = ['survival', 'survival', 'czysty-26', 'budowanie'];
  const out = [];
  let seed = 7;
  const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
  for (let d = 40; d >= 0; d--) {
    if (rnd() < 0.35) continue;
    const day = new Date(Date.now() - d * 86400000);
    const hour = rnd() < 0.7 ? 17 + Math.floor(rnd() * 5) : 10 + Math.floor(rnd() * 5);
    const start = Math.floor(new Date(day.getFullYear(), day.getMonth(), day.getDate(), hour, Math.floor(rnd() * 60)).getTime() / 1000);
    const end = Math.min(now, start + Math.floor((20 + rnd() * 160) * 60));
    if (end > start) out.push({ instance: ids[Math.floor(rnd() * ids.length)], start, end });
  }
  return out;
}

function mockInvoke(cmd, args) {
  const now = Math.floor(Date.now() / 1000);
  const data = {
    get_status: { account: { name: 'Steve', uuid: '' }, busy: false, running: null, version: '0.3.0' },
    get_log: ['Zalogowano jako Steve', 'Przygotowuję Survival (1.21.11 fabric)…', 'Uruchamiam fabric-loader-0.17.2-1.21.11 jako Steve…'],
    list_instances: [
      { id: 'survival', name: 'Survival z przyjaciółmi', mc_version: '1.21.11', loader: 'fabric', loader_version: '0.17.2', created: now - 86400 * 20, last_played: now - 3600, playtime_secs: 27 * 3600 + 900, sessions: 14 },
      { id: 'czysty-26', name: 'Czysty Minecraft', mc_version: '26.4.1', loader: 'vanilla', created: now - 86400 * 3, last_played: now - 86400, playtime_secs: 5400, sessions: 2 },
      { id: 'budowanie', name: 'Budowanie', mc_version: '1.20.1', loader: 'fabric', loader_version: '0.16.14', created: now - 86400 * 40, last_played: now - 86400 * 9, playtime_secs: 3 * 3600, sessions: 5 },
      { id: 'stara-beta', name: 'Nostalgia', mc_version: '1.8.9', loader: 'vanilla', created: now - 86400 * 60, last_played: null, playtime_secs: 0, sessions: 0 },
    ],
    instance_cover: null,
    list_versions: { latest: '26.4.1', versions: [{ id: '26.4.1', kind: 'release' }, { id: '1.21.11', kind: 'release' }] },
    get_settings: { ram_mb: 4096, client_id: '', show_snapshots: false, show_old: false },
    skin_url: null,
    get_sessions: mockSessions(now),
    list_mods: [
      { filename: 'sodium-fabric-0.6.13.jar', enabled: true, title: 'Sodium', project_id: 'AANobbMI', version_number: '0.6.13', icon_url: null, dependency: false },
      { filename: 'modmenu-17.0.1.jar', enabled: true, title: 'Mod Menu', project_id: 'mOgUt4GM', version_number: '17.0.1', icon_url: null, dependency: false },
      { filename: 'iris-1.8.jar.disabled', enabled: false, title: 'Iris Shaders', project_id: 'YL57xq9U', version_number: '1.8.12', icon_url: null, dependency: false },
      { filename: 'fabric-api-0.141.7.jar', enabled: true, title: 'Fabric API', project_id: 'P7dR8mSH', version_number: '0.141.7+1.21.11', icon_url: null, dependency: true },
    ],
    search_mods: { total_hits: 51, installed: ['AANobbMI'], hits: [
      { project_id: 'AANobbMI', slug: 'sodium', title: 'Sodium', author: 'jellysquid3', downloads: 68000000, description: 'The fastest and most compatible rendering optimization mod for Minecraft.' },
      { project_id: 'YL57xq9U', slug: 'iris', title: 'Iris Shaders', author: 'coderbot', downloads: 41000000, description: 'A modern shaders mod for Minecraft intended to be compatible with existing OptiFine shader packs.' },
      { project_id: 'gvQqBUqZ', slug: 'lithium', title: 'Lithium', author: 'jellysquid3', downloads: 39000000, description: 'No-compromises game logic optimization mod.' },
      { project_id: 'mOgUt4GM', slug: 'modmenu', title: 'Mod Menu', author: 'Prospector', downloads: 52000000, description: 'Adds a mod menu to view the list of mods you have installed.' },
    ] },
  };
  return Promise.resolve(structuredClone(data[cmd] ?? null));
}
