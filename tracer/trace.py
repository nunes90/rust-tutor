"""Traçador: roda dentro do GDB e grava um trace JSON (formato em docs/formato-do-trace.md).

Uso (normalmente via scripts/run.sh):
    RT_CRATE=ipaddr RT_SOURCE=ipaddr.rs RT_OUT=build/ipaddr.trace.json \
    RT_STDOUT=build/ipaddr.stdout RT_STDERR=build/ipaddr.stderr \
    gdb -batch -nx -x tracer/trace.py ./build/ipaddr

Variáveis de ambiente:
    RT_CRATE      nome do crate; o ponto de partida é <crate>::main
    RT_SOURCE     arquivo .rs do usuário; só frames desse arquivo entram no trace
    RT_SOURCE_ROOT  projeto Cargo: pasta raiz. Todo arquivo .rs dentro dela (fora de
                  target/) é código do usuário, e cada passo diz em qual arquivo está
                  (caminho relativo à raiz). Com ela, RT_SOURCE não é usado.
    RT_CARGO_BIN  projeto Cargo: binário analisado (para a MIR do ownership)
    RT_MIR_TARGET projeto Cargo: diretório de build usado só para a MIR
    RT_OWNERSHIP_FILE  análise de ownership já feita (JSON de `ownership.py --cargo`:
                  `{"functions", "borrows_error"}`); um arquivo `{"error": "..."}` diz
                  por que ela não está disponível
    RT_OUT        caminho do JSON de saída
    RT_STDOUT     arquivo que recebe a saída padrão do programa
    RT_STDERR     arquivo que recebe a saída de erro (mensagem de panic)
    RT_STDIN      arquivo usado como entrada padrão (opcional)
    RT_MAX_STEPS  limite de passos (padrão 500)
    RT_TIMEOUT    limite de tempo em segundos (padrão 20)
    RT_MEMORY_BYTES  limite de memória virtual só do programa (o GDB fica livre)
    RT_EDITION    edição do Rust usada na compilação (padrão 2024)
    RT_OWNERSHIP  "0" desliga a análise de move e drop pela MIR (tracer/ownership.py)
    RT_RUSTC      texto de `rustc --version`, gravado no trace

Limitações conhecidas (ver docs/PLANEJAMENTO.md):
    - empréstimos (&, &mut) aparecem como ponteiros, sem o estado do borrow checker
    - HashMap e outras estruturas com ponteiros para o meio de um bloco
      aparecem só parcialmente
    - escopos do DWARF são aproximados: variáveis podem sumir antes da hora
"""

import json
import os
import re
import sys
import time

import gdb

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from heap import HeapStep, Mappings, Registry, attach_pointers  # noqa: E402
from layout import describe_layout  # noqa: E402
import type_layout  # noqa: E402
import borrows  # noqa: E402
import values  # noqa: E402
import ownership  # noqa: E402

CRATE = os.environ["RT_CRATE"]
SOURCE_ROOT = os.path.realpath(os.environ["RT_SOURCE_ROOT"]) if os.environ.get("RT_SOURCE_ROOT") else None
SOURCE = None if SOURCE_ROOT else os.path.basename(os.environ["RT_SOURCE"])
CARGO_BIN = os.environ.get("RT_CARGO_BIN", "")
MIR_TARGET = os.environ.get("RT_MIR_TARGET", "")
OWNERSHIP_FILE = os.environ.get("RT_OWNERSHIP_FILE", "")
OUT = os.environ["RT_OUT"]
STDOUT = os.environ.get("RT_STDOUT", "/dev/null")
STDERR = os.environ.get("RT_STDERR", "/dev/null")
STDIN = os.environ.get("RT_STDIN", "")
MAX_STEPS = int(os.environ.get("RT_MAX_STEPS", "500"))
TIMEOUT = float(os.environ.get("RT_TIMEOUT", "20"))
MEMORY_BYTES = int(os.environ.get("RT_MEMORY_BYTES", "0") or 0)
RUSTC = os.environ.get("RT_RUSTC", "")
EDITION = os.environ.get("RT_EDITION", "2024")
OWNERSHIP_ON = os.environ.get("RT_OWNERSHIP", "1") != "0"

