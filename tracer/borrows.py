"""Empréstimos (& e &mut) e por quanto tempo eles valem, pelo borrow checker do rustc.

O rustc grava a MIR da etapa `nll` (o borrow checker) com `-Zdump-mir=nll`. Com
`-Zverbose-internals`, cada empréstimo aparece com a sua região e cada comando
com o seu ponto:

    | Inferred Region Values
    | '?2 | U0 | {bb0[4..=25], bb1[0..=4]}        pontos onde a região vale
    | Borrows
    | bw0: issued at bb0[4] in '?2                 o empréstimo e a sua região
    ...
        _2 = &'?2 _1;    // bb0[4]: scope 1 at b.rs:3:13: 3:15

A região de um empréstimo é o conjunto de pontos em que ele ainda está vivo: é o
NLL (non-lexical lifetimes) de verdade, que termina no último uso da referência,
e não no fim do bloco. Convertidos em linhas, esses pontos dizem em quais passos
o dono está emprestado.

Este arquivo é separado de ownership.py porque `-Zverbose-internals` muda a
impressão das chamadas na MIR, e a análise de move e drop lê essas chamadas.

Uso direto, para depurar:
    python3 tracer/borrows.py arquivo.rs [crate] [edição]
"""

import json
import os
import re
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from ownership import item_key  # noqa: E402

FLAGS = ["-Zdump-mir=nll", "-Zmir-include-spans=on", "-Zverbose-internals"]

POINT_SPAN = re.compile(r"// (?P<point>bb\d+\[\d+\]): .* at (?P<file>[^:]+):(?P<line>\d+):\d+: \d+:\d+\s*$")
DEBUG = re.compile(r"^\s*debug (?P<name>[A-Za-z_][A-Za-z0-9_]*) => (?P<local>_\d+);.* at (?P<file>[^:]+):(?P<line>\d+):")
REGION_VALUE = re.compile(r"^\| (?P<region>'\?\d+) \| U\d+ \| \{(?P<points>.*)\}\s*$")
ISSUED = re.compile(r"^\| bw\d+: issued at (?P<point>bb\d+\[\d+\]) in (?P<region>'\?\d+)")
BORROW = re.compile(r"^\s*(?P<dest>_\d+) = &'\?\d+ (?P<kind>(?:mut |fake \w+ )?)(?P<place>.+?);\s*//")
POINT_RANGE = re.compile(r"(bb\d+)\[(\d+)(?:\.\.=(\d+))?\]")
FIELD = re.compile(r"^\((?P<inner>.+)\.(?P<index>\d+): .+\)$")
# Captura de uma closure: `debug base => (*((*_1).0: &'?4 i32))` (por &),
# `(*((*_1).0: &'?4 mut i32))` (por &mut), `((*_1).0: String)` (por valor).
CAPTURE = re.compile(r"^\s*debug (?P<name>[A-Za-z_][A-Za-z0-9_]*) => (?P<place>\(.*\*_1\).*\));.* at (?P<file>[^:]+):(?P<line>\d+):")
LOCAL_DECL = re.compile(r"^\s*let (?:mut )?(?P<local>_\d+): (?P<type>.+?);\s*//")


def analyze(source, crate, edition="2024", env=None, timeout=60):
    """Programa de um arquivo: {função: {"loans": [...]}}; lança RuntimeError se falhar."""
    source = os.path.abspath(source)
    name = os.path.basename(source)

    def match(span_file):
        return name if os.path.basename(span_file) == name else None

    with tempfile.TemporaryDirectory(prefix="rust-tutor-nll-") as tmp:
        cmd = ["rustc", "--edition", edition, "--crate-name", crate, "-g",
               *FLAGS, f"-Zdump-mir-dir={tmp}", "--emit=mir", "-o", os.path.join(tmp, "out.mir"), source]
        full_env = dict(os.environ if env is None else env)
        full_env["RUSTC_BOOTSTRAP"] = "1"
        result = subprocess.run(cmd, cwd=os.path.dirname(source), env=full_env,
                                capture_output=True, text=True, timeout=timeout)
        if result.returncode != 0:
            raise RuntimeError(result.stderr.strip().splitlines()[-1] if result.stderr.strip() else "rustc falhou")
        return read_dump(tmp, crate, match)


