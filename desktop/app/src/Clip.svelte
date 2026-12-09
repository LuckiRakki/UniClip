<script>
  // Clip viewer and trim (mockup: Clip.dc.html). Favorite, share link, markers and tags arrive with
  // the library and server work.
  import { invoke, convertFileSrc } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { onMount } from 'svelte';
  import { formatSize, formatDuration, formatDate } from './format.js';
  import GameIcon from './GameIcon.svelte';
  import Spinner from './Spinner.svelte';

  let { clip, onclose, onsaved } = $props();

  let video = $state();
  let info = $state(null);
  let error = $state('');
  let duration = $derived(info?.duration || clip.duration || 0);
  let time = $state(0);
  let playing = $state(false);
  let start = $state(0);
  let end = $state(0);
  let speed = $state(1);
  let gains = $state([]);
  let crop = $state('none');
  let precise = $state(false);
  let overwrite = $state(false);
  let target = $state(20);
  let custom = $state(false);
  let plan = $state(null);
  // The running export: { kind, progress } until it finishes, then { kind, done, size } or { kind, error }.
  let job = $state(null);

  // Favorite, tags and collections, saved as they change.
  let fav = $state(!!clip.fav);
  let tags = $state([...(clip.tags ?? [])]);
  let inCollections = $state([...(clip.collections ?? [])]);
  let collections = $state([]);
  let tagInput = $state('');
  async function change(c) {
    try {
      await invoke('set_meta', { paths: [clip.path], change: c });
      onsaved?.();
    } catch (e) {
      error = String(e);
    }
  }
  // Clip Carousel: 1 pinned, -1 hidden, 0 automatic.
  let feature = $state(clip.feature ?? 0);
  function setFeature(e) {
    feature = +e.currentTarget.value;
    change({ feature });
  }
  function toggleFav() {
    fav = !fav;
    change({ fav });
  }
  function addTag(e) {
    e.preventDefault();
    const t = tagInput.trim().toLowerCase();
    if (t && !tags.includes(t)) (tags = [...tags, t]), change({ add_tag: t });
    tagInput = '';
  }
  function removeTag(t) {
    tags = tags.filter((x) => x !== t);
    change({ remove_tag: t });
  }
  function setCollection(e) {
    const v = e.currentTarget.value;
    e.currentTarget.value = '';
    const name = v === '+' ? prompt('Name for the new collection')?.trim() : v;
    if (!name || inCollections.includes(name)) return;
    inCollections = [...inCollections, name];
    change({ add_collection: name }).then(() => invoke('list_collections').then((c) => (collections = c)));
  }
  function leaveCollection(name) {
    inCollections = inCollections.filter((x) => x !== name);
    change({ remove_collection: name });
  }

  const src = $derived(convertFileSrc(clip.path));
  const length = $derived(Math.max(0, end - start));
  const outLength = $derived(length / speed);

  onMount(() => {
    invoke('clip_viewed', { path: clip.path }).catch(() => {});
    invoke('list_collections').then((c) => (collections = c));
    invoke('clip_info', { path: clip.path })
      .then((i) => {
        info = i;
        end = i.duration;
        gains = i.tracks.map(() => 100);
      })
      .catch((e) => (error = String(e)));
    const un = listen('export', ({ payload }) => {
      if (!job) return;
      job = { ...job, ...payload };
      if (payload.done && job.kind !== 'discord') onsaved?.();
    });
    return () => un.then((f) => f());
  });

  // What the compressor will do, worked out by the same code that runs it.
  $effect(() => {
    if (!info || !(outLength > 0)) return;
    const mb = target;
    invoke('compress_plan', { mb, secs: outLength, height: cropRect()?.[3] ?? info.height, fps: info.fps }).then((p) => (plan = p));
  });

  const crops = [
    ['none', 'No Crop'],
    ['16:9', '16:9'],
    ['4:3', '4:3'],
    ['1:1', 'Square'],
    ['9:16', 'Vertical 9:16'],
  ];
  /** Centered crop rectangle [x, y, w, h] in the clip's pixels, or null. */
  function cropRect() {
    if (!info || crop === 'none') return null;
    const [a, b] = crop.split(':').map(Number);
    let w = info.width, h = Math.round((w * b) / a);
    if (h > info.height) (h = info.height), (w = Math.round((h * a) / b));
    w &= ~1;
    h &= ~1;
    return [((info.width - w) / 2) & ~1, ((info.height - h) / 2) & ~1, w, h];
  }

  function setRange(s, e) {
    start = Math.max(0, Math.min(s, duration));
    end = Math.max(start + 0.1, Math.min(e, duration));
    if (video) video.currentTime = start;
  }
  // Markers dropped with the hotkey while this clip was in the buffer, in seconds.
  const markers = $derived((clip.markers ?? []).filter((m) => m <= (duration || Infinity)));
  // The marker nearest the playhead: Around Marker trims 10 s before it to 5 s after.
  const nearest = () => markers.reduce((a, m) => (Math.abs(m - time) < Math.abs(a - time) ? m : a), markers[0]);
  const presets = $derived([
    ['Last 15 s', () => setRange(duration - 15, duration)],
    ['Last 30 s', () => setRange(duration - 30, duration)],
    ...(markers.length ? [['Around Marker', () => setRange(nearest() - 10, nearest() + 5)]] : []),
    ['Whole Clip', () => setRange(0, duration)],
  ]);

  function toggle() {
    if (!video) return;
    if (video.paused) {
      if (video.currentTime < start || video.currentTime >= end - 0.05) video.currentTime = start;
      video.play();
    } else video.pause();
  }
  function ontime() {
    time = video.currentTime;
    // Playback stays inside the trim and loops.
    if (!video.paused && time >= end) video.currentTime = start;
  }

  function onkey(e) {
    if (e.target.closest('input, select, textarea')) return;
    const k = e.key.toLowerCase();
    if (k === ' ') toggle();
    else if (k === 'i') setRange(time, Math.max(end, time + 0.1));
    else if (k === 'o') end = Math.max(start + 0.1, Math.min(time, duration));
    else if (k === 'arrowleft') video.currentTime = Math.max(0, time - (e.shiftKey ? 1 / (info?.fps || 60) : 1));
    else if (k === 'arrowright') video.currentTime = Math.min(duration, time + (e.shiftKey ? 1 / (info?.fps || 60) : 1));
    else if (k === 'escape' && !job) onclose();
    else return;
    e.preventDefault();
  }

  // Filmstrip: frames grabbed from a second, hidden video element.
  const FRAMES = 10; // 16:9 tiles on a 1138x64 canvas
  let strip = $state();
  async function drawStrip() {
    if (!strip || !duration) return;
    const v = document.createElement('video');
    v.muted = true;
    v.preload = 'auto';
    v.src = src;
    await new Promise((r) => v.addEventListener('loadeddata', r, { once: true }));
    const ctx = strip.getContext('2d');
    const w = strip.width / FRAMES;
    for (let i = 0; i < FRAMES && strip; i++) {
      v.currentTime = ((i + 0.5) / FRAMES) * duration;
      await new Promise((r) => v.addEventListener('seeked', r, { once: true }));
      ctx.drawImage(v, i * w, 0, w, strip.height);
    }
    v.removeAttribute('src');
    v.load();
  }
  $effect(() => {
    if (info && strip) drawStrip();
  });

  // Dragging the trim window's edges, the window itself, or the playhead.
  let track = $state();
  function drag(e, what) {
    e.preventDefault();
    const box = track.getBoundingClientRect();
    const at = (x) => Math.max(0, Math.min(duration, ((x - box.left) / box.width) * duration));
    const [s0, e0, x0] = [start, end, at(e.clientX)];
    const move = (ev) => {
      const t = at(ev.clientX);
      if (what === 'in') start = Math.min(t, end - 0.1);
      else if (what === 'out') end = Math.max(t, start + 0.1);
      else if (what === 'window') {
        const d = Math.max(-s0, Math.min(duration - e0, t - x0));
        (start = s0 + d), (end = e0 + d);
      } else if (video) video.currentTime = t;
      if (what !== 'seek' && video) video.currentTime = what === 'out' ? end : start;
    };
    move(e);
    const up = () => (removeEventListener('pointermove', move), removeEventListener('pointerup', up));
    addEventListener('pointermove', move);
    addEventListener('pointerup', up);
  }
  const pct = (t) => `${(duration ? (t / duration) * 100 : 0).toFixed(3)}%`;

  function exportClip(kind) {
    video?.pause();
    job = { kind, progress: 0 };
    const edit = { start, end, gains: gains.map((g) => g / 100), crop: cropRect(), speed };
    invoke('export_clip', { path: clip.path, edit, kind, targetMb: target, overwrite: kind !== 'discord' && overwrite }).catch((e) => (job = { kind, error: String(e) }));
  }
  const needsEncode = $derived(speed !== 1 || crop !== 'none' || gains.some((g) => g !== 0 && g !== 100));
  const ticks = $derived(duration ? [0, 0.25, 0.5, 0.75, 1].map((f) => f * duration) : []);

  // Hovering the trim bar shows that moment from the preview strip (library.rs makes 12 frames).
  let peek = $state(null);
  function hoverTrack(e) {
    if (!duration) return;
    const r = track.getBoundingClientRect();
    peek = Math.min(duration, Math.max(0, ((e.clientX - r.left) / r.width) * duration));
  }