TRACE_VERSION = 5
MAX_VALUE_CHARS = 300

state = {"panicked": False, "signal": None, "entered": False}
registry = Registry()
# Frames do usuário vivos e as linhas que cada um já executou, em ordem: [(gdb.Frame, [])].
# gdb.Frame compara pela identidade do frame, então o mesmo frame é reconhecido
# de um passo para o outro.
frame_history = []
# Chamadas vivas, do frame mais recente ao mais antigo: [(gdb.Frame, id)]. O id
# distingue duas chamadas que ocupam o mesmo lugar na stack (fib(n - 1) e depois
# fib(n - 2)): o gdb.Frame das duas é igual, mas a segunda passou pelo primeiro
# endereço da função (EntryCatcher, que marca state["entered"]).
live_calls = []
next_call_id = [1]
# Valor devolvido por cada chamada que já terminou: {id: texto}.
returns = {}
# Eventos de ownership por função, vindos da MIR (ou vazio, se a análise falhar).
ownership_info = {}
panic_bp = None


# ---------------------------------------------------------------- utilidades

_file_keys = {}


def file_key(symtab):
    """Chave do arquivo do usuário ("ipaddr.rs" ou "src/conta.rs"), ou None se não é dele.

    Arquivo único: compara o nome. Projeto: o caminho completo precisa estar dentro
    da raiz e fora de target/ (código gerado por build.rs fica lá).
    """
    if symtab is None:
        return None
    name = symtab.filename
    if name not in _file_keys:
        if SOURCE_ROOT is None:
            key = SOURCE if os.path.basename(name) == SOURCE else None
        else:
            try:
                full = symtab.fullname()
            except (gdb.error, RuntimeError):
                full = name
            # A glibc vem com caminhos relativos ("./stdlib/exit.c"), sem pasta de
            # compilação: resolvidos a partir da pasta atual, cairiam dentro da raiz.
            if not os.path.isabs(full) or not full.endswith(".rs"):
                _file_keys[name] = None
                return None
            rel = os.path.relpath(os.path.realpath(full), SOURCE_ROOT)
            outside = rel.startswith("..") or rel.split(os.sep)[0] == "target"
            key = None if outside else rel.replace(os.sep, "/")
        _file_keys[name] = key
    return _file_keys[name]


def frame_file(frame):
    return file_key(frame.find_sal().symtab)


_source_lines = {}
_derived = {}


def is_derived(fn_symbol):
    """Função gerada por um `#[derive(...)]` (clone, eq, fmt de Debug...).

    O compilador a coloca no crate do usuário, com as linhas da struct, mas o
    usuário não a escreveu: entrar nela seria ruído. A linha da declaração dela é
    a do atributo `derive`.
    """
    if fn_symbol is None or fn_symbol.symtab is None:
        return False
    key = (fn_symbol.symtab.filename, fn_symbol.line)
    if key not in _derived:
        path = fn_symbol.symtab.fullname()
        if path not in _source_lines:
            try:
                with open(path, encoding="utf-8", errors="replace") as fh:
                    _source_lines[path] = fh.read().splitlines()
            except OSError:
                _source_lines[path] = []
        lines = _source_lines[path]
        text = lines[fn_symbol.line - 1] if 0 < fn_symbol.line <= len(lines) else ""
        _derived[key] = "derive(" in text
    return _derived[key]


def is_user_frame(frame):
    if frame_file(frame) is None:
        return False
    try:
        return not is_derived(frame.function())
    except RuntimeError:
        return True


def count_user_frames():
    n = 0
    frame = gdb.newest_frame()
    while frame is not None:
        n += is_user_frame(frame)
        frame = frame.older()
    return n


def process_alive():
    inf = gdb.selected_inferior()
    return inf is not None and inf.pid != 0


