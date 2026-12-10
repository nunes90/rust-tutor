<script lang="ts">
  // Escolher a pasta de um projeto Cargo navegando pelas pastas que o
  // servidor enxerga. O diálogo de pasta do navegador não serve: ele entrega
  // os arquivos à página, mas não o caminho, e o servidor precisa do caminho
  // para compilar ali e para o "Recarregar".
  import { onMount, tick } from 'svelte';
  import { listDirs, type DirListing } from './api';
  import { childPath, crumbs, filterEntries, tildePath } from './folders';

  interface Props {
    /** Onde começar: o caminho digitado, se houver; senão, a pasta do usuário. */
    start: string;
    onpick: (path: string) => void;
    onclose: () => void;
  }

  let { start, onpick, onclose }: Props = $props();

  let dialog = $state<HTMLDialogElement>();
  let filterInput = $state<HTMLInputElement>();
  let listing = $state<DirListing | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let filter = $state('');

  const shown = $derived(listing ? filterEntries(listing.entries, filter) : []);
  const path = $derived(listing ? crumbs(listing.path, listing.home) : []);

  async function go(target: string): Promise<boolean> {
    loading = true;
    error = null;
    try {
      listing = await listDirs(target);
      filter = '';
      await tick();
      filterInput?.focus();
      return true;
    } catch (e) {
      error = (e as Error).message;
      return false;
    } finally {
      loading = false;
    }
  }

  onMount(async () => {
    dialog?.showModal();
    // o caminho digitado pode ser o de um projeto (abre a pasta dele) ou não
    // existir mais (cai na pasta do usuário)
    if (!(start.trim() && (await go(start.trim())))) await go('');
  });

  function pick(target: string) {
    onpick(target);
    dialog?.close();
  }

  function onFilterKey(e: KeyboardEvent) {
    if (e.key === 'Enter' && listing && shown.length === 1) {
      e.preventDefault();
      go(childPath(listing.path, shown[0].name));
    } else if (e.key === 'Backspace' && !filter && listing?.parent) {
      e.preventDefault();
      go(listing.parent);
    }
  }
</script>

