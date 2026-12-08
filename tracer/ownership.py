"""Move, move parcial, reatribuição e drop de cada variável, a partir da MIR do compilador.

Os bytes não mostram ownership: depois de `let t = s;`, os bytes de `s` continuam na
stack, idênticos. Quem sabe que `s` foi movido é o compilador. Este módulo pede ao
`rustc` a MIR da fase ElaborateDrops (depois do borrow checker, antes das otimizações,
que trocariam alguns `move` por `copy`) e extrai, por variável, os eventos com a linha
do código:

    move           `_2 = move _1`              s foi movido (para t)
    partial_move   `_32 = move (_30.0: ...)`   só um campo de p foi movido
    assign         `_1 = ...`                  s recebeu um valor (de novo)
    drop           `drop(_14)`                 t foi liberado no fim do escopo

A MIR é instável e exige opções do nightly (`-Z`). No Rust estável, elas são liberadas
com RUSTC_BOOTSTRAP=1. Se algo falhar, o trace segue sem ownership.

Uso direto, para depurar:
    python3 tracer/ownership.py arquivo.rs [crate] [edição]
    python3 tracer/ownership.py --cargo pasta-do-projeto binário [diretório-de-build]

Cada variável e cada evento trazem o arquivo (`file`): o nome do arquivo, num
programa de um arquivo só, ou o caminho relativo à raiz, num projeto Cargo.
"""

import json
import os
import re
import subprocess
import sys
import tempfile

SPAN = re.compile(r"//.* at (?P<file>[^:]+):(?P<line>\d+):\d+: \d+:\d+\s*$")
DEBUG = re.compile(r"^\s*debug (?P<name>[A-Za-z_][A-Za-z0-9_]*) => (?P<local>_\d+);")
BLOCK = re.compile(r"^\s*bb\d+(?P<cleanup> \(cleanup\))?: \{")
ASSIGN = re.compile(r"^\s*(?P<dest>_\d+) = (?P<rhs>.*?);?\s*(//|$)")
CALL = re.compile(r"^\s*(?P<dest>_\d+) = (?P<callee>[^(=]+?)\((?P<args>.*)\) ->")
MOVE = re.compile(r"\bmove (_\d+)\b(?![.\w])")
PARTIAL = re.compile(r"\bmove \((_\d+)\.(\d+)")
DROP = re.compile(r"^\s*drop\((_\d+)\) ->")


def analyze(source, crate, edition="2024", env=None, timeout=60):
    """Programa de um arquivo: roda o rustc e devolve {função: {"vars": [...]}}.

    Lança RuntimeError se o rustc falhar.
    """
    source = os.path.abspath(source)
    name = os.path.basename(source)

    def match(span_file):
        return name if os.path.basename(span_file) == name else None

    with tempfile.TemporaryDirectory(prefix="rust-tutor-mir-") as tmp:
        cmd = [
            "rustc", "--edition", edition, "-g", "-C", "opt-level=0", "--crate-name", crate,
            "-Zdump-mir=ElaborateDrops", f"-Zdump-mir-dir={tmp}", "-Zmir-include-spans=on",
            "--emit=mir", "-o", os.path.join(tmp, "out.mir"), os.path.basename(source),
        ]
        full_env = dict(os.environ if env is None else env)
        full_env["RUSTC_BOOTSTRAP"] = "1"
        result = subprocess.run(cmd, cwd=os.path.dirname(source), env=full_env,
                                capture_output=True, text=True, timeout=timeout)
        if result.returncode != 0:
            raise RuntimeError(result.stderr.strip().splitlines()[-1] if result.stderr.strip() else "rustc falhou")
        return read_dump(tmp, crate, match)


def analyze_cargo(root, bin_name, target_dir, env=None, timeout=300):
    """Projeto Cargo: compila o binário com o dump da MIR e devolve o mesmo formato.

    Usa um diretório de build próprio (`target_dir`), porque RUSTC_BOOTSTRAP e as
    opções -Z mudam a impressão digital do build: no `target/` normal, elas
    obrigariam a recompilar tudo a cada alternância.
    """
    flags = ["-Zdump-mir=ElaborateDrops", "-Zmir-include-spans=on"]
    return cargo_dump(root, bin_name, target_dir, flags, read_dump, env, timeout)