def read_bytes(addr, size):
    if size == 0:
        return ""
    return bytes(gdb.selected_inferior().read_memory(addr, size)).hex(" ")


def file_size(path):
    try:
        return os.path.getsize(path)
    except OSError:
        return 0


def on_stop(event):
    if isinstance(event, gdb.BreakpointEvent) and panic_bp is not None and panic_bp in event.breakpoints:
        state["panicked"] = True
    elif isinstance(event, gdb.SignalEvent):
        state["signal"] = event.stop_signal


def stopped():
    """O programa terminou, entrou em pânico ou recebeu um sinal (SIGABRT, SIGSEGV...)."""
    return not process_alive() or state["panicked"] or state["signal"] is not None


# ---------------------------------------------------------------- chamadas

class EntryCatcher(gdb.Breakpoint):
    """No primeiro endereço de uma função do usuário: marca que uma chamada começou.

    Só uma instrução `call` chega ali (o resto da função nunca volta ao começo
    do prólogo), então passar por ele é sempre uma chamada nova. Não para o
    programa: o passo segue como se o breakpoint não existisse.
    """

    def stop(self):
        state["entered"] = True
        return False


class ReturnCatcher(gdb.FinishBreakpoint):
    """Guarda o valor devolvido por uma chamada, sem parar o programa."""

    def __init__(self, frame, call_id):
        super().__init__(frame, internal=True)
        self.call_id = call_id

    def stop(self):
        try:
            value = self.return_value
        except (gdb.error, RuntimeError):
            value = None
        if value is not None:
            try:
                value = values.fix_scalar_pair(value)
            except (gdb.error, RuntimeError, ValueError, TypeError):
                pass
        returns[self.call_id] = values.describe(value) if value is not None else None
        return False

    def out_of_scope(self):
        pass


def assign_call_ids(user_frames):
    """Id de cada frame do usuário, do mais recente ao mais antigo."""
    global live_calls
    entered = state["entered"]
    state["entered"] = False
    ids = []
    kept = []
    old = list(live_calls)
    for i, frame in enumerate(user_frames):
        found = None
        for f, cid in old:
            if f == frame:
                found = cid
                break
        if found is not None and i == 0 and entered and len(user_frames) <= len(old):
            # mesmo lugar da stack, chamada nova (ver live_calls)
            found = None
        if found is None:
            found = next_call_id[0]
            next_call_id[0] += 1
            try:
                if frame.older() is not None:
                    ReturnCatcher(frame, found)
            except (gdb.error, ValueError, RuntimeError):
                pass
        ids.append(found)
        kept.append((frame, found))
    live_calls = kept
    return ids


# ---------------------------------------------------------------- variáveis

def executed_lines(frame):
    for f, lines in frame_history:
        if f == frame:
            return lines
    return []


def update_frame_history(user_frames):
    """Mantém só os frames ainda vivos; frames novos começam sem linhas executadas."""
    global frame_history
    kept = []
    for f in user_frames:
        kept.append((f, executed_lines(f)))
    frame_history = kept


def mark_passed_lines():
    """Depois de um passo, marca como executadas as linhas puladas no frame atual.

    Uma linha como `let t = s;` quase não gera código e pode nunca virar um passo: a
    execução vai da 9 direto para a 11. Se o frame avançou para frente, as linhas entre
    a última registrada e a atual também foram executadas (num laço, a linha volta para
    trás e nada é marcado).
    """
    if not process_alive():
        return
    newest = gdb.newest_frame()
    if not is_user_frame(newest):
        return
    lines = executed_lines(newest)
    current = newest.find_sal().line
    if lines and current > lines[-1] + 1:
        lines.extend(range(lines[-1] + 1, current))


def first_body_line(frame):
    """Primeira linha do corpo da função (depois da linha do `fn`), pela tabela de linhas."""
    try:
        fn = frame.function()
        block = frame.block()
        while block.function is None:
            block = block.superblock
        table = frame.find_sal().symtab.linetable()
    except (RuntimeError, AttributeError):
        return None
    lines = [e.line for e in table if block.start <= e.pc < block.end and e.line > fn.line]
    return min(lines) if lines else None


