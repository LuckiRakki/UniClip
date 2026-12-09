<script>
  // The toast alone in its own small window, when the main window isn't on screen.
  import { invoke } from '@tauri-apps/api/core';
  import Toast from './Toast.svelte';
  const data = JSON.parse(new URLSearchParams(location.hash.split('?')[1] ?? '').get('d') ?? '{}');
  document.documentElement.style.background = 'transparent';
  document.body.style.background = 'transparent';
</script>

<div style="padding: 4px">
  <Toast {data} onopen={(path) => invoke('open_in_app', { path })} onclose={() => invoke('close_toast')} />
</div>
