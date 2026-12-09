<script module lang="ts">
  export type Tool = 'bits' | 'regex' | 'bigo' | 'complexidade';
</script>

<script lang="ts">
  // Área de ferramentas: uma por vez, escolhida no cabeçalho do app.
  import BitsTool from './BitsTool.svelte';
  import RegexTool from './RegexTool.svelte';
  import BigOTool from './BigOTool.svelte';
  import ComplexityTool from './ComplexityTool.svelte';

  interface Props {
    tool: Tool;
    /** O código do editor principal (o analisador trabalha sobre ele). */
    code: string;
    fontSize: number;
    readonly: boolean;
    onchange: (code: string) => void;
  }
  let { tool, code, fontSize, readonly, onchange }: Props = $props();
</script>

<div class="tools">
  {#if tool === 'bits'}
    <BitsTool />
  {:else if tool === 'regex'}
    <RegexTool />
  {:else if tool === 'bigo'}
    <BigOTool />
  {:else if tool === 'complexidade'}
    <ComplexityTool {code} {fontSize} {readonly} {onchange} />
  {/if}
</div>

<style>
  .tools {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
</style>