def skip_to_body():
    """Ao entrar numa função, avança sem registrar até a primeira linha do corpo.

    O compilador pode adiantar código de linhas posteriores (por exemplo, guardar
    um literal antes da primeira linha). Sem isso, o primeiro passo apareceria
    numa linha fora de ordem.
    """
    frame = gdb.newest_frame()
    target = first_body_line(frame)
    if target is None:
        return
    for _ in range(50):
        if stopped():
            return
        current = gdb.newest_frame()
        if current != frame or current.find_sal().line == target:
            return
        gdb.execute("step", to_string=True)
        while not stopped() and not is_user_frame(gdb.newest_frame()):
            gdb.execute("finish", to_string=True)


def collect_locals(frame, current_line, heap, callee=None):
    """Variáveis visíveis na linha atual, da mais interna para a mais externa.

    Sobe pelos blocos léxicos até o bloco da função. Com sombreamento, vale a
    declaração do bloco mais interno. Uma variável local só entra se:
      - foi declarada antes da linha atual (não mostra um `let` futuro), e
      - o frame já executou alguma linha (no começo da função, a memória das
        variáveis ainda tem lixo).
    Argumentos entram sempre: já têm valor quando a função começa.
    """
    started = bool(executed_lines(frame))
    # Numa closure, as variáveis capturadas valem desde o começo, como argumentos.
    captures = {c["name"]: c for c in ownership_info.get(ownership.function_key(frame.name()), {})
                .get("captures", [])}
    seen = set()
    result = []
    try:
        block = frame.block()
    except RuntimeError:
        return result
    while block is not None:
        for sym in block:
            if not (sym.is_variable or sym.is_argument) or sym.name in seen:
                continue
            captured = captures.get(sym.name)
            if not sym.is_argument and not captured and (sym.line >= current_line or not started):
                continue
            seen.add(sym.name)
            state = ownership_state(frame, sym)
            loans = active_loans(frame, sym, current_line, callee)
            reference = held_reference(frame, sym, current_line)
            # Variável movida ou liberada: o ponteiro dela pode apontar para memória já
            # liberada (ex.: a String que consome() destruiu). Seguir mostraria lixo
            # como se fosse um valor válido, então os ponteiros dela não são seguidos.
            # O mesmo vale para uma referência cujo empréstimo acabou e foi invalidado: o
            # dono mudou depois do último uso (`ultimo` depois de `numeros.push`, que
            # pode ter realocado o buffer).
            gone = state is not None and state["state"] in ("moved", "dropped")
            gone = gone or (reference is not None and reference.get("invalidated", False))
            entry = describe_var(frame, sym, heap, follow=not gone)
            if state is not None:
                entry["ownership"] = state
            if loans:
                entry["borrowed"] = loans
            if reference:
                entry["reference"] = reference
            if captured:
                entry["captured"] = {"mode": captured["mode"], "decl_line": captured["decl_line"]}
            result.append(entry)
        if block.function is not None:
            break
        block = block.superblock
    return result


def ownership_state(frame, sym):
    """Estado (viva, movida, parcialmente movida, liberada) pela MIR e pelas linhas já executadas."""
    fn = ownership.function_key(frame.name())
    file = frame_file(frame)
    for var in ownership_info.get(fn, {}).get("vars", []):
        if var["name"] == sym.name and var["decl_line"] == sym.line and var.get("file") == file:
            return ownership.state_at(var["events"], executed_lines(frame))
    return None


def active_loans(frame, sym, current_line, callee=None):
    """Empréstimos ativos da variável neste passo (borrows.py), ou [] se não há."""
    info = ownership_info.get(ownership.function_key(frame.name()), {})
    file = frame_file(frame)
    loans = [loan for loan in info.get("loans", [])
             if loan["owner"] == sym.name and loan["owner_decl_line"] == sym.line and loan.get("file") == file]
    if not loans:
        return []
    return borrows.state_at(loans, executed_lines(frame), current_line, callee, set(info.get("lines", [])))


