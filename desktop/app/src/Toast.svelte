<script>
  // "Clip Saved" toast (toast.rs): Open shows the clip in the window, Compress makes a 20 MB
  // Discord copy and puts it on the clipboard. Shown in the window, or alone in a small window.
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { formatDuration, formatSize } from './format.js';
  import Logo from './Logo.svelte';

  let { data, onopen, onclose } = $props();
  // null, or { progress } while compressing, then { done } or { error }.
  let job = $state(null);
  let hover = $state(false);

  // Closes itself after a while, but not while compressing or under the mouse.
  $effect(() => {
    if (hover || (job && !job.done && !job.error)) return;
    const t = setTimeout(onclose, job ? 4000 : 6000);
    return () => clearTimeout(t);
  });
  $effect(() => {
    const off = listen('export', (e) => {
      if (!job) return;
      const u = e.payload;
      job = u.error ? { error: u.error } : u.count != null || u.done ? { done: true } : { progress: u.progress };
    });
    return () => off.then((f) => f());
  });

  function compress() {
    job = { progress: 0 };
    invoke('compress_clips', { paths: [data.path], targetMb: 20 }).catch((e) => (job = { error: String(e) }));
  }
</script>

<div class="toast" role="status" onpointerenter={() => (hover = true)} onpointerleave={() => (hover = false)}>
  <div class="top">
    <Logo size={34} />
    <div class="text">
      <strong><span class="dot" aria-hidden="true"></span>{data.title.endsWith('(Recording)') ? 'Recording Saved' : 'Clip Saved'}</strong>
      <span>{[data.game, data.duration && formatDuration(data.duration), data.size && formatSize(data.size)].filter(Boolean).join(' · ')}</span>
    </div>
    <button class="x" onclick={onclose} aria-label="Dismiss">×</button>
  </div>
  {#if job?.error}
    <p class="note err">Couldn't Compress: {job.error}</p>
  {:else if job?.done}
    <p class="note ok">Copied. Paste It in Discord.</p>
  {:else if job}
    <div class="bar" role="progressbar" aria-label="Compressing" aria-valuenow={Math.round(job.progress * 100)}><i style:width="{job.progress * 100}%"></i></div>
  {:else}
    <div class="actions">
      <button class="primary" onclick={() => onopen(data.path)}>Open</button>
      <button class="ghost" onclick={compress}>Compress for Discord</button>
    </div>
  {/if}
</div>

<style>
  .toast {
    width: 372px;
    box-sizing: border-box;
    padding: 14px 16px;
    border-radius: 14px;
    border: 1px solid transparent;
    background:
      linear-gradient(rgba(16, 21, 37, 0.97), rgba(16, 21, 37, 0.97)) padding-box,
      linear-gradient(135deg, rgba(196, 127, 160, 0.7), rgba(127, 141, 224, 0.5)) border-box;
    display: flex;
    flex-direction: column;
    gap: 12px;
    animation: enter 0.35s cubic-bezier(0.2, 0.9, 0.3, 1.2);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
    flex: 1;
  }
  strong {
    display: flex;
    align-items: center;
    gap: 8px;
    font: 600 15px var(--font-ui);
  }
  .text span {
    font-size: 13px;
    color: var(--text-muted);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--peach);
  }
  .x {
    background: none;
    color: var(--text-muted);
    font-size: 18px;
    padding: 2px 6px;
  }
  .actions {
    display: flex;
    gap: 8px;
  }
  .actions button {
    flex: 1;
    padding: 7px 10px;
    font-size: 13px;
  }
  .bar {
    height: 6px;
    border-radius: 3px;
    background: var(--surface-2);
    overflow: hidden;
  }
  .bar i {
    display: block;
    height: 100%;
    background: var(--indigo);
    transition: width 0.2s;
  }
  .note {
    margin: 0;
    font-size: 13px;
  }
  .ok {
    color: var(--peach);
  }
  .err {
    color: #f3a3a3;
  }
  @keyframes enter {
    from {
      opacity: 0;
      transform: translateY(-10px) scale(0.97);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .toast {
      animation: none;
    }
  }
</style>
