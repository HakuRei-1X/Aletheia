<script lang="ts">
  import type { NativeGrade } from './api';
  import { fastColorId, fastColorProgram } from './fastColor';

  let { grade, sourceHeight }: { grade: NativeGrade; sourceHeight: number } = $props();
  const program = $derived(fastColorProgram(grade, sourceHeight >= 720));
</script>

<svg class="filters" width="0" height="0" aria-hidden="true">
  <filter id={fastColorId} color-interpolation-filters="sRGB" x="0%" y="0%" width="100%" height="100%">
    {#if program.eq}
      <feColorMatrix type="matrix" values={program.forward} />
      <feColorMatrix type="matrix" values={program.eq} />
      <feColorMatrix type="matrix" values={program.reverse} />
    {/if}
    {#each program.rgb as values}
      <feColorMatrix type="matrix" {values} />
    {/each}
    {#if program.gamma || program.chroma}
      <feColorMatrix type="matrix" values={program.forward} />
      {#if program.gamma}
        <feComponentTransfer><feFuncR type="gamma" amplitude="1" exponent={program.gamma} offset="0" /></feComponentTransfer>
      {/if}
      {#if program.chroma}<feColorMatrix type="matrix" values={program.chroma} />{/if}
      <feColorMatrix type="matrix" values={program.reverse} />
    {/if}
    {#if program.posterize}
      <feComponentTransfer>
        <feFuncR type="discrete" tableValues={program.posterize} />
        <feFuncG type="discrete" tableValues={program.posterize} />
        <feFuncB type="discrete" tableValues={program.posterize} />
      </feComponentTransfer>
    {/if}
    {#if program.duotone}<feColorMatrix type="matrix" values={program.duotone} />{/if}
  </filter>
</svg>

<style>
  .filters { position: absolute; pointer-events: none; }
</style>
