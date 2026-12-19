// Proceduralne, pikselowe krajobrazy jako tła kart instancji (gdy nie ma zrzutów z gry).
// Ten sam seed (id instancji) daje zawsze ten sam obraz.

const BIOMES = {
  plains: {
    sky: ['#5f9fe0', '#cfe8fb'], sun: '#fff3c4', clouds: true,
    layers: ['#a9c9c0', '#86b892', '#5f9b55', '#417d39'], top: '#79c04f', dirt: '#6e4a2f', leaves: '#2f6a2c',
  },
  desert: {
    sky: ['#e59a5c', '#fde6c4'], sun: '#fff6dc', clouds: false,
    layers: ['#ecd2a7', '#ddb57c', '#c99856', '#ab7a3e'], top: '#ead08e', dirt: '#b88a52', leaves: null,
  },
  snow: {
    sky: ['#7d9cc4', '#e8f0f9'], sun: '#ffffff', clouds: true,
    layers: ['#d5e0ec', '#b5c7da', '#8ea6bd', '#6a849e'], top: '#f6f9fc', dirt: '#77879a', leaves: '#2d5a49',
  },
  dusk: {
    sky: ['#2e1f52', '#f2925f'], sun: '#ffd27a', clouds: false,
    layers: ['#8d5a86', '#6a4275', '#4b2f5c', '#2e1d40'], top: '#4f8443', dirt: '#3a2733', leaves: '#2a4e2c',
  },
  night: {
    sky: ['#060b1f', '#25386a'], sun: '#e7ecf8', clouds: false, stars: true,
    layers: ['#2a3a62', '#1f2e52', '#172442', '#0f182f'], top: '#2b6036', dirt: '#251d17', leaves: '#163a22',
  },
  cherry: {
    sky: ['#86c3f2', '#ffe8f2'], sun: '#fff8e6', clouds: true,
    layers: ['#f2c6d8', '#e39cbc', '#88b98a', '#4f8d47'], top: '#7cc25a', dirt: '#6e4a2f', leaves: '#f4a6c6',
  },
};
const BIOME_KEYS = Object.keys(BIOMES);

function hashString(s) {
  let h = 2166136261;
  for (const c of s) h = Math.imul(h ^ c.codePointAt(0), 16777619);
  return h >>> 0;
}

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function mix(a, b, t) {
  const p = (h) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
  const [x, y] = [p(a), p(b)];
  return `rgb(${x.map((v, i) => Math.round(v + (y[i] - v) * t)).join(',')})`;
}

const cache = new Map();

export function biomeFor(seed) {
  return BIOME_KEYS[Math.floor(rng(hashString(seed) ^ 0x9e3779b9)() * BIOME_KEYS.length)];
}

export function landscape(seed, w = 960, h = 540) {
  const key = `${seed}:${w}x${h}`;
  if (cache.has(key)) return cache.get(key);

  const rand = rng(hashString(seed));
  const b = BIOMES[biomeFor(seed)];
  const u = Math.round(w / 80); // rozmiar „bloku”
  const cols = Math.ceil(w / u);
  const cv = document.createElement('canvas');
  cv.width = w;
  cv.height = h;
  const g = cv.getContext('2d');

  // Niebo w schodkowych pasach
  const bands = 10;
  for (let i = 0; i < bands; i++) {
    g.fillStyle = mix(b.sky[0], b.sky[1], i / (bands - 1));
    g.fillRect(0, Math.floor((h * 0.75 * i) / bands), w, Math.ceil((h * 0.75) / bands) + 1);
  }
  g.fillStyle = b.sky[1];
  g.fillRect(0, Math.floor(h * 0.75), w, h);

  if (b.stars) {
    g.fillStyle = 'rgba(255,255,255,0.85)';
    for (let i = 0; i < 70; i++) {
      const s = rand() < 0.2 ? u / 2 : u / 4;
      g.fillRect(Math.floor(rand() * w), Math.floor(rand() * h * 0.5), s, s);
    }
  }

  // Słońce / księżyc
  const sx = Math.floor((0.55 + rand() * 0.25) * cols) * u;
  const sy = Math.floor((0.08 + rand() * 0.12) * (h / u)) * u;
  g.fillStyle = b.sun;
  g.globalAlpha = 0.35;
  g.fillRect(sx - u, sy - u, u * 8, u * 8);
  g.globalAlpha = 1;
  g.fillRect(sx, sy, u * 6, u * 6);

  if (b.clouds) {
    g.fillStyle = 'rgba(255,255,255,0.88)';
    for (let i = 0; i < 4; i++) {
      const cx = Math.floor(rand() * cols) * u;
      const cy = Math.floor((0.06 + rand() * 0.22) * (h / u)) * u;
      const cw = 4 + Math.floor(rand() * 6);
      g.fillRect(cx + u, cy, (cw - 2) * u, u);
      g.fillRect(cx, cy + u, cw * u, u);
    }
  }

  // Warstwy wzgórz: od dalekich (jasnych) do bliskich
  b.layers.forEach((color, li) => {
    const near = li === b.layers.length - 1;
    const base = h * (0.42 + li * 0.13);
    let y = base + (rand() - 0.5) * 6 * u;
    let dir = 0;
    for (let c = 0; c < cols; c++) {
      if (rand() < 0.35) dir = Math.floor(rand() * 3) - 1;
      y = Math.max(base - 6 * u, Math.min(base + 4 * u, y + dir * u));
      const top = Math.round(y / u) * u;
      const x = c * u;
      g.fillStyle = color;
      g.fillRect(x, top, u, h - top);
      if (near) {
        g.fillStyle = b.dirt;
        g.fillRect(x, top + u, u, h - top - u);
        g.fillStyle = b.top;
        g.fillRect(x, top, u, u);
        if (rand() < 0.5) g.fillRect(x, top + u, u, u / 2);
        if (b.leaves && rand() < 0.07 && c > 1 && c < cols - 2) {
          const th = 3 + Math.floor(rand() * 2);
          g.fillStyle = '#6b4a2b';
          g.fillRect(x, top - th * u, u, th * u);
          g.fillStyle = b.leaves;
          g.fillRect(x - u * 2, top - (th + 2) * u, u * 5, u * 2);
          g.fillRect(x - u, top - (th + 3) * u, u * 3, u);
        }
      } else {
        // Delikatna mgiełka oddalenia
        g.fillStyle = 'rgba(255,255,255,0.04)';
        g.fillRect(x, top, u, u);
      }
    }
  });

  const url = cv.toDataURL('image/png');
  cache.set(key, url);
  return url;
}