<dialog bind:this={dialog} class="picker" aria-labelledby="picker-title" onclose={onclose}>
  <header>
    <h2 id="picker-title">Escolher o projeto Cargo</h2>
    <button class="btn" type="button" onclick={() => dialog?.close()}>Fechar</button>
  </header>

  <nav class="crumbs" aria-label="Pasta atual">
    {#each path as c, i (c.path)}
      {#if i > 0 && path[i - 1].label !== '/'}<span class="sep" aria-hidden="true">/</span>{/if}
      <button
        type="button"
        class="crumb mono"
        aria-current={i === path.length - 1 ? 'location' : undefined}
        onclick={() => go(c.path)}
        disabled={loading}>{c.label}</button
      >
    {/each}
  </nav>

  <div class="tools">
    <input
      bind:this={filterInput}
      bind:value={filter}
      onkeydown={onFilterKey}
      class="filter"
      placeholder="Filtrar pastas"
      aria-label="Filtrar pastas"
      spellcheck="false"
      autocomplete="off"
    />
    <button class="btn" type="button" onclick={() => listing?.parent && go(listing.parent)} disabled={loading || !listing?.parent}
      >Subir</button
    >
  </div>

  {#if error}<p class="error" role="alert">{error}</p>{/if}

  <ul class="list" aria-busy={loading}>
    {#each shown as e (e.name)}
      <li class:cargo={e.cargo}>
        <button type="button" class="enter" onclick={() => listing && go(childPath(listing.path, e.name))} disabled={loading}>
          <span class="name">{e.name}</span>
          {#if e.cargo}<span class="tag">Cargo</span>{/if}
        </button>
        {#if e.cargo}
          <button type="button" class="btn small" onclick={() => listing && pick(childPath(listing.path, e.name))}>Abrir</button>
        {/if}
      </li>
    {:else}
      {#if listing && !loading}
        <li class="empty">{filter ? 'Nenhuma pasta com esse nome.' : 'Nenhuma subpasta aqui.'}</li>
      {/if}
    {/each}
  </ul>
  {#if listing?.truncated}<p class="note">Só as primeiras 1000 pastas aparecem; use o filtro.</p>{/if}

  <footer>
    {#if listing?.cargo}
      <span class="here">{tildePath(listing.path, listing.home)} é um projeto Cargo.</span>
      <button type="button" class="btn primary" onclick={() => listing && pick(listing.path)}>Abrir esta pasta</button>
    {:else}
      <span class="here soft">Entre numa pasta com <code>Cargo.toml</code> ou use "Abrir" ao lado dela.</span>
    {/if}
  </footer>
</dialog>

<style>
  .picker {
    width: min(40rem, calc(100vw - 2rem));
    max-height: min(36rem, calc(100vh - 2rem));
    padding: 0;
    border: 1px solid var(--rule);
    border-radius: 6px;
    background: var(--surface);
    color: var(--ink);
    font-family: var(--font-ui);
  }
  .picker[open] {
    display: flex;
    flex-direction: column;
  }
  .picker::backdrop {
    background: color-mix(in srgb, var(--ink) 35%, transparent);
  }
  header,
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.75rem;
    padding: 0.6rem 1rem;
  }
  header {
    border-bottom: 1px solid var(--rule-soft);
  }
  footer {
    border-top: 1px solid var(--rule-soft);
    min-height: 3rem;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-2);
  }
  .crumbs {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.1rem;
    padding: 0.6rem 1rem 0;
  }
  .crumb {
    border: 0;
    background: none;
    color: var(--oxide);
    padding: 0.15rem 0.3rem;
    border-radius: var(--radius-control);
    font-size: var(--fs-0);
    cursor: pointer;
  }
  .crumb:hover:not(:disabled) {
    background: var(--oxide-soft);
  }
  .crumb[aria-current] {
    color: var(--ink);
    font-weight: 700;
  }
  .sep {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .tools {
    display: flex;
    gap: 0.4rem;
    padding: 0.5rem 1rem;
  }
  .filter {
    flex: 1;
    min-width: 0;
    height: 2rem;
    padding: 0 0.5rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--paper);
    color: var(--ink);
    font-size: var(--fs-1);
  }
  .list {
    flex: 1;
    min-height: 8rem;
    margin: 0;
    padding: 0 0.5rem;
    overflow-y: auto;
    list-style: none;
  }
  .list li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
    border-bottom: 1px solid var(--rule-soft);
  }
  .enter {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 0.5rem;
    min-width: 0;
    padding: 0.45rem 0.5rem;
    border: 0;
    background: none;
    color: var(--ink);
    font: inherit;
    font-size: var(--fs-1);
    text-align: left;
    cursor: pointer;
  }
  .enter:hover:not(:disabled) {
    background: var(--previous);
  }
  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .name::after {
    content: '/';
    color: var(--ink-soft);
  }
  .tag {
    flex: none;
    padding: 0 0.35rem;
    border-radius: var(--radius-control);
    background: var(--oxide-soft);
    color: var(--oxide);
    font-size: var(--fs-0);
    font-weight: 700;
  }
  .list li.cargo .btn {
    margin-right: 0.25rem;
  }
  .btn.small {
    height: 1.75rem;
    padding: 0 0.6rem;
    font-size: var(--fs-0);
  }
  .empty {
    padding: 0.8rem 0.5rem;
    color: var(--ink-soft);
    font-size: var(--fs-1);
  }
  .error {
    margin: 0 1rem 0.5rem;
    padding: 0.4rem 0.6rem;
    background: var(--danger-soft);
    color: var(--danger);
    font-size: var(--fs-0);
  }
  .note {
    margin: 0.4rem 1rem 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .here {
    min-width: 0;
    font-size: var(--fs-0);
    overflow-wrap: anywhere;
  }
  .soft {
    color: var(--ink-soft);
  }
  code,
  .mono {
    font-family: var(--font-code);
  }
</style>
