// Statystyki: liczone z historii sesji w lokalnej strefie czasowej, rysowane jako proste słupki HTML.

const DAY = 86400;
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);

export const RANGES = [
  ['7', '7 dni'],
  ['30', '30 dni'],
  ['90', '90 dni'],
  ['all', 'Cały czas'],
];

export function fmtHours(secs) {
  if (!secs) return '0 min';
  const h = Math.floor(secs / 3600);
  const m = Math.round((secs % 3600) / 60);
  if (h === 0) return m === 0 ? '< 1 min' : `${m} min`;
  return m ? `${h} h ${m} min` : `${h} h`;
}

const startOfDay = (ts) => {
  const d = new Date(ts * 1000);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime() / 1000;
};
const nextDay = (dayStart) => {
  const d = new Date(dayStart * 1000);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + 1).getTime() / 1000;
};

/** Rozkłada sesję na kawałki [od, do) przycięte do granic wyznaczanych przez `next`. */
function split(start, end, next) {
  const out = [];
  let t = start;
  while (t < end) {
    const b = Math.min(end, next(t));
    out.push([t, b]);
    t = b;
  }
  return out;
}
const nextHour = (t) => {
  const d = new Date(t * 1000);
  return new Date(d.getFullYear(), d.getMonth(), d.getDate(), d.getHours() + 1).getTime() / 1000;
};

/** Wszystko, czego potrzebuje strona statystyk, dla wybranego zakresu (i opcjonalnie jednej instancji). */
export function compute(sessions, instances, range, onlyId = null) {
  const now = Math.floor(Date.now() / 1000);
  const today = startOfDay(now);
  const days = range === 'all' ? 90 : Number(range);
  // Początek zakresu: północ (days-1) dni temu
  let from = today;
  for (let i = 1; i < days; i++) from = startOfDay(from - DAY / 2);
  const rangeFrom = range === 'all' ? 0 : from;

  const list = sessions.filter((s) => s.end > s.start && (!onlyId || s.instance === onlyId));
  const inRange = list
    .map((s) => ({ ...s, start: Math.max(s.start, rangeFrom), end: s.end }))
    .filter((s) => s.end > s.start);

  // Dni na wykresie (przy „Cały czas” ostatnie 90)
  const dayKeys = [];
  for (let d = from; d <= today; d = nextDay(d)) dayKeys.push(d);
  const perDay = new Map(dayKeys.map((d) => [d, 0]));
  const perHour = new Array(24).fill(0);
  const perInst = new Map();
  const playedDays = new Set();
  let total = 0;
  let longest = 0;

  for (const s of inRange) {
    const len = s.end - s.start;
    total += len;
    longest = Math.max(longest, len);
    perInst.set(s.instance, (perInst.get(s.instance) ?? 0) + len);
    for (const [a, b] of split(s.start, s.end, (t) => nextDay(startOfDay(t)))) {
      const day = startOfDay(a);
      playedDays.add(day);
      if (perDay.has(day)) perDay.set(day, perDay.get(day) + (b - a));
    }
    for (const [a, b] of split(s.start, s.end, nextHour)) perHour[new Date(a * 1000).getHours()] += b - a;
  }

  // Seria dni z rzędu, licząc od dziś (albo od wczoraj, jeśli dziś jeszcze nie grano)
  const allDays = new Set();
  for (const s of list) for (const [a] of split(s.start, s.end, (t) => nextDay(startOfDay(t)))) allDays.add(startOfDay(a));
  let streak = 0;
  let d = allDays.has(today) ? today : startOfDay(today - DAY / 2);
  while (allDays.has(d)) {
    streak++;
    d = startOfDay(d - DAY / 2);
  }

  // „Cały czas” obejmuje też granie sprzed zapisywania historii (sumy z instancji)
  const insts = onlyId ? instances.filter((i) => i.id === onlyId) : instances;
  let sessionsCount = inRange.length;
  if (range === 'all') {
    total = Math.max(total, insts.reduce((a, i) => a + (i.playtime_secs || 0), 0));
    sessionsCount = Math.max(sessionsCount, insts.reduce((a, i) => a + (i.sessions || 0), 0));
    for (const i of insts) perInst.set(i.id, Math.max(perInst.get(i.id) ?? 0, i.playtime_secs || 0));
  }

  return {
    total,
    sessions: sessionsCount,
    avg: sessionsCount ? Math.round(total / sessionsCount) : 0,
    longest,
    daysPlayed: playedDays.size,
    streak,
    days: dayKeys.map((k) => ({ day: k, secs: perDay.get(k) })),
    hours: perHour,
    instances: [...perInst.entries()]
      .map(([id, secs]) => ({ id, secs, name: instances.find((i) => i.id === id)?.name ?? 'Usunięta instancja' }))
      .filter((x) => x.secs > 0)
      .sort((a, b) => b.secs - a.secs),
    hasHistory: list.length > 0,
  };
}