def held_reference(frame, sym, current_line):
    """Empréstimo que esta variável segura (ela é a referência), ativo ou já encerrado."""
    file = frame_file(frame)
    info = ownership_info.get(ownership.function_key(frame.name()), {})
    loans = [loan for loan in info.get("loans", []) if loan.get("file") == file]
    if not loans:
        return None
    fn_lines = set(info.get("lines", []))
    reference = borrows.reference_at(loans, sym.name, executed_lines(frame), current_line, fn_lines=fn_lines)
    if reference is None or reference["active"]:
        return reference
    # Com os eventos do dono (reatribuição, move, drop), refaz a conta da invalidação.
    held = next((l for l in loans if l["holder"] == sym.name and l["line"] == reference["line"]), None)
    owner = next((v for v in info.get("vars", []) if held and v["name"] == held["owner"]
                  and v["decl_line"] == held["owner_decl_line"] and v.get("file") == file), None)
    return borrows.reference_at(loans, sym.name, executed_lines(frame), current_line,
                                owner["events"] if owner else None, fn_lines)


def describe_var(frame, sym, heap, follow=True):
    entry = {"name": sym.name, "is_arg": bool(sym.is_argument), "decl_line": sym.line}
    try:
        val = frame.read_var(sym)
        entry["type"] = str(val.type)
        entry["size"] = val.type.sizeof
        if val.address is not None:
            addr = int(val.address)
            entry["addr"] = hex(addr)
            entry["bytes"] = read_bytes(addr, val.type.sizeof)
        text = str(val)
        entry["value"] = text if len(text) <= MAX_VALUE_CHARS else text[:MAX_VALUE_CHARS] + "…"
    except (gdb.error, gdb.MemoryError, RuntimeError) as exc:
        entry["error"] = str(exc)
        return entry
    try:
        entry["layout"] = describe_layout(val, sym.type)
    except (gdb.error, gdb.MemoryError, RuntimeError, StopIteration) as exc:
        entry["layout_error"] = str(exc)
        return entry
    if not follow:
        return entry
    try:
        attach_pointers(entry["layout"], heap.follow(val))
    except (gdb.error, gdb.MemoryError, RuntimeError, StopIteration) as exc:
        entry["heap_error"] = str(exc)
    return entry


def snapshot():
    """Estado atual: frames do usuário, do mais recente ao mais antigo."""
    heap = HeapStep(registry, Mappings(gdb.current_progspace().filename))
    user_frames = []
    frame = gdb.newest_frame()
    while frame is not None:
        if is_user_frame(frame):
            user_frames.append(frame)
        frame = frame.older()
    update_frame_history(user_frames)
    call_ids = assign_call_ids(user_frames)
    frames = []
    for i, frame in enumerate(user_frames):
        sal = frame.find_sal()
        # Função do usuário que este frame chamou (o frame logo acima), para os
        # empréstimos reservados (ver borrows.state_at).
        callee = ownership.function_key(user_frames[i - 1].name()) if i > 0 else None
        entry = {"function": frame.name(), "file": file_key(sal.symtab), "line": sal.line,
                 "call": call_ids[i], "locals": collect_locals(frame, sal.line, heap, callee)}
        label = impl_label(frame.name() or "", entry["locals"])
        if label:
            entry["label"] = label
        frames.append(entry)
    heap.finish([v.get("layout") for f in frames for v in f["locals"]])
    objects = heap.object_list()
    resolve_stack_pointers(frames, objects)
    line = frames[0]["line"] if frames else None
    file = frames[0]["file"] if frames else None
    return {"file": file, "line": line, "depth": len(frames), "stdout_len": file_size(STDOUT),
            "frames": frames, "heap": objects}


