<script>
  // Clip Carousel (Library board, FEATURES.md): featured clips of the week or month. The current
  // slide plays its highlight muted, then the next one comes in. One video at a time, and only
  // while the window is focused and visible.
  import { convertFileSrc } from '@tauri-apps/api/core';
  import GameIcon from './GameIcon.svelte';
  import { settings, saveSettings } from './settings.svelte.js';

  let { clips, onopen } = $props();

  let range = $state('week');
  let ci = $state(0);
  let progress = $state(0);
  let paused = $state(settings.value?.carousel_paused ?? false);
  let active = $state(document.hasFocus() && !document.hidden);
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  let auto = $state(!reduced && (settings.value?.carousel_auto ?? true));
  let muted = $state(settings.value?.carousel_muted ?? false);
  // Scrolling over the Carousel sets its volume (until the app closes); 0% mutes.
  let volume = $state(0.6);
  // The level shows on the mute button while you change it, then fades.
  let showLevel = $state(false);
  let levelTimer;
  function wheel(e) {
    e.preventDefault();
    volume = Math.round(Math.max(0, Math.min(1, volume - e.deltaY * 0.0008)) * 100) / 100;
    showLevel = true;
    clearTimeout(levelTimer);
    levelTimer = setTimeout(() => (showLevel = false), 1200);
    if (muted !== (volume === 0)) {
      muted = volume === 0;
      saveSettings({ carousel_muted: muted });
    }
  }
  let video = $state();

  // Pinned first, then favorites, clips with markers, most shared and watched; newest breaks ties.
  // Too few in the period: the newest clips fill in.
  const list = $derived.by(() => {
    const since = Date.now() / 1000 - (range === 'week' ? 7 : 30) * 86400;
    const pool = clips.filter((c) => c.kind === 'clip' && c.feature !== -1 && c.duration);
    const score = (c) => (c.feature === 1 ? 1e6 : 0) + (c.fav ? 1e4 : 0) + (c.markers?.length ? 1e3 : 0) + (c.shares?.length ?? 0) * 20 + (c.views ?? 0);
    const why = (c) => (c.feature === 1 ? 'Pinned' : c.fav ? 'Favorite' : c.markers?.length ? 'Marked Moment' : c.shares?.length ? 'Shared' : c.views ? 'Watched' : 'New');
    let picked = pool.filter((c) => c.feature === 1 || c.modified >= since).sort((a, b) => score(b) - score(a) || b.modified - a.modified);
    if (picked.length < 5) picked = [...picked, ...pool.filter((c) => !picked.includes(c)).sort((a, b) => b.modified - a.modified)];
    return picked.slice(0, 8).map((c) => ({ ...c, why: why(c), ...highlight(c) }));
  });

  // A few seconds around the first marker, else the middle of the clip.
  function highlight(c) {
    const d = c.duration;
    const at = c.markers?.length ? c.markers[0] : d / 2;
    const from = Math.max(0, Math.min(at - 4, d - 8));
    return { from, to: Math.min(d, from + 8) };
  }

  const cur = $derived(list.length ? list[ci % list.length] : null);
  const next = $derived(list.length > 1 ? list[(ci + 1) % list.length] : null);
  const playing = $derived(active && !paused && !!cur);

  $effect(() => {
    const update = () => (active = document.hasFocus() && !document.hidden);
    for (const ev of ['focus', 'blur']) addEventListener(ev, update);
    document.addEventListener('visibilitychange', update);
    return () => {
      for (const ev of ['focus', 'blur']) removeEventListener(ev, update);
      document.removeEventListener('visibilitychange', update);
    };
  });
  $effect(() => {
    if (!video) return;
    if (playing) video.play().catch(() => {});
    else video.pause();
  });

  function go(i) {
    ci = (i + list.length) % list.length;
    progress = 0;
  }
  function started() {
    video.currentTime = cur.from;
  }
  function tick() {
    const t = video.currentTime;
    progress = Math.max(0, Math.min(1, (t - cur.from) / (cur.to - cur.from)));
    if (t >= cur.to) {
      if (auto && list.length > 1) go(ci + 1);
      else video.currentTime = cur.from;
    }
  }
  function toggleMute() {
    muted = !muted;
    if (!muted && volume === 0) volume = 0.6;
    saveSettings({ carousel_muted: muted });
  }
  function toggleAuto() {
    auto = !auto;
    saveSettings({ carousel_auto: auto });
  }
  function offset(i) {
    let off = i - ci;
    const n = list.length;
    if (off > n / 2) off -= n;
    if (off < -n / 2) off += n;
    return off;
  }
