<script>
  // UniClip's own tray menu (tray_menu.rs, Tray menu board). Esc or clicking elsewhere closes it.
  import { invoke } from '@tauri-apps/api/core';
  import { listen } from '@tauri-apps/api/event';
  import { settings } from './settings.svelte.js';

  document.documentElement.style.background = 'transparent';
  document.body.style.background = 'transparent';

  let status = $state(null);
  let keys = $state({});
  let desktop = $state(settings.value?.desktop_clipping ?? false);
  invoke('get_status').then((s) => (status = s));
  invoke('get_hotkeys').then((rows) => (keys = Object.fromEntries(rows.map((r) => [r.action, r.label]))));
  $effect(() => {
    const off = listen('status', (e) => (status = e.payload));
    const esc = (e) => e.key === 'Escape' && invoke('tray_action', { action: 'close' });
    addEventListener('keydown', esc);
    return () => {
      off.then((f) => f());
      removeEventListener('keydown', esc);
    };
  });

  const act = (action) => invoke('tray_action', { action });
  function toggleDesktop() {
    desktop = !desktop;
    act('desktop_clipping');
  }
  let line = $derived(!status ? '' : status.paused ? 'Buffer Paused' : desktop ? 'Buffer Running · Desktop When No Game' : 'Buffer Running · Games Only');
</script>

<div class="menu" role="menu" aria-label="UniClip">
  <header>
    <img src="/icon.svg" alt="" width="30" height="30" />
    <div>
      <b>UniClip</b>
      <span class:off={status?.paused}><i class="dot" aria-hidden="true"></i>{line}</span>
    </div>
  </header>
  <button class="item" role="menuitem" onclick={() => act('save_clip')} disabled={!status?.running}>Save Clip {#if keys.save_clip}<kbd>{keys.save_clip}</kbd>{/if}</button>
  <button class="item" role="menuitem" onclick={() => act('screenshot')} disabled={!status?.running}>Screenshot {#if keys.screenshot}<kbd>{keys.screenshot}</kbd>{/if}</button>
  <hr />
  <div class="item row">
    <span>Pause Buffer</span>
    <button class="switch small" role="menuitemcheckbox" aria-label="Pause buffer" aria-checked={!!status?.paused} onclick={() => act('pause')}></button>
  </div>
  <div class="item row">
    <span>Desktop Clipping<small>Clip the desktop when no game is running</small></span>
    <button class="switch small" role="menuitemcheckbox" aria-label="Desktop clipping" aria-checked={desktop} onclick={toggleDesktop}></button>
  </div>
  <hr />
  <button class="item" role="menuitem" onclick={() => act('open_app')}>Open UniClip</button>
  <button class="item" role="menuitem" onclick={() => act('quit')}>Quit</button>
</div>

<style>
  .menu {
    position: fixed;
    inset: 4px;
    display: flex;
    flex-direction: column;
    padding: 8px;
    border-radius: 14px;
    border: 1px solid var(--line-2);
    background: var(--glass);
    box-shadow: 0 12px 32px rgba(0, 0, 0, 0.4);
    animation: pop 0.14s ease-out;
  }
  header {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 6px 8px 10px;
  }
  header div {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  header span {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--accent);
    white-space: nowrap;
  }
  header span.off {
    color: var(--text-dim);
  }
  .dot {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: currentColor;
  }
  .item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    min-height: 36px;
    padding: 6px 10px;
    border-radius: 8px;
    background: none;
    color: var(--text);
    font-weight: 500;
    text-align: left;
  }
  button.item:hover:not(:disabled) {
    background: var(--hover);
  }
  button.item:disabled {
    color: var(--text-dim);
    cursor: default;
  }
  .row span {
    display: flex;
    flex-direction: column;
  }
  small {
    font-size: 11px;
    font-weight: 400;
    color: var(--text-dim);
  }
  kbd {
    font: 11px var(--font-ui);
    color: var(--text-muted);
  }
  hr {
    width: 100%;
    margin: 4px 0;
    border: 0;
    border-top: 1px solid var(--line);
  }
  .switch.small {
    width: 36px;
    height: 22px;
    padding: 3px;
  }
  .switch.small::after {
    width: 16px;
    height: 16px;
  }
  .switch.small[aria-checked='true']::after {
    transform: translateX(14px);
  }
  @keyframes pop {
    from {
      opacity: 0;
      transform: translateY(6px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .menu {
      animation: none;
    }
  }
</style>