def impl_label(name, local_vars):
    """Nome legível de um método de impl de trait: "crate::{impl#1}::drop" → "Nome::drop".

    O GDB não diz o tipo do impl; o tipo do `self` diz ("&mut d::Nome" → "Nome").
    """
    if "{impl#" not in name:
        return None
    self_var = next((v for v in local_vars if v["name"] == "self" and v.get("type")), None)
    if self_var is None:
        return None
    type_name = re.sub(r"^&(mut )?", "", self_var["type"]).split("<")[0].split("::")[-1]
    method = name.split("::")[-1]
    return f"{type_name}::{method}" if type_name else None


def resolve_stack_pointers(frames, objects):
    """Troca o endereço de um ponteiro para a stack pela variável que ele aponta.

    `frame` conta a partir do frame mais recente (0), como em `frames`.
    """
    spans = []
    for fi, frame in enumerate(frames):
        for var in frame["locals"]:
            if "addr" in var and var.get("size"):
                start = int(var["addr"], 16)
                spans.append((start, start + var["size"], fi, var["name"]))
    layouts = [v.get("layout") for f in frames for v in f["locals"]] + [o.get("layout") for o in objects]
    for layout in layouts:
        for seg in (layout or {}).get("segments", []):
            target = seg.get("points_to")
            if not target or target.get("kind") != "stack":
                continue
            addr = int(target["addr"], 16)
            for start, end, fi, name in spans:
                if start <= addr < end:
                    target.update({"frame": fi, "var": name, "offset": addr - start})
                    break


def mark_changes(steps):
    """Marca em cada variável se ela é nova ou se seus bytes mudaram desde o passo anterior.

    A chave junta a posição do frame contada de baixo (main = 0), o nome e o
    endereço: assim duas chamadas da mesma função não se confundem.
    """
    previous = {}
    for step in steps:
        current = {}
        total = len(step["frames"])
        for i, frame in enumerate(step["frames"]):
            for var in frame["locals"]:
                key = (total - 1 - i, frame["function"], var["name"], var.get("addr"))
                current[key] = var.get("bytes")
                var["changed"] = key not in previous or previous[key] != var.get("bytes")
        previous = current


# ---------------------------------------------------------------- execução

def step_into_user_code():
    """Avança até o início da próxima linha do código do usuário.

    - `step` pode entrar em código da biblioteca padrão (String::from,
      println!); nesse caso sai com `finish`.
    - Depois de um `finish` o programa fica no meio de uma linha, então
      continua dando `step` até o começo de uma linha.
    - Uma linha pode ter vários pontos de início no código gerado. Se voltou à
      mesma linha, no mesmo frame, num endereço mais adiante, ainda é a mesma
      execução da linha: continua. Um laço volta para um endereço anterior,
      então cada volta do laço continua aparecendo.
    Para se o programa terminar ou entrar em pânico.
    """
    start = gdb.newest_frame()
    start_line, start_pc = start.find_sal().line, start.pc()
    gdb.execute("step", to_string=True)
    for _ in range(500):
        if stopped():
            return
        frame = gdb.newest_frame()
        if not is_user_frame(frame):
            gdb.execute("finish", to_string=True)
            continue
        sal = frame.find_sal()
        at_line_start = frame.pc() == sal.pc
        same_execution = frame == start and sal.line == start_line and frame.pc() > start_pc
        if at_line_start and not same_execution:
            return
        gdb.execute("step", to_string=True)
    raise RuntimeError("não consegui voltar ao início de uma linha do usuário")