def read_dump(directory, crate, match):
    """Lê os arquivos `<crate>.<item>.-------.nll.0.mir` de um diretório de dump."""
    functions = {}
    for name in sorted(os.listdir(directory)):
        if not name.endswith(".nll.0.mir") or not name.startswith(crate + "."):
            continue
        item = name[len(crate) + 1:].split(".")[0]
        fn = item_key(item)
        with open(os.path.join(directory, name), encoding="utf-8") as fh:
            parsed = parse_function(fh.read(), match)
        entry = functions.setdefault(fn, {"loans": [], "lines": [], "captures": []})
        entry["loans"].extend(parsed["loans"])
        entry["lines"] = sorted(set(entry["lines"]) | set(parsed["lines"]))
        entry["captures"].extend(parsed["captures"])
    return functions


def parse_points(text):
    """'bb0[4..=6], bb1[0]' → {("bb0", 4), ("bb0", 5), ("bb0", 6), ("bb1", 0)}."""
    points = set()
    for block, start, end in POINT_RANGE.findall(text):
        for i in range(int(start), int(end or start) + 1):
            points.add((block, i))
    return points


def place_root(place):
    """`_1` → (_1, []); `((_1.0: T).2: U)` → (_1, [0, 2]); com `*` (reempréstimo) → None."""
    fields = []
    while True:
        m = FIELD.match(place)
        if not m:
            break
        fields.insert(0, int(m.group("index")))
        place = m.group("inner")
    if re.fullmatch(r"_\d+", place):
        return place, fields
    return None


def extract_callee(rhs):
    """Nome curto da função chamada: `ConstValue(ZeroSized: ... {std::vec::Vec::<T>::push})(...)` → "push".

    O texto entre as chaves pode ter chaves dentro (`{main::{closure#2} ...}`),
    então a chave de abertura é achada contando de trás para frente.
    """
    end = rhs.find("})(")
    if end < 0:
        return None
    depth = 0
    for i in range(end, -1, -1):
        if rhs[i] == "}":
            depth += 1
        elif rhs[i] == "{":
            depth -= 1
            if depth == 0:
                name = rhs[i + 1:end]
                break
    else:
        return None
    while re.search(r"<[^<>]*>", name):
        name = re.sub(r"<[^<>]*>", "", name)
    return name.split("::")[-1].strip() or None


