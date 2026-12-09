<script>
  // The "Clipping is on" card (overlay.rs). Text comes in the URL: t=title, s=subtitle.
  const params = new URLSearchParams(location.hash.split('?')[1] ?? '');
  const title = params.get('t') ?? '';
  const sub = params.get('s') ?? '';
  document.documentElement.style.background = 'transparent';
  document.body.style.background = 'transparent';
</script>

<div class="card" role="status">
  <img src="/icon.svg" alt="" width="36" height="36" />
  <div>
    <strong><span class="dot" aria-hidden="true"></span>{title}</strong>
    <span>{sub}</span>
  </div>
</div>

<style>
  .card {
    position: fixed;
    inset: 4px;
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 0 18px;
    border-radius: 14px;
    border: 1px solid transparent;
    background:
      linear-gradient(rgba(16, 21, 37, 0.96), rgba(16, 21, 37, 0.96)) padding-box,
      linear-gradient(135deg, rgba(196, 127, 160, 0.7), rgba(127, 141, 224, 0.5)) border-box;
    animation: life 3.5s ease forwards;
  }
  div div {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  strong {
    display: flex;
    align-items: center;
    gap: 8px;
    font: 600 15px var(--font-ui);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  span {
    font-size: 13px;
    color: var(--text-muted);
  }
  .dot {
    flex: none;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--peach);
  }
  @keyframes life {
    0% { opacity: 0; transform: translateY(-8px); }
    8%, 85% { opacity: 1; transform: none; }
    100% { opacity: 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .card { animation: none; }
  }
</style>