def break_on_user_functions():
    """Breakpoints em todas as funções do crate do usuário.

    Sem eles, uma closure passada para `.map()` nunca apareceria: quem a chama é a
    biblioteca padrão, e o traçador sai de lá com `finish`, que roda tudo até
    voltar. Com um breakpoint na closure, o `finish` para nela. O mesmo vale para
    um `impl Display` chamado pelo println! e para um `impl Drop`.

    `rbreak` não serve: ele tenta os nomes no formato mangled (`_RNv...`) e o GDB
    não os acha. Os nomes legíveis vêm de `info functions`, e o endereço de cada
    um, da tabela de símbolos.
    """
    try:
        out = gdb.execute(f"info functions ^{re.escape(CRATE)}::", to_string=True)
    except gdb.error:
        return []
    created = []
    for name in re.findall(r"^\d*:?\s*(?:static )?fn (.+?)\(", out, re.M):
        sym = None
        for look in (gdb.lookup_static_symbol, gdb.lookup_global_symbol):
            try:
                sym = look(name)
            except (gdb.error, RuntimeError):
                sym = None
            if sym is not None:
                break
        if sym is None or not sym.is_function or file_key(sym.symtab) is None or is_derived(sym):
            continue
        try:
            start = int(sym.value().address)
            addr = after_prologue(start, sym.symtab)
            created.append(gdb.Breakpoint(f"*{addr:#x}", internal=True))
            created.append(EntryCatcher(f"*{start:#x}", internal=True))
        except (gdb.error, RuntimeError):
            continue
    return created


def after_prologue(start, symtab):
    """Endereço depois do prólogo: a segunda entrada da tabela de linhas da função.

    No endereço inicial os argumentos ainda não estão nos seus lugares (aparecem
    com lixo). O GDB faz a mesma conta num `break função`.
    """
    block = gdb.block_for_pc(start)
    while block is not None and block.function is None:
        block = block.superblock
    if block is None:
        return start
    pcs = sorted({e.pc for e in symtab.linetable() if block.start <= e.pc < block.end})
    return pcs[1] if len(pcs) > 1 else start


def parse_panic(stderr_text, fallback_line):
    m = re.search(r"panicked at (.+?):(\d+):(\d+):\n(.*?)(?:\nnote:|\nstack backtrace:|\Z)", stderr_text, re.S)
    if not m:
        return {"message": stderr_text.strip()[:500], "line": fallback_line}
    path = m.group(1)
    if SOURCE_ROOT is None:
        path = os.path.basename(path)
    return {"message": m.group(4).strip(), "line": int(m.group(2)), "column": int(m.group(3)),
            "file": path}


def exit_code():
    try:
        return int(gdb.parse_and_eval("$_exitcode"))
    except (gdb.error, RuntimeError):
        return None