</script>

{#if list.length}
  <section class="carousel" aria-roledescription="carousel" aria-label="Featured clips">
    <div class="head">
      <h2>Clip Carousel</h2>
      <span class="sub">{range === 'week' ? 'Your Best of This Week' : 'Your Best of This Month'} · {list.length} clips</span>
      <span class="grow"></span>
      <div class="seg" role="radiogroup" aria-label="Featured from">
        {#each [['week', 'This Week'], ['month', 'This Month']] as [id, label] (id)}
          <button role="radio" aria-checked={range === id} onclick={() => ((range = id), go(0))}>{label}</button>
        {/each}
      </div>
      <button class="ctl" aria-pressed={auto} onclick={toggleAuto}>{auto ? '❚❚ Auto-Scroll On' : '▶ Auto-Scroll Off'}</button>
      <button class="ctl sq" onclick={() => go(ci - 1)} aria-label="Previous clip">‹</button>
      <button class="ctl sq" onclick={() => go(ci + 1)} aria-label="Next clip">›</button>
    </div>
    <div class="stage" role="group" onwheel={wheel}>
      <div class="amb" aria-hidden="true" style:background="radial-gradient(ellipse 60% 70% at 50% 50%, {cur?.tint ?? '#3a46a8'}, transparent 70%)"></div>
      {#each list as c, i (c.path)}
        {@const off = offset(i)}
        {@const a = Math.abs(off)}
        <button
          class="slide"
          class:cur={off === 0}
          aria-hidden={off !== 0}
          tabindex={off === 0 ? 0 : -1}
          style:transform="translateX({off * 360}px) scale({off === 0 ? 1 : a === 1 ? 0.74 : 0.6})"
          style:opacity={off === 0 ? 1 : a === 1 ? 0.55 : a === 2 ? 0.18 : 0}
          style:z-index={20 - a}
          onclick={() => (off === 0 ? onopen(c) : go(i))}
          aria-label="Open {c.title}"
        >
          {#if c.thumb}<img src={convertFileSrc(c.thumb)} alt="" />{/if}
          {#if off === 0}
            <video bind:this={video} src={convertFileSrc(c.path)} {muted} bind:volume playsinline preload="auto" onloadedmetadata={started} ontimeupdate={tick}></video>
          {/if}
          <span class="fade"></span>
          <span class="badge"><i></i>{off === 0 ? (playing ? 'Playing Highlight' : 'Paused on Highlight') : 'Up Next'}</span>
          <span class="why">{c.why}</span>
          <span class="info">
            <GameIcon game={c.game} size={28} />
            <span><b>{c.title}</b><small>{c.game}</small></span>
          </span>
          {#if off === 0}<span class="prog"><i style:width="{progress * 100}%"></i></span>{/if}
        </button>
      {/each}
      {#if next && progress > 0.6}<video class="pre" src={convertFileSrc(next.path)} preload="auto" muted aria-hidden="true"></video>{/if}
      <button class="play" onclick={() => ((paused = !paused), saveSettings({ carousel_paused: paused }))} aria-label={paused ? 'Play' : 'Pause'} title={paused ? 'Play' : 'Pause'}>
        <svg width="14" height="14" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true">{#if paused}<path d="M7 5v14l12-7z" />{:else}<path d="M6 5h4v14H6zM14 5h4v14h-4z" />{/if}</svg>
      </button>
      <button class="mute" onclick={toggleMute} aria-label={muted ? 'Turn sound on' : 'Mute'} title="Scroll over the Carousel to change the volume">
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 9h4l5-4v14l-5-4H4z" /><path d={muted ? 'M16 9l5 6M21 9l-5 6' : 'M16 8.5a5 5 0 0 1 0 7M18.5 6a8.5 8.5 0 0 1 0 12'} /></svg>
        <span class="lvl">{muted ? 'Muted' : 'Sound On'}<b class:show={showLevel && !muted}>{Math.round(volume * 100)}%</b></span>
      </button>
      <div class="dots" role="tablist" aria-label="Choose clip">
        {#each list as c, i (c.path)}
          <button role="tab" aria-selected={i === ci} aria-label={c.title} onclick={() => go(i)}></button>
        {/each}
      </div>
    </div>
  </section>
{/if}

<style>
  .carousel {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin-bottom: 18px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  h2 {
    margin: 0;
    font: 600 18px var(--font-title);
  }
  .sub {
    font-size: 13px;
    color: var(--text-muted);
  }
  .grow {
    flex: 1;
  }
  .seg {
    display: flex;
    gap: 2px;
    padding: 3px;
    border-radius: 9px;
    background: var(--field);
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
  .ctl {
    height: 34px;
    padding: 0 12px;
    border-radius: 9px;
    border: 1px solid var(--field-line);
    background: var(--field);
    color: var(--text-soft);
    font-size: 13px;
    font-weight: 500;
  }
  .ctl[aria-pressed='true'] {
    color: var(--accent);
  }
  .ctl.sq {
    width: 34px;
    padding: 0;
    font-size: 16px;
    color: var(--text);
  }
  .stage {
    position: relative;
    height: 300px;
    border-radius: 16px;
    overflow: hidden;
    background: #070a13;
    border: 1px solid var(--line);
  }
  .amb {
    position: absolute;
    inset: -40px;
    filter: blur(50px);
    opacity: 0.55;
    transition: background 1s ease;
  }
  .slide {
    position: absolute;
    left: 50%;
    top: 50%;
    width: 480px;
    aspect-ratio: 16 / 9;
    margin: -135px 0 0 -240px;
    padding: 0;
    border-radius: 12px;
    overflow: hidden;
    background: #0e1220;
    color: #eceaf2;
    font-weight: 400;
    text-align: left;
    filter: saturate(0.6) brightness(0.7);
    transition:
      transform 0.6s cubic-bezier(0.2, 0.8, 0.2, 1),
      opacity 0.6s ease,
      filter 0.6s ease;
  }
  .slide.cur {
    filter: none;
    box-shadow: 0 18px 50px rgba(0, 0, 0, 0.6);
  }
  .slide img,
  .slide video {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .pre {
    position: absolute;
    width: 1px;
    height: 1px;
    opacity: 0;
    pointer-events: none;
  }
  .fade {
    position: absolute;
    inset: 0;
    background: linear-gradient(180deg, transparent 50%, rgba(5, 7, 13, 0.85));
  }
  .badge,
  .why {
    position: absolute;
    top: 10px;
    height: 24px;
    padding: 0 9px;
    border-radius: 7px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 600;
  }
  .badge {
    left: 10px;
    background: rgba(5, 7, 13, 0.72);
  }
  .badge i {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: #878ca3;
  }
  .cur .badge i {
    background: #ffc9a3;
  }
  .why {
    right: 10px;
    background: rgba(226, 180, 166, 0.18);
    border: 1px solid rgba(226, 180, 166, 0.4);
    color: #f0cfc4;
    font-weight: 500;
  }
  .info {
    position: absolute;
    left: 14px;
    right: 14px;
    bottom: 14px;
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .info > span {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .info b {
    font-size: 15px;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .info small {
    font-size: 12px;
    color: #cacde0;
  }
  .prog {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    background: rgba(255, 255, 255, 0.12);
  }
  .prog i {
    display: block;
    height: 100%;
    background: linear-gradient(90deg, #c47fa0, #ffc9a3);
  }
  .play {
    position: absolute;
    left: 14px;
    bottom: 12px;
    z-index: 50;
    width: 30px;
    height: 30px;
    padding: 0;
    border-radius: 8px;
    display: grid;
    place-items: center;
    background: rgba(5, 7, 13, 0.75);
    color: #eceaf2;
  }
  .mute {
    position: absolute;
    right: calc(50% - 232px);
    bottom: 54px;
    z-index: 50;
    height: 30px;
    padding: 0 10px;
    border-radius: 8px;
    background: rgba(5, 7, 13, 0.75);
    color: #eceaf2;
    font-size: 12px;
    font-weight: 500;
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .lvl {
    position: relative;
  }
  .lvl b {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    background: rgba(5, 7, 13, 0.95);
    font-weight: 600;
    opacity: 0;
    transition: opacity 0.6s ease;
  }
  .lvl b.show {
    opacity: 1;
    transition: none;
  }
  .dots {
    position: absolute;
    left: 0;
    right: 0;
    bottom: 12px;
    z-index: 50;
    display: flex;
    justify-content: center;
    gap: 6px;
  }
  .dots button {
    width: 6px;
    height: 6px;
    padding: 0;
    border-radius: 3px;
    background: rgba(255, 255, 255, 0.3);
    transition: width 0.3s ease;
  }
  .dots button[aria-selected='true'] {
    width: 22px;
    background: #ffc9a3;
  }
  @media (prefers-reduced-motion: reduce) {
    .slide,
    .amb,
    .dots button {
      transition: none;
    }
  }
</style>