def cargo_dump(root, bin_name, target_dir, flags, reader, env=None, timeout=300):
    """Roda `cargo rustc --bin X -- <flags> -Zdump-mir-dir=...` e lê o dump com `reader`.

    `reader(diretório, crate, match)`; `match` converte o caminho de um span na
    chave do arquivo (relativa à raiz) ou None, fora do projeto.
    """
    root = os.path.abspath(root)
    crate = bin_name.replace("-", "_")

    def match(span_file):
        full = span_file if os.path.isabs(span_file) else os.path.join(root, span_file)
        rel = os.path.relpath(os.path.normpath(full), root)
        if rel.startswith("..") or rel.split(os.sep)[0] == "target":
            return None
        return rel

    full_env = dict(os.environ if env is None else env)
    full_env["RUSTC_BOOTSTRAP"] = "1"
    full_env["CARGO_TARGET_DIR"] = target_dir
    # O cargo não leva os argumentos extras do `cargo rustc` em conta ao decidir se
    # recompila: se o crate já está compilado nesse diretório, o rustc nem roda e o
    # dump sai vazio. Limpar só o pacote do binário força a recompilação dele; as
    # dependências continuam no cache.
    package = package_of_bin(root, bin_name, full_env, timeout)
    subprocess.run(["cargo", "clean", "--quiet", "-p", package], cwd=root, env=full_env,
                   capture_output=True, text=True, timeout=timeout)
    with tempfile.TemporaryDirectory(prefix="rust-tutor-mir-") as tmp:
        cmd = ["cargo", "rustc", "--quiet", "--bin", bin_name, "--", *flags, f"-Zdump-mir-dir={tmp}"]
        result = subprocess.run(cmd, cwd=root, env=full_env, capture_output=True, text=True, timeout=timeout)
        if result.returncode != 0:
            raise RuntimeError(result.stderr.strip().splitlines()[-1] if result.stderr.strip() else "cargo falhou")
        return reader(tmp, crate, match)


def merge(functions, loans):
    """Junta {função: {"vars"}} e {função: {"loans", "lines", "captures"}} num só dicionário."""
    merged = {fn: dict(data) for fn, data in functions.items()}
    for fn, data in loans.items():
        merged.setdefault(fn, {"vars": []}).update(data)
    return merged


def package_of_bin(root, bin_name, env, timeout):
    """Nome do pacote que contém o binário (num workspace, pode não ser o da raiz)."""
    result = subprocess.run(["cargo", "metadata", "--no-deps", "--format-version", "1"],
                            cwd=root, env=env, capture_output=True, text=True, timeout=timeout)
    if result.returncode != 0:
        raise RuntimeError("cargo metadata falhou")
    for package in json.loads(result.stdout)["packages"]:
        for target in package["targets"]:
            if target["name"] == bin_name and "bin" in target["kind"]:
                return package["name"]
    raise RuntimeError(f"binário {bin_name} não encontrado")


def item_key(item):
    """Chave de uma função a partir do item do nome do arquivo de dump.

    "main" → "main"; "conta-{impl#0}-depositar" → "depositar";
    "main-{closure#0}" → "main::{closure#0}" (a closure leva o nome de quem a contém).
    O traçador calcula a mesma chave a partir do nome do frame (`function_key`).
    """
    parts = item.split("-")
    if parts[-1].startswith("{closure"):
        return "::".join(parts[-2:])
    return parts[-1]


def function_key(name):
    """A mesma chave de `item_key`, a partir do nome de um frame no GDB.

    Tira os parâmetros genéricos antes ("crate::aplicar<crate::main::{closure_env#0}>"
    tem "::" dentro dos <...>): "crate::main::{closure#0}" → "main::{closure#0}".
    """
    plain, depth = [], 0
    for ch in name or "":
        if ch == "<":
            depth += 1
        elif ch == ">":
            depth = max(0, depth - 1)
        elif depth == 0:
            plain.append(ch)
    parts = "".join(plain).split("::")
    if parts[-1].startswith("{closure"):
        return "::".join(parts[-2:])
    return parts[-1]


def read_dump(directory, crate, match):
    """Lê os arquivos `<crate>.<item>.*.ElaborateDrops.after.mir` de um diretório de dump."""
    functions = {}
    for name in sorted(os.listdir(directory)):
        if not name.endswith(".ElaborateDrops.after.mir") or not name.startswith(crate + "."):
            continue
        # "<crate>.<item>.2-2-004.ElaborateDrops.after.mir"
        # item: "main", "{impl#0}-novo", "conta-{impl#0}-depositar" (módulo conta),
        # "main-{closure#0}" (closure dentro de main)
        item = name[len(crate) + 1:].split(".")[0]
        fn = item_key(item)
        with open(os.path.join(directory, name), encoding="utf-8") as fh:
            functions.setdefault(fn, {"vars": []})["vars"].extend(parse_function(fh.read(), match))
    return functions


