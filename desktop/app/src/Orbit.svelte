<script>
  // Orbit (Orbit board, FEATURES.md): the library as a constellation you can orbit, zoom and fly
  // through. Thumbnails are packed into texture atlases and drawn as one instanced batch per
  // atlas with WebGL2; positions are projected on the CPU so hover and depth sorting are cheap.
  // It only renders while the window is focused and visible (so never while a game is in front),
  // and not on battery unless allowed.
  import { convertFileSrc } from '@tauri-apps/api/core';
  import GameIcon from './GameIcon.svelte';
  import { formatDuration } from './format.js';
  import { settings } from './settings.svelte.js';

  let { clips, onopen, onlibrary } = $props();

  const SHAPES = [
    ['constellations', 'Constellations'],
    ['galaxy', 'Galaxy'],
    ['ring', 'Ring'],
    ['sphere', 'Sphere'],
    ['helix', 'Helix'],
  ];
  const PITCH = { constellations: 0.05, galaxy: 1.0, ring: 0.38, sphere: 0.25, helix: 0.12 };
  const CELL_W = 128;
  const CELL_H = 72;
  const ATLAS = 2048;
  const PER_ATLAS = Math.floor(ATLAS / CELL_W) * Math.floor(ATLAS / CELL_H);
  const R = 330;

  let canvas = $state();
  let stage = $state();
  let shape = $state('constellations');
  let query = $state('');
  let spin = $state(true);
  let zoomLabel = $state('100%');
  let hover = $state(null); // { clip, x, y, w }
  let labels = $state([]);
  // Hover popup sound: muted until you unmute; the wheel over the popup sets the volume.
  // Both last until the app closes.
  let popEl = $state();
  let popMuted = $state(true);
  let popVolume = $state(0.6);
  const inPop = (e) => {
    const r = popEl?.getBoundingClientRect();
    return r && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
  };

  const animate = $derived(settings.value?.orbit_animate ?? true);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Library search applies here too: title, game and tags.
  const items = $derived.by(() => {
    const q = query.trim().toLowerCase();
    return clips.filter((c) => c.thumb && (!q || c.title.toLowerCase().includes(q) || c.game.toLowerCase().includes(q) || (c.tags ?? []).some((t) => t.includes(q))));
  });
  const games = $derived([...new Set(items.map((c) => c.game))]);

  // Camera and animation state lives outside Svelte: it changes every frame.
  const cam = { yaw: 0.4, pitch: PITCH.constellations, zoom: 1, to: null };
  let morph = 1;
  let prevShape = 'constellations';
  let t = 0;
  let drag = null;
  let mouse = null;
  let dirty = true;
  let active = document.hasFocus() && !document.hidden;
  let charging = true;

  const rnd = (i, k) => {
    const v = Math.sin(i * 127.1 + k * 311.7) * 43758.5453;
    return v - Math.floor(v);
  };
  const ease = (x) => (x < 0.5 ? 4 * x * x * x : 1 - Math.pow(-2 * x + 2, 3) / 2);

  // Where clip i of n sits in each shape, in world units (about -1.5..1.5).
  function point(kind, i, n, gi, k, g) {
    switch (kind) {
      case 'ring': {
        const a = (i / n) * Math.PI * 2;
        const r = 1.4 + (rnd(i, 4) - 0.5) * 0.08;
        return [r * Math.cos(a), (rnd(i, 5) - 0.5) * 0.06, r * Math.sin(a)];
      }
      case 'galaxy': {
        const tt = Math.floor(i / 2) / Math.max(1, n / 2);
        const a = tt * Math.PI * 2.6 + (i % 2) * Math.PI;
        const r = 0.1 + 1.3 * Math.pow(tt, 0.8) + (rnd(i, 4) - 0.5) * 0.05;
        return [r * Math.cos(a), (rnd(i, 5) - 0.5) * 0.08 * (1.2 - tt), r * Math.sin(a)];
      }
      case 'sphere': {
        const kk = i + 0.5;
        const phi = Math.acos(1 - (2 * kk) / n);
        const th = Math.PI * (1 + Math.sqrt(5)) * kk;
        return [0.98 * Math.cos(th) * Math.sin(phi), 0.98 * Math.cos(phi), 0.98 * Math.sin(th) * Math.sin(phi)];
      }
      case 'helix': {
        const tt = i / n;
        const a = tt * Math.PI * 6 + (i % 2) * Math.PI;
        return [Math.cos(a) * 0.6, (tt - 0.5) * 2.0, Math.sin(a) * 0.6];
      }
      default: {
        // One cluster per game, spread on a sunflower pattern; each game's clips spiral out.
        const ga = gi * 2.39996;
        const gr = g > 1 ? 0.25 + 1.15 * Math.sqrt(gi / (g - 1)) : 0;
        const [cx, cy] = [Math.cos(ga) * gr * 1.15, Math.sin(ga) * gr * 0.62];
        const a = k * 2.4 + gi;
        const r = k === 0 ? 0 : 0.06 + 0.045 * Math.sqrt(k);
        return [cx + Math.cos(a) * r * 1.3, cy + Math.sin(a) * r, (rnd(i, 6) - 0.5) * 0.35];
      }
    }
  }

  // Precomputed targets for the current shape and the previous one (for the morph).
  let nodes = [];
  const born = new Map(); // path -> time it arrived (shooting star)
  let known = null;
  $effect(() => {
    const list = items;
    const g = games;
    const perGame = new Map();
    const now = performance.now();
    if (known) for (const c of list) if (!known.has(c.path)) born.set(c.path, now);
    known = new Set(clips.map((c) => c.path));
    nodes = list.map((c, i) => {
      const gi = g.indexOf(c.game);
      const k = perGame.get(gi) ?? 0;
      perGame.set(gi, k + 1);
      const at = {};
      for (const [id] of SHAPES) at[id] = point(id, i, list.length, gi, k, g.length);
      return { c, gi, at, atlas: -1, cell: 0 };
    });
    loadAtlases();
    dirty = true;
  });

  function pickShape(id) {
    if (id === shape) return;
    prevShape = shape;
    shape = id;
    morph = animate && !reduced ? 0 : 1;
    cam.to = { pitch: PITCH[id] };
    dirty = true;
  }

  // ---- WebGL ----
  let gl, prog, lineProg, quad, inst, lineBuf;
  const textures = [];
  const cellOf = new Map(); // thumb path -> [atlas, cell]

  function setup() {
    gl = canvas.getContext('webgl2', { alpha: true, premultipliedAlpha: true, antialias: true });
    if (!gl) return false;
    const vs = `#version 300 es
      layout(location=0) in vec2 corner;
      layout(location=1) in vec4 rect;   // x, y, w, h in pixels
      layout(location=2) in vec4 uv;     // u0, v0, u1, v1
      layout(location=3) in float alpha;
      uniform vec2 view;
      out vec2 vUv; out float vA; out vec2 vP; out vec2 vSize;
      void main() {
        vec2 p = rect.xy + (corner - 0.5) * rect.zw;
        vUv = mix(uv.xy, uv.zw, corner);
        vA = alpha; vP = corner * rect.zw; vSize = rect.zw;
        gl_Position = vec4(p / view * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0);
      }`;
    const fs = `#version 300 es
      precision mediump float;
      uniform sampler2D tex;
      in vec2 vUv; in float vA; in vec2 vP; in vec2 vSize;
      out vec4 o;
      void main() {
        // Rounded corners, about 6px.
        vec2 d = max(abs(vP - vSize * 0.5) - (vSize * 0.5 - 6.0), 0.0);
        float edge = clamp(6.0 - length(d), 0.0, 1.0);
        vec4 c = texture(tex, vUv);
        o = vec4(c.rgb, 1.0) * vA * edge;
      }`;
    const lvs = `#version 300 es
      layout(location=0) in vec2 p;
      uniform vec2 view;
      void main() { gl_Position = vec4(p / view * vec2(2.0, -2.0) + vec2(-1.0, 1.0), 0.0, 1.0); }`;
    const lfs = `#version 300 es
      precision mediump float;
      uniform vec4 color;
      out vec4 o;
      void main() { o = color; }`;
    prog = program(vs, fs);
    lineProg = program(lvs, lfs);
    quad = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([0, 0, 1, 0, 0, 1, 1, 1]), gl.STATIC_DRAW);
    inst = gl.createBuffer();
    lineBuf = gl.createBuffer();
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    return true;
  }

  function program(vs, fs) {
    const p = gl.createProgram();
    for (const [type, src] of [
      [gl.VERTEX_SHADER, vs],
      [gl.FRAGMENT_SHADER, fs],
    ]) {
      const s = gl.createShader(type);
      gl.shaderSource(s, src);
      gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) console.error(gl.getShaderInfoLog(s));
      gl.attachShader(p, s);
    }
    gl.linkProgram(p);
    return p;
  }

  // Packs thumbnails into 2048px atlases (128x72 cells). Images load in the background;
  // each atlas is re-uploaded as its cells fill in.
  let loading = false;
  async function loadAtlases() {
    if (!gl || loading) return;
    loading = true;
    const todo = nodes.filter((n) => !cellOf.has(n.c.thumb));
    const ctxs = [];
    const ctx = (a) => {
      if (!ctxs[a]) {
        const cv = document.createElement('canvas');
        cv.width = cv.height = ATLAS;
        ctxs[a] = cv.getContext('2d');
        if (textures[a]?.canvas) ctxs[a].drawImage(textures[a].canvas, 0, 0);
      }
      return ctxs[a];
    };
    let next = cellOf.size;
    for (let i = 0; i < todo.length; i += 24) {
      const batch = todo.slice(i, i + 24);
      const imgs = await Promise.all(batch.map((n) => loadImage(convertFileSrc(n.c.thumb))));
      const touched = new Set();
      batch.forEach((n, j) => {
        if (!imgs[j] || cellOf.has(n.c.thumb)) return;
        const a = Math.floor(next / PER_ATLAS);
        const cell = next % PER_ATLAS;
        next++;
        const cols = ATLAS / CELL_W;
        ctx(a).drawImage(imgs[j], (cell % cols) * CELL_W, Math.floor(cell / cols) * CELL_H, CELL_W, CELL_H);
        cellOf.set(n.c.thumb, [a, cell]);
        touched.add(a);
      });
      for (const a of touched) upload(a, ctxs[a].canvas);
      dirty = true;
    }
    loading = false;
  }

  function loadImage(src) {
    return new Promise((res) => {
      const img = new Image();
      img.crossOrigin = 'anonymous';
      img.onload = () => res(img);
      img.onerror = () => res(null);
      img.src = src;
    });
  }

  function upload(a, cv) {
    if (!textures[a]) textures[a] = { tex: gl.createTexture() };
    textures[a].canvas = cv;
    gl.bindTexture(gl.TEXTURE_2D, textures[a].tex);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, cv);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  }

  // ---- Frame ----
  let projected = [];
  function project(w, h, now) {
    const m = ease(Math.min(1, morph));
    const [cy, sy, cp, sp] = [Math.cos(cam.yaw), Math.sin(cam.yaw), Math.cos(cam.pitch), Math.sin(cam.pitch)];
    const cx0 = w / 2;
    const cy0 = h / 2 + 10;
    const scale = Math.min(w / 1208, h / 900);
    return nodes.map((n, i) => {
      const a = n.at[prevShape];
      const b = n.at[shape];
      let p = [0, 1, 2].map((k) => a[k] + (b[k] - a[k]) * m);
      // A new clip flies in as a shooting star.
      const bt = born.get(n.c.path);
      let trail = null;
      if (bt !== undefined) {
        const f = Math.min(1, (now - bt) / 1500);
        if (f >= 1) born.delete(n.c.path);
        else {
          const from = [2.6, -1.6, -1.2];
          const e = ease(f);
          trail = from.map((v, k) => v + (p[k] - v) * Math.max(0, e - 0.15));
          p = from.map((v, k) => v + (p[k] - v) * e);
          dirty = true;
        }
      }
      if (animate && !reduced) p[1] += Math.sin(t * 0.8 + i) * 0.012;
      const proj = (q) => {
        const x1 = q[0] * cy + q[2] * sy;
        const z1 = -q[0] * sy + q[2] * cy;
        const y1 = q[1] * cp - z1 * sp;
        const z2 = q[1] * sp + z1 * cp;
        const s = (cam.zoom * 2.6) / (2.6 + z2);
        return [cx0 + x1 * R * scale * s, cy0 + y1 * R * scale * s, s, z2];
      };
      const [X, Y, s, z] = proj(p);
      return { n, X, Y, s, z, W: 74 * scale * s, trail: trail && proj(trail) };
    });
  }

  function draw(now) {
    const dpr = devicePixelRatio || 1;
    const w = stage.clientWidth;
    const h = stage.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    gl.viewport(0, 0, canvas.width, canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);

    projected = project(w, h, now);
    const order = [...projected].sort((a, b) => b.z - a.z);

    // Constellation lines between each game's clips, fading with the morph.
    const conMix = shape === 'constellations' ? ease(Math.min(1, morph)) : prevShape === 'constellations' ? 1 - ease(Math.min(1, morph)) : 0;
    const segs = [];
    if (conMix > 0.02) {
      const last = new Map();
      for (const p of projected) {
        const q = last.get(p.n.gi);
        if (q) segs.push(q.X, q.Y, p.X, p.Y);
        last.set(p.n.gi, p);
      }
    }
    const trails = [];
    for (const p of projected) if (p.trail) trails.push(p.trail[0], p.trail[1], p.X, p.Y);
    gl.useProgram(lineProg);
    gl.uniform2f(gl.getUniformLocation(lineProg, 'view'), w, h);
    for (const [data, color] of [
      [segs, [0.5 * 0.35 * conMix, 0.55 * 0.35 * conMix, 0.88 * 0.35 * conMix, 0.35 * conMix]],
      [trails, [1, 0.79, 0.64, 0.9]],
    ]) {
      if (!data.length) continue;
      gl.bindBuffer(gl.ARRAY_BUFFER, lineBuf);
      gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(data), gl.DYNAMIC_DRAW);
      gl.enableVertexAttribArray(0);
      gl.vertexAttribDivisor(0, 0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.uniform4fv(gl.getUniformLocation(lineProg, 'color'), color);
      gl.drawArrays(gl.LINES, 0, data.length / 2);
    }

    // Clips, far to near, one batch per atlas run.
    gl.useProgram(prog);
    gl.uniform2f(gl.getUniformLocation(prog, 'view'), w, h);
    gl.bindBuffer(gl.ARRAY_BUFFER, quad);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
    gl.vertexAttribDivisor(0, 0);
    const cols = ATLAS / CELL_W;
    const data = new Float32Array(order.length * 9);
    const runs = [];
    let count = 0;
    for (const p of order) {
      const cell = cellOf.get(p.n.c.thumb);
      if (!cell || p.n.c.path === hover?.clip.path) continue;
      const [a, ci] = cell;
      const [u, v] = [((ci % cols) * CELL_W) / ATLAS, (Math.floor(ci / cols) * CELL_H) / ATLAS];
      const alpha = Math.max(0.25, Math.min(1, 1.05 - p.z * 0.55));
      data.set([p.X, p.Y, p.W, (p.W * 9) / 16, u, v, u + CELL_W / ATLAS, v + CELL_H / ATLAS, alpha], count * 9);
      if (runs.length && runs[runs.length - 1][0] === a) runs[runs.length - 1][2]++;
      else runs.push([a, count, 1]);
      count++;
    }
    gl.bindBuffer(gl.ARRAY_BUFFER, inst);
    gl.bufferData(gl.ARRAY_BUFFER, data, gl.DYNAMIC_DRAW);
    for (const [a, first, n] of runs) {
      const off = first * 36;
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.FLOAT, false, 36, off);
      gl.vertexAttribDivisor(1, 1);
      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 4, gl.FLOAT, false, 36, off + 16);
      gl.vertexAttribDivisor(2, 1);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribPointer(3, 1, gl.FLOAT, false, 36, off + 32);
      gl.vertexAttribDivisor(3, 1);
      gl.bindTexture(gl.TEXTURE_2D, textures[a].tex);
      gl.drawArraysInstanced(gl.TRIANGLE_STRIP, 0, 4, n);
    }

    // Game labels over the top clip of each cluster (Constellations only).
    if (conMix > 0.02) {
      const top = new Map();
      for (const p of projected) if (!top.has(p.n.gi) || p.Y < top.get(p.n.gi).Y) top.set(p.n.gi, p);
      labels = [...top].map(([gi, p]) => ({ game: games[gi], x: p.X, y: p.Y - 34 * p.s, o: conMix * Math.max(0.4, Math.min(1, 1.1 - p.z * 0.5)) }));
    } else if (labels.length) labels = [];

    if (hover) {
      const p = projected.find((q) => q.n.c.path === hover.clip.path);
      if (p) hover = { ...hover, x: p.X, y: p.Y };
    }
  }

  function hitTest(x, y) {
    let best = null;
    for (const p of projected) {
      const hw = p.W / 2;
      const hh = (p.W * 9) / 32;
      if (Math.abs(x - p.X) <= hw && Math.abs(y - p.Y) <= hh && (!best || p.z < best.z)) best = p;
    }
    return best;
  }

  // ---- Loop: runs only while something moves and the window is in front. ----
  let raf = 0;
  let last = 0;
  let drawn = 0;
  function loop(now) {
    raf = 0;
    if (!active || !gl) return;
    const dt = Math.min(0.05, (now - (last || now)) / 1000);
    last = now;
    const moving = animate && !reduced && charging;
    if (moving) {
      t += dt;
      if (spin && !drag && !hover) cam.yaw += 0.09 * dt;
      dirty = true;
    }
    if (morph < 1) {
      morph = Math.min(1, morph + dt / 1.3);
      dirty = true;
    }
    if (cam.to) {
      const k = Math.min(1, dt * 4);
      let done = true;
      for (const key of Object.keys(cam.to)) {
        cam[key] += (cam.to[key] - cam[key]) * k;
        if (Math.abs(cam.to[key] - cam[key]) > 0.002) done = false;
      }
      if (done) {
        Object.assign(cam, cam.to);
        cam.to = null;
      }
      zoomLabel = `${Math.round(cam.zoom * 100)}%`;
      dirty = true;
    }
    // Ambient drift alone draws at about 30 fps; dragging, zooming, morphing and hover get every frame.
    const busy = drag || morph < 1 || cam.to || born.size || hover;
    if (dirty && (busy || now - drawn >= 32)) {
      dirty = false;
      drawn = now;
      draw(now);
    }
    if (dirty || moving || morph < 1 || cam.to || born.size || hover) raf = requestAnimationFrame(loop);
  }
  function wake() {
    dirty = true;
    if (!raf && active) {
      last = 0;
      raf = requestAnimationFrame(loop);
    }
  }

  $effect(() => {
    if (!setup()) return;
    loadAtlases();
    const update = () => {
      active = document.hasFocus() && !document.hidden;
      wake();
    };
    for (const ev of ['focus', 'blur']) addEventListener(ev, update);
    document.addEventListener('visibilitychange', update);
    const ro = new ResizeObserver(wake);
    ro.observe(stage);
    let battery;
    navigator.getBattery?.().then((b) => {
      battery = b;
      const set = () => {
        charging = b.charging || !(settings.value?.orbit_pause_battery ?? true);
        wake();
      };
      set();
      b.addEventListener('chargingchange', set);
    });
    wake();
    return () => {
      for (const ev of ['focus', 'blur']) removeEventListener(ev, update);
      document.removeEventListener('visibilitychange', update);
      ro.disconnect();
      cancelAnimationFrame(raf);
      battery = null;
      for (const tx of textures) gl.deleteTexture(tx.tex);
      gl.getExtension('WEBGL_lose_context')?.loseContext();
    };
  });
  $effect(() => {
    void items, shape, animate, spin;
    wake();
  });

  // ---- Input ----
  function down(e) {
    drag = { x: e.clientX, y: e.clientY, moved: false };
    stage.setPointerCapture(e.pointerId);
  }
  function move(e) {
    const r = stage.getBoundingClientRect();
    mouse = [e.clientX - r.left, e.clientY - r.top];
    if (drag) {
      const [dx, dy] = [e.clientX - drag.x, e.clientY - drag.y];
      if (Math.abs(dx) + Math.abs(dy) > 3) drag.moved = true;
      cam.yaw += dx * 0.005;
      cam.pitch = Math.max(-1.3, Math.min(1.45, cam.pitch + dy * 0.004));
      cam.to = null;
      drag.x = e.clientX;
      drag.y = e.clientY;
      hover = null;
      wake();
      return;
    }
    // The popup is bigger than the clip under it: anywhere on it keeps it open.
    if (hover && inPop(e)) return;
    const p = hitTest(...mouse);
    if (p?.n.c.path !== hover?.clip.path) {
      hover = p ? { clip: p.n.c, x: p.X, y: p.Y } : null;
      wake();
    }
  }
  let dragged = false;
  function up() {
    dragged = !!drag?.moved;
    drag = null;
  }
  // A single click opens the clip; wait a moment in case it's the start of a double-click.
  let clickTimer;
  function click(e) {
    if (dragged || !hover || e.detail !== 1) return;
    const c = hover.clip;
    clickTimer = setTimeout(() => onopen(c), 230);
  }
  function dbl() {
    clearTimeout(clickTimer);
    const p = mouse && hitTest(...mouse);
    if (!p) return;
    // Fly to it: turn it to the front and zoom in.
    const [x, , z] = p.n.at[shape];
    let yaw = Math.atan2(x, -z);
    while (yaw - cam.yaw > Math.PI) yaw -= Math.PI * 2;
    while (cam.yaw - yaw > Math.PI) yaw += Math.PI * 2;
    cam.to = { yaw, zoom: 2.2 };
    spin = false;
    wake();
  }
  function wheel(e) {
    e.preventDefault();
    if (hover && inPop(e)) {
      popVolume = Math.max(0, Math.min(1, popVolume - e.deltaY * 0.0008));
      popMuted = popVolume === 0;
      return;
    }
    setZoom((cam.to?.zoom ?? cam.zoom) * Math.exp(-e.deltaY * 0.0012));
  }
  function setZoom(z) {
    cam.to = { ...(cam.to ?? {}), zoom: Math.max(0.5, Math.min(3, z)) };
    wake();
  }
  function key(e) {
    const step = { ArrowLeft: [-0.15, 0], ArrowRight: [0.15, 0], ArrowUp: [0, -0.1], ArrowDown: [0, 0.1] }[e.key];
    if (step) {
      e.preventDefault();
      cam.to = { yaw: cam.yaw + step[0], pitch: Math.max(-1.3, Math.min(1.45, cam.pitch + step[1])) };
      wake();
    } else if (e.key === '+' || e.key === '=') setZoom(cam.zoom * 1.2);
    else if (e.key === '-') setZoom(cam.zoom / 1.2);
  }
  function recenter() {
    cam.to = { yaw: 0.4, pitch: PITCH[shape], zoom: 1 };
    wake();
  }
