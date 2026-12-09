<script>
  // Weekly stats strip (Library board): this week's clips, space, top game and Discord shares,
  // each with a 7-day mini bar chart (today on the right, highlighted).
  import { formatSize } from './format.js';
  let { clips } = $props();

  const DAY = 86400;
  const stats = $derived.by(() => {
    const today = new Date();
    today.setHours(0, 0, 0, 0);
    const start = today.getTime() / 1000 - 6 * DAY;
    const day = (t) => Math.floor((t - start) / DAY);
    const week = clips.filter((c) => c.modified >= start);
    const perDay = (items, val = () => 1) => {
      const bars = Array(7).fill(0);
      for (const it of items) if (day(it.t) >= 0 && day(it.t) < 7) bars[day(it.t)] += val(it);
      return bars;
    };
    const byGame = new Map();
    for (const c of week) byGame.set(c.game, (byGame.get(c.game) ?? 0) + 1);
    const games = [...byGame].sort((a, b) => b[1] - a[1]);
    const shares = clips.flatMap((c) => (c.shares ?? []).map((t) => ({ t })));
    const items = week.map((c) => ({ t: c.modified, size: c.size }));
    return [
      ['Clips This Week', String(week.length), perDay(items)],
      ['Saved This Week', formatSize(week.reduce((n, c) => n + c.size, 0)), perDay(items, (i) => i.size)],
      ['Top Game', games[0]?.[0] ?? 'None Yet', games.slice(0, 7).map((g) => g[1]).concat(Array(7).fill(0)).slice(0, 7)],
      ['Shared to Discord', String(shares.filter((s) => s.t >= start).length), perDay(shares)],
    ].map(([label, value, arr], i) => {
      const mx = Math.max(...arr) || 1;
      // The top-game chart ranks games, so its first bar is the highlight; the others end on today.
      const hi = i === 2 ? 0 : 6;
      return { label, value, bars: arr.map((v, j) => ({ h: Math.max(3, Math.round((v / mx) * 32)), hi: j === hi })) };
    });
  });
</script>

<div class="stats">
  {#each stats as st (st.label)}
    <div class="stat">
      <div class="text">
        <span>{st.label}</span>
        <b title={st.value}>{st.value}</b>
      </div>
      <div class="bars" aria-hidden="true">
        {#each st.bars as b, j (j)}<i class:hi={b.hi} style:height="{b.h}px"></i>{/each}
      </div>
    </div>
  {/each}
</div>

<style>
  .stats {
    display: grid;
    grid-template-columns: repeat(4, 1fr);
    gap: 12px;
    margin-bottom: 18px;
  }
  .stat {
    display: flex;
    align-items: flex-end;
    gap: 12px;
    padding: 12px 14px;
    border-radius: 12px;
    background: var(--panel);
    border: 1px solid var(--line);
  }
  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .text span {
    font-size: 12px;
    color: var(--text-muted);
  }
  .text b {
    font: 600 22px/1.1 var(--font-title);
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .bars {
    display: flex;
    align-items: flex-end;
    gap: 3px;
    height: 32px;
  }
  .bars i {
    width: 5px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--indigo) 55%, transparent);
  }
  .bars i.hi {
    background: var(--peach);
  }
</style>