</script>

<svelte:window onkeydown={onkey} />

<div class="clip" style:--tint={clip.tint ?? 'transparent'}>
  <header>
    <button class="back" onclick={onclose} aria-label="Back to Library">
      <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
      Library
    </button>
    <div class="titles">
      <h1 title={clip.title}>{clip.title}</h1>
      <span class="sub">
        {clip.game} · {formatDate(clip.modified)}{#if info}{" · "}{info.height}p {Math.round(info.fps)} fps{/if} · {formatSize(clip.size)}
      </span>
    </div>
    <button class="fav" class:on={fav} aria-pressed={fav} onclick={toggleFav} title={fav ? 'Remove From Favorites' : 'Add to Favorites'} aria-label="Favorite">
      <svg width="18" height="18" viewBox="0 0 24 24" fill={fav ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="m12 3 2.7 5.6 6.1.8-4.5 4.2 1.1 6.1L12 16.8 6.6 19.7l1.1-6.1-4.5-4.2 6.1-.8z" /></svg>
    </button>
    <button class="secondary" onclick={() => invoke('open_clip', { path: clip.path })}>Open in Player</button>
    <button onclick={() => exportClip(precise || needsEncode ? 'precise' : 'copy')} disabled={!info || !!(job && !job.done && !job.error)}>
      {overwrite ? 'Save Trim Over Original' : 'Save Trim'}
    </button>
  </header>

  <div class="body">
    <section class="main">
      <div class="player">
        <!-- svelte-ignore a11y_media_has_caption -->
        <video bind:this={video} {src} preload="metadata" ontimeupdate={ontime} onplay={() => (playing = true)} onpause={() => (playing = false)} onclick={toggle} playbackRate={speed}></video>
        {#if markers.length && !playing}
          <span class="callout">{markers.length === 1 ? `Marker at ${formatDuration(markers[0])}` : `${markers.length} Markers`}</span>
        {/if}
        {#if !playing}
          <button class="play" onclick={toggle} aria-label="Play">
            <svg width="22" height="22" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z" /></svg>
          </button>
        {/if}
      </div>

      <div class="controls">
        <span class="time">{formatDuration(time)} / {formatDuration(duration)}</span>
        <span class="grow"></span>
        <label class="inline">Speed
          <select bind:value={speed}>
            {#each [0.25, 0.5, 1, 1.5, 2] as s (s)}<option value={s}>{s}×</option>{/each}
          </select>
        </label>
        <label class="inline">Crop
          <select bind:value={crop}>
            {#each crops as [id, label] (id)}<option value={id}>{label}</option>{/each}
          </select>
        </label>
      </div>

      <div class="panel trim">
        <div class="trim-head">
          <h2>Trim</h2>
          {#each presets as [label, fn] (label)}
            <button class="chip" onclick={fn}>{label}</button>
          {/each}
          <span class="grow"></span>
          <span class="range">{formatDuration(start)} to {formatDuration(end)} · {formatDuration(length)} long</span>
        </div>
        <div class="track-wrap">
        {#if peek != null && clip.preview}
          <div class="peek" style:left={pct(peek)}>
            <div class="peek-frame" style:background-image="url({convertFileSrc(clip.preview)})" style:background-position-x="{(Math.min(11, Math.floor((peek / duration) * 12)) / 11) * 100}%"></div>
            <span>{formatDuration(peek)}</span>
          </div>
        {/if}
        <div class="track" bind:this={track} onpointerdown={(e) => drag(e, 'seek')} onpointermove={hoverTrack} onpointerleave={() => (peek = null)} role="presentation">
          <canvas bind:this={strip} width="1138" height="64" aria-hidden="true"></canvas>
          <div class="shade" style:left="0" style:width={pct(start)}></div>
          <div class="shade" style:left={pct(end)} style:right="0"></div>
          <div class="window" style:left={pct(start)} style:width={pct(end - start)} onpointerdown={(e) => (e.stopPropagation(), drag(e, 'window'))} role="presentation">
            <button class="handle in" aria-label="Trim start" onpointerdown={(e) => (e.stopPropagation(), drag(e, 'in'))}></button>
            <button class="handle out" aria-label="Trim end" onpointerdown={(e) => (e.stopPropagation(), drag(e, 'out'))}></button>
          </div>
          {#each markers as m, i (i)}
            <button class="marker" style:left={pct(m)} aria-label="Marker at {formatDuration(m)}" title="Marker at {formatDuration(m)}" onpointerdown={(e) => e.stopPropagation()} onclick={() => video && (video.currentTime = m)}></button>
          {/each}
          <div class="playhead" style:left={pct(time)}></div>
        </div>
        </div>
        <div class="ticks">{#each ticks as t (t)}<span>{formatDuration(t)}</span>{/each}</div>
        <div class="nudges">
          <span class="field-label">Start</span>
          <button class="chip" onclick={() => setRange(start - 1, end)} aria-label="Start 1 second earlier">−1 s</button>
          <button class="chip" onclick={() => setRange(start + 1, end)} aria-label="Start 1 second later">+1 s</button>
          <span class="field-label">End</span>
          <button class="chip" onclick={() => (end = Math.max(start + 0.1, end - 1))} aria-label="End 1 second earlier">−1 s</button>
          <button class="chip" onclick={() => (end = Math.min(duration, end + 1))} aria-label="End 1 second later">+1 s</button>
          <span class="grow"></span>
          <span class="keys">Space plays · I and O set start and end · arrows step (Shift: one frame)</span>
        </div>
        <div class="save-opts">
          <label class="check"><input type="checkbox" bind:checked={precise} disabled={needsEncode} /> Precise Cut (re-encodes; otherwise the cut starts on the nearest keyframe)</label>
          <label class="check"><input type="checkbox" bind:checked={overwrite} /> Replace the Original</label>
        </div>
      </div>
    </section>

    <aside>
      <div class="panel">
        <h2>Send to Discord</h2>
        <div class="targets" role="radiogroup" aria-label="Size limit">
          {#each [[20, 'Free'], [50, 'Nitro Basic'], [500, 'Nitro']] as [mb, label] (mb)}
            <button class="target" role="radio" aria-checked={!custom && target === mb} onclick={() => ((custom = false), (target = mb))}><b>{mb} MB</b><span>{label}</span></button>
          {/each}
        </div>
        <label class="check"><input type="checkbox" bind:checked={custom} /> Custom Size
          {#if custom}<input class="mb" type="number" min="1" max="4000" bind:value={target} aria-label="Size in MB" /> MB{/if}
        </label>
        {#if plan}
          <p class="note">
            {formatDuration(outLength)} selected is about {formatSize((clip.size * length) / (duration || 1))}. UniClip will re-encode at {(plan.video_kbps / 1000).toFixed(1)} Mbps,
            {Math.min(plan.height, cropRect()?.[3] ?? info.height)}p {plan.fps} fps, to land under {target} MB, then copy it so you can paste it into Discord.
          </p>
        {/if}
        <button class="wide" onclick={() => exportClip('discord')} disabled={!info || !!(job && !job.done && !job.error)}>Compress and Copy</button>
      </div>

      {#if job}
        <div class="panel job" aria-live="polite">
          {#if job.error}
            <p class="error">{job.kind === 'discord' ? 'Compress' : 'Save'} failed: {job.error}</p>
            <button class="secondary" onclick={() => (job = null)}>Dismiss</button>
          {:else if job.done}
            <p>
              {#if job.kind === 'discord'}Copied, {formatSize(job.size)}. Paste it into Discord with Ctrl+V.
              {:else}Saved {formatSize(job.size)} to the clip's folder.{/if}
            </p>
            <div class="row">
              <button class="secondary" onclick={() => invoke('show_clip', { path: job.done })}>Show in Folder</button>
              <button class="secondary" onclick={() => (job = null)}>Done</button>
            </div>
          {:else}
            <div class="progress-row"><Spinner size={28} label="Working" /><span>{job.kind === 'discord' ? 'Compressing' : 'Saving trim'}… {Math.round(job.progress * 100)}%</span></div>
            <div class="bar"><div style:width="{job.progress * 100}%"></div></div>
            <button class="secondary" onclick={() => invoke('cancel_export')}>Cancel</button>
          {/if}
        </div>
      {/if}

      <div class="panel">
        <h2>Details</h2>
        <dl>
          <dt>Game</dt><dd><GameIcon game={clip.game} /> {clip.game}</dd>
          {#if info}
            <dt>Video</dt><dd>{info.width}×{info.height}, {Math.round(info.fps)} fps</dd>
          {/if}
          <dt>Size</dt><dd>{formatSize(clip.size)}</dd>
          <dt>Collection</dt>
          <dd class="wrap">
            {#each inCollections as c (c)}<button class="tag" onclick={() => leaveCollection(c)} title="Remove From {c}">{c} ×</button>{/each}
            <select class="mini" onchange={setCollection} aria-label="Add to collection">
              <option value="">{inCollections.length ? '+' : 'Add…'}</option>
              {#each collections.filter((c) => !inCollections.includes(c)) as c (c)}<option value={c}>{c}</option>{/each}
              <option value="+">New Collection…</option>
            </select>
          </dd>
          <dt>Carousel</dt>
          <dd>
            <select class="mini" value={String(feature)} onchange={setFeature} aria-label="Clip Carousel">
              <option value="0">Automatic</option>
              <option value="1">Pinned</option>
              <option value="-1">Hidden</option>
            </select>
          </dd>
        </dl>
        <div class="tags">
          {#each tags as t (t)}<button class="tag" onclick={() => removeTag(t)} title="Remove Tag">{t} ×</button>{/each}
          <form onsubmit={addTag}><input class="tag-input" bind:value={tagInput} placeholder="+ tag" aria-label="Add a tag" /></form>
        </div>
        {#if info?.tracks.length}
          <h3>Audio Tracks</h3>
          {#each info.tracks as name, i (i)}
            <label class="gain">
              <span>{name}</span>
              <input type="range" min="0" max="200" step="5" bind:value={gains[i]} aria-label="{name} volume" />
              <span class="pct">{gains[i] === 0 ? 'Off' : `${gains[i]}%`}</span>
            </label>
          {/each}
          <p class="hint">Volume changes apply when you save or compress. The player only plays the first track.</p>
        {/if}
        {#if error}<p class="error">{error}</p>{/if}
      </div>
      <button class="secondary wide" onclick={() => invoke('show_clip', { path: clip.path })}>Show in Folder</button>
    </aside>
  </div>
</div>

<style>
  /* The clip's own color glows behind the page (tint from library.rs). */
  .clip {
    min-height: 100%;
    background:
      radial-gradient(ellipse 70% 480px at 45% 0%, color-mix(in srgb, var(--tint) 30%, transparent), transparent 75%),
      var(--space);
  }
  .track-wrap {
    position: relative;
  }
  .peek {
    position: absolute;
    bottom: calc(100% + 8px);
    translate: -50% 0;
    z-index: 3;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    pointer-events: none;
  }
  .peek-frame {
    width: 160px;
    height: 90px;
    border-radius: 8px;
    border: 1px solid var(--line-2);
    background-size: 1200% 100%;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  }
  .peek span {
    padding: 1px 6px;
    border-radius: 5px;
    background: rgba(5, 7, 13, 0.85);
    color: #fff;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }
  header {
    height: 64px;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 28px;
    border-bottom: 1px solid var(--line-soft);
  }
  .back {
    display: flex;
    align-items: center;
    gap: 6px;
    background: none;
    color: var(--text-muted);
    font-weight: 500;
    padding: 6px 8px;
  }
  .titles {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }
  h1 {
    margin: 0;
    font: 600 20px/1.2 var(--font-title);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .sub {
    color: var(--text-muted);
    font-size: 13px;
  }
  .body {
    display: grid;
    grid-template-columns: minmax(0, 1fr) 300px;
    gap: 20px;
    padding: 20px 28px 28px;
  }
  .player {
    position: relative;
    aspect-ratio: 16 / 9;
    /* Leaves room for the trim panel on short windows. */
    max-height: calc(100vh - 340px);
    border-radius: 14px;
    overflow: hidden;
    background: #000;
  }
  video {
    width: 100%;
    height: 100%;
    display: block;
    object-fit: contain;
  }
  .play {
    position: absolute;
    left: 50%;
    top: 50%;
    translate: -50% -50%;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    display: grid;
    place-items: center;
    background: rgba(5, 7, 13, 0.7);
    color: #fff;
    padding: 0;
  }
  .controls {
    display: flex;
    align-items: center;
    gap: 14px;
    margin: 12px 0 16px;
    color: var(--text-muted);
  }
  .time {
    color: var(--text);
    font-variant-numeric: tabular-nums;
  }
  .grow {
    flex: 1;
  }
  .inline {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .panel {
    border: 1px solid var(--line);
    border-radius: 14px;
    background: var(--glass);
    padding: 16px;
  }
  aside {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  h2 {
    margin: 0 0 12px;
    font: 600 15px/1.3 var(--font-ui);
  }
  h3 {
    margin: 14px 0 8px;
    font: 600 13px/1.3 var(--font-ui);
    color: var(--text-soft);
  }
  .trim-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: 12px;
  }
  .trim-head h2 {
    margin: 0 8px 0 0;
  }
  .range {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .chip {
    background: none;
    color: var(--text);
    font-weight: 500;
    border: 1px solid var(--line-2);
    border-radius: 999px;
    padding: 5px 12px;
  }
  .track {
    position: relative;
    height: 64px;
    border-radius: 8px;
    overflow: hidden;
    background: var(--surface-2);
    cursor: pointer;
    touch-action: none;
  }
  canvas {
    width: 100%;
    height: 100%;
    display: block;
  }
  .shade {
    position: absolute;
    top: 0;
    bottom: 0;
    background: rgba(5, 7, 13, 0.65);
    pointer-events: none;
  }
  .window {
    position: absolute;
    top: 0;
    bottom: 0;
    border: 3px solid var(--peach);
    border-radius: 8px;
    box-sizing: border-box;
    cursor: grab;
  }
  .handle {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 14px;
    padding: 0;
    border-radius: 0;
    background: var(--peach);
    cursor: ew-resize;
  }
  .handle.in {
    left: -3px;
  }
  .handle.out {
    right: -3px;
  }
  /* A line through the filmstrip with a dot on top, so it reads over any frame. */
  .marker {
    position: absolute;
    top: -8px;
    bottom: 0;
    width: 3px;
    min-width: 0;
    margin-left: -1.5px;
    padding: 0;
    border: none;
    border-radius: 2px;
    background: var(--warn);
    box-shadow: 0 0 0 1px rgba(5, 7, 13, 0.6);
    z-index: 2;
    cursor: pointer;
  }
  .marker::before {
    content: '';
    position: absolute;
    top: -3px;
    left: -4.5px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--warn);
    border: 2px solid #fff;
    box-sizing: border-box;
  }
  .callout {
    position: absolute;
    left: 14px;
    bottom: 14px;
    padding: 4px 10px;
    border-radius: 8px;
    background: rgba(5, 7, 13, 0.75);
    color: #fff;
    font-size: 13px;
  }
  .playhead {
    position: absolute;
    top: 0;
    bottom: 0;
    width: 2px;
    margin-left: -1px;
    background: #fff;
    pointer-events: none;
  }
  .ticks {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
    color: var(--text-dim);
    font-size: 12px;
  }
  .nudges,
  .save-opts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
  }
  .save-opts {
    gap: 18px;
  }
  .keys,
  .hint {
    color: var(--text-dim);
    font-size: 12px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-soft);
    margin: 10px 0;
  }
  .targets {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
  }
  .target {
    display: flex;
    flex-direction: column;
    align-items: center;
    background: none;
    color: var(--text);
    border: 1px solid var(--line-2);
    padding: 8px 4px;
  }
  .target span {
    color: var(--text-muted);
    font-size: 12px;
    font-weight: 400;
  }
  .target[aria-checked='true'] {
    border-color: var(--accent);
    background: rgba(226, 180, 166, 0.08);
  }
  .mb {
    width: 72px;
  }
  .note {
    color: var(--text-muted);
    font-size: 13px;
    margin: 4px 0 12px;
  }
  .wide {
    width: 100%;
  }
  .job p {
    margin: 0 0 10px;
  }
  .progress-row {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .bar {
    height: 6px;
    margin: 10px 0 12px;
    border-radius: 3px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .bar div {
    height: 100%;
    background: var(--primary);
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .error {
    color: var(--danger);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 8px 12px;
    margin: 0;
  }
  dt {
    color: var(--text-muted);
  }
  dd {
    margin: 0;
    text-align: right;
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: 6px;
  }
  .fav {
    width: 40px;
    height: 40px;
    padding: 0;
    display: grid;
    place-items: center;
    background: var(--surface-2);
    color: var(--text-muted);
    border: 1px solid var(--line);
  }
  .fav.on {
    color: var(--peach);
  }
  .wrap {
    flex-wrap: wrap;
  }
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .tag {
    background: var(--surface-2);
    color: var(--text-soft);
    font-weight: 500;
    font-size: 12px;
    padding: 3px 10px;
    border-radius: 7px;
  }
  .tag-input {
    width: 70px;
    font-size: 12px;
    padding: 3px 8px;
    border: 1px dashed var(--line-2);
    background: none;
    border-radius: 7px;
  }
  .mini {
    font-size: 12px;
    padding: 2px 6px;
  }
  .gain {
    display: grid;
    grid-template-columns: 64px 1fr 40px;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }
  input[type='range'] {
    accent-color: var(--accent);
  }
  .pct {
    text-align: right;
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
</style>