</script>

<svelte:window onkeydown={(e) => !(e.target instanceof HTMLInputElement) && key(e)} />

<div class="orbit">
  <div class="neb" aria-hidden="true"></div>
  <div
    class="stage"
    class:dragging={!!drag}
    class:pointing={!!hover}
    bind:this={stage}
    onpointerdown={down}
    onpointermove={move}
    onpointerup={up}
    onpointerleave={() => ((hover = null), (mouse = null))}
    onclick={click}
    ondblclick={dbl}
    onwheel={wheel}
    role="application"
    aria-label="Orbit: drag to turn, scroll to zoom, click a clip to open it"
  >
    <canvas bind:this={canvas}></canvas>
    {#each labels as l (l.game)}
      <span class="label" style:left="{l.x}px" style:top="{l.y}px" style:opacity={l.o}><GameIcon game={l.game} size={16} />{l.game}</span>
    {/each}
    {#if hover}
      {#key hover.clip.path}
        <div class="pop" bind:this={popEl} style:left="{hover.x}px" style:top="{hover.y}px">
          <div class="frame" style:background-image="url({convertFileSrc(hover.clip.thumb)})">
            {#if hover.clip.kind === 'clip'}
              <video src={convertFileSrc(hover.clip.path)} autoplay loop playsinline muted={popMuted} bind:volume={popVolume}></video>
              <span class="badge"><i></i>{popMuted ? 'Playing · Muted' : `Volume ${Math.round(popVolume * 100)}%`}</span>
              <button
                class="pmute"
                onpointerdown={(e) => e.stopPropagation()}
                onclick={(e) => {
                  e.stopPropagation();
                  popMuted = !popMuted;
                  if (!popMuted && popVolume === 0) popVolume = 0.6;
                }}
                aria-label={popMuted ? 'Turn sound on' : 'Mute'}
                title="Scroll here to change the volume"
              >
                <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 9h4l5-4v14l-5-4H4z" /><path d={popMuted ? 'M16 9l5 6M21 9l-5 6' : 'M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12'} /></svg>
              </button>
            {/if}
            {#if hover.clip.duration}<span class="dur">{formatDuration(hover.clip.duration)}</span>{/if}
          </div>
          <div class="meta">
            <GameIcon game={hover.clip.game} size={22} />
            <span><b>{hover.clip.title}</b><small>{hover.clip.game}</small></span>
            <span class="go">Open ›</span>
          </div>
        </div>
      {/key}
    {/if}
  </div>

  <div class="top">
    <div>
      <h1>Orbit</h1>
      <span class="sub">{items.length} {items.length === 1 ? 'clip' : 'clips'} · {games.length} {games.length === 1 ? 'game' : 'games'}{animate ? '' : ' · animations off'}</span>
    </div>
    <span class="grow"></span>
    <input class="search" type="search" placeholder="Search Clips, Games and Tags" bind:value={query} aria-label="Search" />
    <div class="seg" role="radiogroup" aria-label="Shape">
      {#each SHAPES as [id, label] (id)}
        <button role="radio" aria-checked={shape === id} onclick={() => pickShape(id)}>{label}</button>
      {/each}
    </div>
  </div>

  <div class="bottom">
    <div class="zoom">
      <button onclick={() => setZoom(cam.zoom / 1.25)} aria-label="Zoom out">−</button>
      <span>{zoomLabel}</span>
      <button onclick={() => setZoom(cam.zoom * 1.25)} aria-label="Zoom in">+</button>
    </div>
    <button class="ctl" aria-pressed={spin} onclick={() => (spin = !spin)}>{spin ? '❚❚ Pause Drift' : '▶ Drift'}</button>
    <button class="ctl" onclick={recenter}>Recenter</button>
    <span class="hint">Drag to orbit · scroll to zoom · double-click to fly to a clip</span>
    <span class="grow"></span>
    <button class="ctl" onclick={onlibrary}>Open Library</button>
  </div>

  {#if !items.length}
    <p class="empty">{query ? 'No clips match your search.' : 'Your clips will gather here once you save some.'}</p>
  {/if}
</div>

<style>
  .orbit {
    position: relative;
    height: 100vh;
    overflow: hidden;
    background: var(--space);
  }
  .neb {
    position: absolute;
    inset: -10%;
    background:
      radial-gradient(ellipse 40% 35% at 30% 35%, rgba(127, 141, 224, 0.16), transparent 70%),
      radial-gradient(ellipse 35% 30% at 72% 65%, rgba(196, 127, 160, 0.14), transparent 70%);
    pointer-events: none;
    animation: drift 40s ease-in-out infinite alternate;
  }
  @keyframes drift {
    to {
      transform: translate(40px, -25px) scale(1.08);
    }
  }
  .stage {
    position: absolute;
    inset: 0;
    cursor: grab;
    user-select: none;
    touch-action: none;
  }
  .stage.dragging {
    cursor: grabbing;
  }
  .stage.pointing {
    cursor: pointer;
  }
  canvas {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
  }
  .label {
    position: absolute;
    translate: -50% -100%;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 3px 8px;
    border-radius: 7px;
    background: rgba(5, 7, 13, 0.6);
    color: #eceaf2;
    font-size: 12px;
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
  }
  .pop {
    position: absolute;
    translate: -50% -50%;
    width: 260px;
    border-radius: 10px;
    overflow: hidden;
    background: rgba(13, 17, 30, 0.96);
    box-shadow:
      0 0 0 1.5px #ffc9a3,
      0 0 24px rgba(255, 201, 163, 0.45),
      0 14px 40px rgba(0, 0, 0, 0.6);
    color: #eceaf2;
    pointer-events: none;
    animation: pop 0.28s cubic-bezier(0.2, 0.9, 0.3, 1.25);
  }
  @keyframes pop {
    from {
      opacity: 0.4;
      scale: 0.45;
    }
  }
  .pmute {
    position: absolute;
    left: 8px;
    bottom: 8px;
    width: 26px;
    height: 26px;
    padding: 0;
    border-radius: 7px;
    display: grid;
    place-items: center;
    background: rgba(5, 7, 13, 0.75);
    color: #fff;
    pointer-events: auto;
  }
  .frame video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .frame {
    position: relative;
    background-size: cover;
    background-position: center;
    aspect-ratio: 16 / 9;
    background-color: #0e1220;
  }
  .badge,
  .dur {
    position: absolute;
    height: 20px;
    padding: 0 7px;
    border-radius: 6px;
    background: rgba(5, 7, 13, 0.75);
    font-size: 11px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 5px;
  }
  .badge {
    top: 8px;
    left: 8px;
  }
  .badge i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #ffc9a3;
  }
  .dur {
    right: 8px;
    bottom: 8px;
  }
  .meta {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
  }
  .meta > span:not(.go) {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  .meta b {
    font-size: 13px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .meta small {
    font-size: 11px;
    color: #a3a8bd;
  }
  .go {
    font-size: 12px;
    color: #ffc9a3;
    font-weight: 600;
  }
  .top,
  .bottom {
    position: absolute;
    left: 28px;
    right: 28px;
    display: flex;
    align-items: center;
    gap: 12px;
    pointer-events: none;
  }
  .top > *,
  .bottom > * {
    pointer-events: auto;
  }
  .top {
    top: 22px;
  }
  .bottom {
    bottom: 22px;
  }
  .grow {
    flex: 1;
    pointer-events: none !important;
  }
  h1 {
    margin: 0;
  }
  .sub {
    font-size: 13px;
    color: var(--text-muted);
  }
  .search {
    width: 240px;
    height: 34px;
  }
  .seg {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--glass);
    border: 1px solid var(--field-line);
  }
  .seg button {
    height: 28px;
    padding: 0 12px;
    border-radius: 7px;
    background: transparent;
    color: var(--text-soft);
    font-size: 13px;
    font-weight: 500;
  }
  .seg button[aria-checked='true'] {
    background: var(--text);
    color: var(--bg);
  }
  .zoom {
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 3px;
    border-radius: 9px;
    background: var(--glass);
    border: 1px solid var(--field-line);
  }
  .zoom button {
    width: 28px;
    height: 28px;
    padding: 0;
    border-radius: 7px;
    background: transparent;
    color: var(--text);
    font-size: 16px;
  }
  .zoom span {
    min-width: 44px;
    text-align: center;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  .ctl {
    height: 36px;
    padding: 0 12px;
    border-radius: 9px;
    border: 1px solid var(--field-line);
    background: var(--glass);
    color: var(--text-soft);
    font-size: 13px;
    font-weight: 500;
  }
  .ctl[aria-pressed='true'] {
    color: var(--accent);
  }
  .hint {
    font-size: 12px;
    color: var(--text-dim);
  }
  .empty {
    position: absolute;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    color: var(--text-muted);
  }
  @media (prefers-reduced-motion: reduce) {
    .neb,
    .pop {
      animation: none;
    }
  }
</style>
