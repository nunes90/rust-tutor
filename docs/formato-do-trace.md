# Formato do trace

O `trace.json` é o contrato entre o traçador e o visualizador. Qualquer mudança incompatível sobe o campo `version`.

## Versão 0 (atual, fase 0)

```jsonc
{
  "version": 0,
  "source": "01_ipaddr.rs",          // arquivo do usuário
  "crate": "ex_01_ipaddr",
  "rustc": "rustc 1.97.0 (...)",
  "stop_reason": "exited",            // exited | max_steps | left_user_code | gdb_error: ...
  "steps": [
    {
      "line": 12,                     // próxima linha a executar
      "frames": [                     // do mais recente para o mais antigo; só frames do usuário
        {
          "function": "ex_01_ipaddr::main",
          "line": 12,
          "locals": [
            {
              "name": "_home",
              "is_arg": false,
              "decl_line": 11,
              "type": "ex_01_ipaddr::IpAddr",
              "size": 24,
              "addr": "0x7fffffff9e38",
              "bytes": "ff ff ff ff ff ff ff ff 7f 00 00 01 ...",
              "value": "ex_01_ipaddr::IpAddr::V4(127, 0, 0, 1)"
            }
          ]
        }
      ]
    }
  ]
}
```

Observações:

- `line` é a linha que **ainda vai** executar, como no Python Tutor.
- `bytes` está na ordem da memória (little-endian em x86-64).
- `value` é o texto do GDB, útil para depurar, mas o visualizador não deve depender do formato dele.
- Se a leitura falhar, a variável vem com `error` em vez de `type`/`bytes`/`value`.

## Planejado para a versão 1 (fases 1 e 2)

Campos novos, ainda sem forma definitiva:

- Por variável, `layout`: lista de `{ "path": "V4.0", "offset": 8, "size": 1, "role": "data" }`, com `role` em `data | tag | niche | padding | unused`.
- Por enum, `variant` e `discriminant`: `{ "kind": "niche", "field": "cap" }` ou `{ "kind": "tag", "offset": 0, "size": 1 }`.
- Por passo, `stdout_len`: quantos bytes de saída o programa já tinha escrito.
- Por passo, `heap`: objetos `{ "id": "h1", "addr": "...", "size": 3, "bytes": "...", "type": "str" }`.
- Por variável que aponta para algo, `points_to`: id de um objeto do heap ou caminho de uma variável da stack.
- Endereços normalizados para os testes: `stack+0x10`, `h1`.
- Por passo, `depth`: profundidade da stack do usuário, para step over, step into e step out no frontend.
- No topo, `stdin`: a entrada usada na execução.
- No topo, `panic`: `{ "message": "...", "line": 12 }` quando o programa entra em pânico.
- No topo, `compile_errors`: diagnósticos do `rustc` quando o código não compila (aí `steps` vem vazio).

Fase 4 acrescenta `state` por variável: `live | moved | dropped`.