def parse_function(text, match):
    """Variáveis do usuário de uma função e seus eventos (linha, tipo, destino).

    `match(caminho_do_span)` devolve a chave do arquivo (ex.: "src/conta.rs") se o
    caminho é código do usuário, ou None (biblioteca padrão, macros, dependências).
    """
    lines = text.splitlines()
    user_locals = {}
    for line in lines:
        m = DEBUG.match(line)
        span = SPAN.search(line)
        file_key = match(span.group("file")) if (m and span) else None
        if file_key is not None:
            user_locals[m.group("local")] = {"name": m.group("name"), "local": m.group("local"),
                                             "file": file_key, "decl_line": int(span.group("line")),
                                             "events": []}

    statements = []  # (linha do código, texto do comando), na ordem do arquivo
    in_cleanup = False
    for line in lines:
        block = BLOCK.match(line)
        if block:
            in_cleanup = bool(block.group("cleanup"))
            continue
        if in_cleanup:
            continue  # caminhos de unwind (panic): não acontecem numa execução normal
        span = SPAN.search(line)
        if not span or match(span.group("file")) is None:
            continue
        code = line.split("//")[0].rstrip()
        if code.strip().startswith(("let ", "debug ", "scope ")):
            continue
        statements.append((int(span.group("line")), code))

    seen = set()

    def add(local, event):
        key = (local, event["line"], event["kind"], event.get("to"))
        if local in user_locals and key not in seen:
            seen.add(key)
            user_locals[local]["events"].append(event)

    for i, (src_line, code) in enumerate(statements):
        drop = DROP.match(code)
        if drop:
            add(drop.group(1), {"line": src_line, "kind": "drop"})
            continue
        for local, field in PARTIAL.findall(code):
            add(local, {"line": src_line, "kind": "partial_move", "field": int(field)})
        moved = MOVE.findall(code)
        assign = ASSIGN.match(code)
        dest = assign.group("dest") if assign else None
        for local in moved:
            if local in user_locals and local != dest:
                add(local, {"line": src_line, "kind": "move", "to": describe_destination(code, dest, user_locals, statements, i)})
        if dest in user_locals:
            add(dest, {"line": src_line, "kind": "assign"})

    return sorted(user_locals.values(), key=lambda v: (v["decl_line"], v["local"]))


def describe_destination(code, dest, user_locals, statements, index):
    """Para onde foi o valor: outra variável (`t`), uma função (`consome()`) ou um temporário."""
    call = CALL.match(code)
    if call:
        return short_callee(call.group("callee")) + "()"
    if dest in user_locals:
        return user_locals[dest]["name"]
    # O destino é um temporário: segue até onde ele é usado.
    pattern = re.compile(rf"\bmove {re.escape(dest or '_')}\b(?![.\w])")
    for _, later in statements[index + 1:]:
        if not pattern.search(later):
            continue
        call = CALL.match(later)
        if call:
            return short_callee(call.group("callee")) + "()"
        assign = ASSIGN.match(later)
        if assign and assign.group("dest") in user_locals:
            return user_locals[assign.group("dest")]["name"]
        break
    return None


def short_callee(callee):
    """`std::mem::drop::<Vec<i32>>` → `drop`; `<String as Clone>::clone` → `clone`."""
    callee = re.sub(r"<[^<>]*(<[^<>]*>[^<>]*)*>", "", callee.strip())  # tira genéricos
    callee = callee.replace("::::", "::").rstrip(":")
    return callee.split("::")[-1] or callee


def state_at(events, executed):
    """Estado de uma variável dadas as linhas já executadas no frame, em ordem.

    Começa viva (se a variável aparece, já recebeu valor). Para cada linha executada,
    aplica os eventos dela: move → movida; move parcial → parcialmente movida;
    atribuição → viva de novo; drop → liberada, mas só se estava viva (o drop de um
    valor já movido não acontece: o compilador o desliga com uma flag).
    """
    by_line = {}
    for e in events:
        by_line.setdefault(e["line"], []).append(e)
    state = {"state": "live"}
    for line in executed:
        for e in by_line.get(line, []):
            if e["kind"] == "assign":
                state = {"state": "live"}
            elif e["kind"] == "move":
                state = {"state": "moved", "line": line, "to": e.get("to")}
            elif e["kind"] == "partial_move" and state["state"] == "live":
                state = {"state": "partially_moved", "line": line, "field": e.get("field")}
            elif e["kind"] == "drop" and state["state"] == "live":
                state = {"state": "dropped", "line": line}
    return state


if __name__ == "__main__":
    if sys.argv[1] == "--cargo":
        # Usado pelo servidor antes do traçador: imprime o JSON, ou a mensagem de erro
        # no stderr com código 1.
        target = sys.argv[4] if len(sys.argv) > 4 else os.path.join(tempfile.gettempdir(), "rust-tutor-mir-target")
        try:
            result = analyze_cargo(sys.argv[2], sys.argv[3], target)
        except (RuntimeError, OSError, subprocess.TimeoutExpired) as exc:
            print(str(exc), file=sys.stderr)
            sys.exit(1)
        # Empréstimos: outra compilação (ver borrows.py). Se falhar, move e drop seguem.
        import borrows
        borrows_error = None
        try:
            result = merge(result, cargo_dump(sys.argv[2], sys.argv[3], target, borrows.FLAGS,
                                              borrows.read_dump))
        except (RuntimeError, OSError, subprocess.TimeoutExpired) as exc:
            borrows_error = str(exc)[:300]
        print(json.dumps({"functions": result, "borrows_error": borrows_error}, ensure_ascii=False))
        sys.exit(0)
    path = sys.argv[1]
    crate = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(os.path.basename(path))[0]
    edition = sys.argv[3] if len(sys.argv) > 3 else "2024"
    print(json.dumps(analyze(path, crate, edition), ensure_ascii=False, indent=1))