def parse_function(text, match):
    """Empréstimos de variáveis do usuário numa função: dono, quem segura, linhas em que vale.

    Devolve {"loans", "lines" (linhas do usuário com código desta função),
    "captures" (numa closure: variáveis capturadas e como)}.
    """
    lines = text.splitlines()
    regions = {}
    issued = {}
    statements = {}  # ponto → (arquivo, linha, texto)
    by_local_use = []  # (ponto, texto) na ordem do arquivo, para seguir temporários
    user_locals = {}
    captures = []
    types = {}  # local → tipo, para saber se o resultado de uma chamada é uma referência
    for line in lines:
        m = LOCAL_DECL.match(line)
        if m:
            types[m.group("local")] = m.group("type")
            continue
        m = REGION_VALUE.match(line)
        if m:
            regions[m.group("region")] = parse_points(m.group("points"))
            continue
        m = ISSUED.match(line)
        if m:
            block, index = POINT_RANGE.match(m.group("point")).groups()[:2]
            issued[(block, int(index))] = m.group("region")
            continue
        m = DEBUG.match(line)
        if m:
            key = match(m.group("file"))
            if key is not None:
                user_locals[m.group("local")] = {"name": m.group("name"), "file": key,
                                                 "decl_line": int(m.group("line"))}
            continue
        m = CAPTURE.match(line)
        if m and match(m.group("file")) is not None:
            place = m.group("place")
            if not place.startswith("(*"):
                mode = "move"
            elif re.search(r": &(?:'\?\d+ )?mut ", place):
                mode = "mut"
            else:
                mode = "ref"
            captures.append({"name": m.group("name"), "decl_line": int(m.group("line")), "mode": mode})
            continue
        m = POINT_SPAN.search(line)
        if m:
            block, index = POINT_RANGE.match(m.group("point")).groups()[:2]
            point = (block, int(index))
            statements[point] = (match(m.group("file")), int(m.group("line")), line.split("//")[0].strip())
            by_local_use.append((point, line.split("//")[0].strip()))

    loans = []
    for point, region in issued.items():
        file_key, line_no, code = statements.get(point, (None, None, ""))
        if file_key is None:
            continue  # empréstimo dentro de uma macro da biblioteca padrão
        m = BORROW.match(code + " //")
        if not m or m.group("kind").startswith("fake"):
            continue
        root = place_root(m.group("place").strip())
        if root is None or root[0] not in user_locals:
            continue
        owner = user_locals[root[0]]
        holder = holder_of(m.group("dest"), user_locals, by_local_use, types)
        if holder in ("call()", "call_mut()", "call_once()"):
            holder = owner["name"] + "()"  # chamar uma closure empresta a própria closure
        live = sorted({statements[p][1] for p in regions.get(region, set())
                       if p in statements and statements[p][0] == file_key})
        loans.append({
            "owner": owner["name"],
            "owner_decl_line": owner["decl_line"],
            "file": file_key,
            "field": root[1] or None,
            "mut": m.group("kind").startswith("mut"),
            "line": line_no,
            "holder": holder,
            "lines": live,
        })
    loans.sort(key=lambda loan: (loan["line"], loan["owner"]))
    fn_lines = sorted({line for file, line, _ in statements.values() if file is not None})
    return {"loans": loans, "lines": fn_lines, "captures": captures}


def holder_of(local, user_locals, uses, types, depth=0):
    """Quem segura a referência: uma variável do usuário ou a função que a recebe.

    Segue o valor pelos temporários (`_6 = &_1; _5 = f(move _6)`): a primeira
    variável do usuário que o recebe; se não houver, a primeira função chamada
    com ele ("push()"); se nada disso, "temporário".
    """
    if local in user_locals:
        return user_locals[local]["name"]
    if depth > 6:
        return "temporário"
    pattern = re.compile(rf"(?<![\w.]){re.escape(local)}\b(?![.\w])")
    for _, code in uses:
        dest, _, rhs = code.partition(" = ")
        if not rhs or not re.fullmatch(r"_\d+", dest.strip()) or not pattern.search(rhs):
            continue
        dest = dest.strip()
        call = extract_callee(rhs)
        if call:
            # A função devolve uma referência ligada ao empréstimo (`&v[0]` passa por
            # Index::index)? Então quem segura é quem recebe o resultado. Um resultado
            # sem referência (`maior(&v)` devolve i32) não prende o empréstimo.
            # Se o resultado segue para outra chamada (`contas[0].depositar(50)` passa
            # por index_mut), quem segura é a chamada final: depositar().
            if "&" in types.get(dest, "") or "'?" in types.get(dest, ""):
                through = holder_of(dest, user_locals, uses, types, depth + 1)
                if through != "temporário":
                    return through
            return call + "()"
        if dest in user_locals:
            return user_locals[dest]["name"]
        return holder_of(dest, user_locals, uses, types, depth + 1)
    return "temporário"


def _is_active(loan, executed, current_line, fn_lines=None):
    # Só contam as linhas com código desta função: ao saltar por cima do corpo de
    # uma closure, o traçador marca as linhas dela como executadas no frame de fora.
    if fn_lines:
        executed = [line for line in executed if line in fn_lines]
    if current_line not in loan["lines"] or loan["line"] not in executed:
        return False
    # Desde a última vez que a linha do empréstimo rodou, a execução não pode ter
    # saído da região: num laço, o empréstimo da volta anterior já acabou.
    last = len(executed) - 1 - executed[::-1].index(loan["line"])
    region = set(loan["lines"])
    return all(line in region for line in executed[last + 1:])