/** Ładne wartości osi Y w godzinach. */
function axis(maxSecs) {
  const maxH = maxSecs / 3600;
  const steps = [0.25, 0.5, 1, 2, 3, 4, 6, 8, 12, 24];
  const step = steps.find((s) => maxH / s <= 4) ?? 24;
  const top = Math.max(step, Math.ceil(maxH / step) * step);
  const ticks = [];
  for (let v = 0; v <= top + 1e-9; v += step) ticks.push(v);
  return { top: top * 3600, ticks };
}
const tickLabel = (h) => (h === 0 ? '0' : h < 1 ? `${Math.round(h * 60)} min` : `${h} h`);

/** Wykres słupkowy (jedna seria). items: [{value, label, tip, axisLabel?}] */
export function bars(items, { height = 190, empty = 'Brak danych' } = {}) {
  const max = Math.max(0, ...items.map((i) => i.value));
  if (max === 0) return `<div class="chart-empty" style="height:${height}px">${esc(empty)}</div>`;
  const { top, ticks } = axis(max);
  const grid = ticks
    .map((t) => `<div class="g" style="bottom:${(t * 3600 / top) * 100}%"><span>${tickLabel(t)}</span></div>`)
    .join('');
  const cols = items
    .map((i) => {
      const pct = (i.value / top) * 100;
      return `<div class="col" data-tip="${esc(i.tip)}"><i style="height:${pct}%" class="${i.value ? '' : 'zero'}"></i></div>`;
    })
    .join('');
  const labels = items.map((i) => `<span>${esc(i.axisLabel ?? '')}</span>`).join('');
  return `<div class="chart">
    <div class="plot" style="height:${height}px">${grid}<div class="cols" style="--n:${items.length}">${cols}</div></div>
    <div class="xlabels" style="--n:${items.length}">${labels}</div>
  </div>`;
}

const dayFmt = new Intl.DateTimeFormat('pl-PL', { weekday: 'short', day: 'numeric', month: 'long' });
const shortFmt = new Intl.DateTimeFormat('pl-PL', { day: 'numeric', month: 'short' });

export function dayBars(days, height) {
  const every = days.length <= 7 ? 1 : days.length <= 31 ? 5 : 15;
  return bars(
    days.map((d, i) => ({
      value: d.secs,
      tip: `${dayFmt.format(new Date(d.day * 1000))}: ${fmtHours(d.secs)}`,
      axisLabel: (days.length - 1 - i) % every === 0 ? shortFmt.format(new Date(d.day * 1000)) : '',
    })),
    { height, empty: 'W tym okresie nie grano.' },
  );
}

export function hourBars(hours) {
  return bars(
    hours.map((secs, h) => ({
      value: secs,
      tip: `${h}:00–${h + 1}:00: ${fmtHours(secs)}`,
      axisLabel: h % 3 === 0 ? `${h}:00` : '',
    })),
    { height: 150, empty: 'W tym okresie nie grano.' },
  );
}

/** Poziome słupki instancji – nazwa i wartość w tekście, więc to jednocześnie tabela. */
export function instanceRows(rows) {
  if (!rows.length) return `<div class="chart-empty" style="height:120px">W tym okresie nie grano.</div>`;
  const max = rows[0].secs;
  return `<div class="hbars">${rows
    .map(
      (r) => `<div class="hrow" data-tip="${esc(r.name)}: ${fmtHours(r.secs)}">
        <span class="n">${esc(r.name)}</span>
        <span class="track"><i style="width:${Math.max(1.5, (r.secs / max) * 100)}%"></i></span>
        <span class="v">${fmtHours(r.secs)}</span>
      </div>`,
    )
    .join('')}</div>`;
}
