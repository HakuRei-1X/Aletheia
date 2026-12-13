<script lang="ts" module>
  const marks = {
    undo: 'M6 3 2 7l4 4M2.5 7h7.25a4 4 0 0 1 0 8H8',
    redo: 'm12 3 4 4-4 4m3.5-4H8.25a4 4 0 0 0 0 8H10',
    search: 'M12.5 7.5a5 5 0 1 1-10 0 5 5 0 1 1 10 0Zm-1.4 3.6 4.4 4.4',
    inspector: 'M3 3.5h12q1 0 1 1v9q0 1-1 1H3q-1 0-1-1v-9q0-1 1-1ZM11 4v10',
    select: 'M3.5 2 15 9l-5 1 2.8 5-2.4 1.3L7.5 11l-4 3Z',
    blade: 'm2 11 9-9 5 5-9 9-5-5Zm4.5 0 4.5-4.5m-3 1 2.5 2.5',
    snap: 'M2.5 3h4v6.5a2.5 2.5 0 0 0 5 0V3h4v6.5a6.5 6.5 0 0 1-13 0V3Zm0 3h4m5 0h4',
    beats: 'M1.5 9h3L7 3l3.5 12L13 9h3.5',
    trash: 'M2.5 5H15.5M6.5 5V2.5h5V5M4 5l.8 10.5h8.4L14 5m-6.7 3v4.5m3.4-4.5v4.5',
    ideas: 'M6.5 4h9m-9 5h9m-9 5h9M2.5 4H3m-.5 5H3m-.5 5H3',
    send: 'M9 15V3m-5 5 5-5 5 5',
    stop: 'M5 5h8v8H5Z',
    close: 'm4 4 10 10M14 4 4 14',
    expand: 'M10 2.5h5.5V8m0-5.5L8 10M6.5 4H3v11h11v-3.5',
    settings: 'M2 5h3m4 0h7m-14 8h7m4 0h3M9 5a2 2 0 1 1-4 0 2 2 0 0 1 4 0Zm4 8a2 2 0 1 1-4 0 2 2 0 0 1 4 0Z',
    web: 'M16 9A7 7 0 1 1 2 9a7 7 0 1 1 14 0ZM2 9h14M9 2c-4 3-4 11 0 14 4-3 4-11 0-14Z',
    sound: 'M2 6.5h3L9 3v12l-4-3.5H2zM12 6a4.5 4.5 0 0 1 0 6m2.4-8a7.5 7.5 0 0 1 0 10',
    muted: 'M2 6.5h3L9 3v12l-4-3.5H2zM12 7l4 4m0-4-4 4',
    check: 'm3 9 4 4 8-8',
  } as const;
</script>

<script lang="ts">
  let { name, size = 15 }: {name: keyof typeof marks; size?: number} = $props();
</script>

<svg aria-hidden="true" class="editor-icon" width={size} height={size} viewBox="0 0 18 18"
  fill={name === 'stop' ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.55"
  stroke-linecap="round" stroke-linejoin="round">
  <path d={marks[name]} />
</svg>

<style>
  svg { display: block; flex: none; pointer-events: none; }
</style>