def reference_at(loans, holder, executed, current_line, owner_events=None, fn_lines=None):
    """O empréstimo que a variável `holder` segura, se ela já recebeu um.

    `active` False: o empréstimo acabou (último uso já passou, pelo NLL), mas a
    variável continua no escopo e os bytes ainda guardam o endereço.
    `invalidated` True: depois disso, o dono foi emprestado com &mut, reatribuído,
    movido ou liberado (`owner_events`: eventos de ownership.py do dono, e os
    outros empréstimos dele em `loans`). Aí o endereço pode não valer mais: um
    `push` pode ter realocado o buffer.
    """
    executed = list(executed)
    if fn_lines:
        executed = [line for line in executed if line in fn_lines]
    mine = [loan for loan in loans if loan["holder"] == holder and loan["line"] in executed]
    if not mine:
        return None
    last_of = lambda l: len(executed) - 1 - executed[::-1].index(l["line"])  # noqa: E731
    loan = max(mine, key=last_of)
    active = _is_active(loan, executed, current_line)
    result = {"of": loan["owner"], "mut": loan["mut"], "field": loan["field"], "line": loan["line"],
              "until": max(loan["lines"]), "active": active, "invalidated": False}
    if active:
        return result
    # Onde a execução saiu da região do empréstimo; o que vem depois pode invalidá-lo.
    region = set(loan["lines"])
    start = last_of(loan) + 1
    end = next((i for i in range(start, len(executed)) if executed[i] not in region), len(executed))
    after = executed[end:] + [current_line]
    conflicts = [l["line"] for l in loans
                 if l is not loan and l["owner"] == loan["owner"]
                 and l["owner_decl_line"] == loan["owner_decl_line"] and l["mut"]]
    conflicts += [e["line"] for e in (owner_events or []) if e["kind"] in ("assign", "move", "drop", "partial_move")]
    hit = [line for line in conflicts if line in after[:-1]]
    if hit:
        result["invalidated"] = True
        result["changed_at"] = hit[0]
    return result


def state_at(loans, executed, current_line, callee=None, fn_lines=None):
    """Empréstimos ativos de uma variável: emitidos e com a execução ainda na região.

    `executed`: linhas que o frame já executou, em ordem.

    `callee`: nome curto da função do usuário que está rodando acima deste frame
    (None se este é o frame mais recente). Um `&mut` para uma chamada que ainda
    não começou (em `v.push(f())`, durante f, ou entre f e push) está só
    reservado: é o empréstimo em duas fases do Rust, que vira exclusivo quando a
    chamada começa. Funções da biblioteca padrão (push) não aparecem como frame,
    então para elas o empréstimo fica sempre reservado na tela.
    """
    executed = list(executed)
    active = []
    for loan in loans:
        if not _is_active(loan, executed, current_line, fn_lines):
            continue
        entry = {k: loan[k] for k in ("holder", "mut", "line", "field")}
        entry["until"] = max(loan["lines"])
        holder = loan["holder"]
        # Sem frame acima (callee None), a chamada da linha atual ainda não começou.
        # Chamar uma closure empresta a própria closure (holder "incrementar()"); o
        # frame de cima, então, é a closure ("main::{closure#1}"), não "incrementar".
        calling_closure = holder == loan["owner"] + "()" and callee is not None and "{closure" in callee
        if loan["mut"] and holder.endswith("()") and holder[:-2] != callee and not calling_closure:
            entry["reserved"] = True
        active.append(entry)
    return active


if __name__ == "__main__":
    path = sys.argv[1]
    crate = sys.argv[2] if len(sys.argv) > 2 else os.path.splitext(os.path.basename(path))[0]
    edition = sys.argv[3] if len(sys.argv) > 3 else "2024"
    print(json.dumps(analyze(path, crate, edition), ensure_ascii=False, indent=1))
