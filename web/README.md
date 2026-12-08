# web

O app no navegador: Svelte 5, TypeScript e CodeMirror 6, construído com Vite.

```sh
npm install
npm run dev      # http://localhost:5173, com /api indo para o servidor em :4000
npm run build    # gera dist/, servido pelo `rust-tutor serve`
npm test         # testes da lógica (navegação e leitura de valores)
npm run check    # verificação de tipos
```

| Arquivo | Papel |
|---|---|
| `src/App.svelte` | estado, atalhos, reprodução automática, layout; arquivo (abrir, arrastar, baixar) e projeto Cargo (abas, recarregar) |
| `src/lib/Editor.svelte` | editor com breakpoints, linha atual e erros; somente leitura em projetos |
| `src/lib/Controls.svelte` | botões, velocidade e linha do tempo |
| `src/lib/MemoryView.svelte` | stack, heap e setas |
| `src/lib/RegisterMap.svelte` | mapa de bytes do valor selecionado |
| `src/lib/DebuggerView.svelte` | call stack, variáveis e breakpoints |
| `src/lib/navigation.ts` | step over, into, out, breakpoints (por arquivo e linha), resumo |
| `src/lib/format.ts` | leitura de valores a partir do layout do trace |
| `src/lib/types.ts` | tipos do trace (docs/formato-do-trace.md) |