def main():
    global panic_bp, ownership_info
    ownership_status = {"available": False}
    if OWNERSHIP_ON:
        try:
            borrows_error = None
            if OWNERSHIP_FILE:
                with open(OWNERSHIP_FILE, encoding="utf-8") as fh:
                    loaded = json.load(fh)
                if isinstance(loaded, dict) and isinstance(loaded.get("error"), str):
                    raise RuntimeError(loaded["error"])
                ownership_info = loaded["functions"]
                borrows_error = loaded.get("borrows_error")
            elif SOURCE_ROOT is None:
                ownership_info = ownership.analyze(os.environ["RT_SOURCE"], CRATE, EDITION)
                try:
                    ownership_info = ownership.merge(
                        ownership_info, borrows.analyze(os.environ["RT_SOURCE"], CRATE, EDITION))
                except Exception as exc:  # empréstimos são opcionais: move e drop seguem
                    borrows_error = str(exc)[:300]
            else:
                ownership_info = ownership.analyze_cargo(SOURCE_ROOT, CARGO_BIN, MIR_TARGET)
                try:
                    ownership_info = ownership.merge(ownership_info, ownership.cargo_dump(
                        SOURCE_ROOT, CARGO_BIN, MIR_TARGET, borrows.FLAGS, borrows.read_dump))
                except Exception as exc:
                    borrows_error = str(exc)[:300]
            ownership_status = {"available": True, "borrows": borrows_error is None}
            if borrows_error:
                ownership_status["borrows_reason"] = borrows_error
        except Exception as exc:  # a análise é opcional: o trace segue sem ela
            ownership_status = {"available": False, "reason": str(exc)[:300]}
    gdb.execute("set pagination off")
    gdb.execute("set confirm off")
    # o layout dos tipos do programa sai do binário, sem precisar rodar
    try:
        types = type_layout.describe_types(CRATE)
    except Exception:  # opcional: o trace segue sem ele
        types = []
    gdb.execute("set print pretty off")
    gdb.execute("set environment RUST_BACKTRACE 0")
    if os.environ.get("RT_KEEP_ASLR"):
        # No Docker, o seccomp padrão não deixa o GDB desligar a aleatorização
        # de endereços (personality), e ele avisaria a cada execução. Os
        # endereços mudam entre execuções; o resto do trace é o mesmo.
        gdb.execute("set disable-randomization off")
    gdb.events.stop.connect(on_stop)
    gdb.execute(f"break {CRATE}::main", to_string=True)
    panic_bp = gdb.Breakpoint("__rustc::rust_begin_unwind", internal=True)

    if MEMORY_BYTES:
        # O limite vale só para o programa: o GDB precisa de bem mais memória
        # virtual que ele, e um limite no GDB o impede de iniciar (GDB 18).
        kb = MEMORY_BYTES // 1024
        gdb.execute(f"""set exec-wrapper sh -c 'ulimit -v {kb}; exec "$0" "$@"'""")
    redirect = f"> {STDOUT} 2> {STDERR}"
    if STDIN:
        redirect = f"< {STDIN} " + redirect
    gdb.execute(f"run {redirect}", to_string=True)
    user_bps = break_on_user_functions()
    skip_to_body()

    started = time.monotonic()
    steps = []
    stop_reason = "max_steps"
    panic = None
    signal = None
    for _ in range(MAX_STEPS):
        if time.monotonic() - started > TIMEOUT:
            stop_reason = "timeout"
            break
        if not process_alive():
            stop_reason = "exited"
            break
        if state["panicked"]:
            snap = snapshot()
            snap["panic"] = True
            steps.append(snap)
            panic_line = snap["line"]
            for bp in user_bps:  # um Drop do usuário rodaria no desmonte da stack
                bp.delete()
            user_bps = []
            gdb.execute("continue", to_string=True)  # deixa a mensagem ser escrita
            with open(STDERR, encoding="utf-8", errors="replace") as fh:
                panic = parse_panic(fh.read(), panic_line)
            stop_reason = "panic"
            break
        if state["signal"] is not None:
            # Ex.: SIGABRT de memória esgotada. O passo mostra a stack naquele momento.
            snap = snapshot()
            snap["signal"] = state["signal"]
            steps.append(snap)
            signal = state["signal"]
            stop_reason = "signal"
            break
        if not is_user_frame(gdb.newest_frame()):
            stop_reason = "left_user_code"
            break
        steps.append(snapshot())
        if frame_history:
            frame_history[0][1].append(steps[-1]["line"])
        depth_before = steps[-1]["depth"]
        try:
            step_into_user_code()
            if not stopped() and count_user_frames() > depth_before:
                skip_to_body()
            if not stopped():
                mark_passed_lines()
        except gdb.error as exc:
            stop_reason = "exited" if not process_alive() else f"gdb_error: {exc}"
            break

    mark_changes(steps)
    trace = {
        "version": TRACE_VERSION,
        "source": SOURCE if SOURCE_ROOT is None else (steps[0]["file"] if steps else None),
        "project": None if SOURCE_ROOT is None else {"bin": CARGO_BIN},
        "crate": CRATE,
        "rustc": RUSTC,
        "stdin": open(STDIN, encoding="utf-8", errors="replace").read() if STDIN else None,
        "stop_reason": stop_reason,
        "exit_code": exit_code() if not process_alive() else None,
        "panic": panic,
        "signal": signal,
        "compile_errors": [],
        "ownership": ownership_status,
        "steps": steps,
        "returns": {str(k): v for k, v in sorted(returns.items())},
        "types": types,
    }
    with open(OUT, "w", encoding="utf-8") as fh:
        json.dump(trace, fh, ensure_ascii=False, indent=1)

    if process_alive():
        gdb.execute("kill", to_string=True)


main()
