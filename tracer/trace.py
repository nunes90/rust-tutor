"""Traçador da fase 0: roda dentro do GDB e grava um trace JSON.

Uso (normalmente via scripts/run.sh):
    RT_CRATE=ipaddr RT_SOURCE=ipaddr.rs RT_OUT=build/ipaddr.trace.json \
    RT_STDOUT=build/ipaddr.stdout gdb -batch -nx -x tracer/trace.py ./build/ipaddr

Variáveis de ambiente:
    RT_CRATE      nome do crate (o nome do binário); o ponto de partida é <crate>::main
    RT_SOURCE     nome do arquivo .rs do usuário; só frames desse arquivo entram no trace
    RT_OUT        caminho do JSON de saída
    RT_STDOUT     para onde vai a saída do programa (separada do GDB)
    RT_MAX_STEPS  limite de passos (padrão 500)
    RT_RUSTC      texto de `rustc --version`, gravado no trace

Limitações conhecidas (ver docs/PLANEJAMENTO.md):
    - não segue ponteiros para o heap (fase 2)
    - não sabe se um valor foi movido (fase 4)
    - variável cujo `let` ainda não terminou pode aparecer com lixo
"""

import json
import os
import os.path

import gdb

CRATE = os.environ["RT_CRATE"]
SOURCE = os.path.basename(os.environ["RT_SOURCE"])
OUT = os.environ["RT_OUT"]
STDOUT = os.environ.get("RT_STDOUT", "/dev/null")
MAX_STEPS = int(os.environ.get("RT_MAX_STEPS", "500"))
RUSTC = os.environ.get("RT_RUSTC", "")

TRACE_VERSION = 0


def is_user_frame(frame):
    sal = frame.find_sal()
    return sal.symtab is not None and os.path.basename(sal.symtab.filename) == SOURCE


def read_bytes(addr, size):
    if size == 0:
        return ""
    raw = bytes(gdb.selected_inferior().read_memory(addr, size))
    return raw.hex(" ")


def collect_locals(frame, current_line):
    """Variáveis visíveis na linha atual, da mais interna para a mais externa.

    Sobe pelos blocos léxicos até o bloco da função. Uma variável só entra se
    foi declarada antes da linha atual (evita mostrar lixo de `let` futuro).
    Se dois blocos têm o mesmo nome (sombreamento), vale o mais interno.
    """
    seen = set()
    result = []
    try:
        block = frame.block()
    except RuntimeError:
        return result
    while block is not None:
        for sym in block:
            if not (sym.is_variable or sym.is_argument):
                continue
            if sym.name in seen:
                continue
            if not sym.is_argument and sym.line >= current_line:
                continue
            seen.add(sym.name)
            result.append(describe_var(frame, sym))
        if block.function is not None:
            break
        block = block.superblock
    return result


def describe_var(frame, sym):
    entry = {"name": sym.name, "is_arg": bool(sym.is_argument), "decl_line": sym.line}
    try:
        val = frame.read_var(sym)
        entry["type"] = str(val.type)
        entry["size"] = val.type.sizeof
        if val.address is not None:
            addr = int(val.address)
            entry["addr"] = hex(addr)
            entry["bytes"] = read_bytes(addr, val.type.sizeof)
        entry["value"] = str(val)
    except (gdb.error, gdb.MemoryError, RuntimeError) as exc:
        entry["error"] = str(exc)
    return entry


def snapshot():
    frames = []
    frame = gdb.newest_frame()
    while frame is not None:
        if is_user_frame(frame):
            sal = frame.find_sal()
            frames.append(
                {
                    "function": frame.name(),
                    "line": sal.line,
                    "locals": collect_locals(frame, sal.line),
                }
            )
        frame = frame.older()
    top = gdb.newest_frame().find_sal()
    return {"line": top.line, "frames": frames}


def process_alive():
    inf = gdb.selected_inferior()
    return inf is not None and inf.pid != 0


def step_into_user_code():
    """Avança até o início da próxima linha do código do usuário.

    `step` pode entrar em código da biblioteca padrão (String::from, println!);
    nesse caso sai com `finish`. Depois de um `finish` o programa fica no meio
    de uma linha, então continua dando `step` até parar no começo de uma linha:
    assim cada passo do trace é uma linha nova, sem repetições.
    """
    gdb.execute("step", to_string=True)
    for _ in range(200):
        if not process_alive():
            return
        frame = gdb.newest_frame()
        if not is_user_frame(frame):
            gdb.execute("finish", to_string=True)
            continue
        if frame.pc() == frame.find_sal().pc:
            return
        gdb.execute("step", to_string=True)
    raise RuntimeError("não consegui voltar ao início de uma linha do usuário")


def main():
    gdb.execute("set pagination off")
    gdb.execute("set confirm off")
    gdb.execute("set print pretty off")
    gdb.execute(f"break {CRATE}::main", to_string=True)
    gdb.execute(f"run > {STDOUT}", to_string=True)

    steps = []
    stop_reason = "max_steps"
    for _ in range(MAX_STEPS):
        if not process_alive():
            stop_reason = "exited"
            break
        if not is_user_frame(gdb.newest_frame()):
            stop_reason = "left_user_code"
            break
        steps.append(snapshot())
        try:
            step_into_user_code()
        except gdb.error as exc:
            stop_reason = "exited" if not process_alive() else f"gdb_error: {exc}"
            break

    trace = {
        "version": TRACE_VERSION,
        "source": SOURCE,
        "crate": CRATE,
        "rustc": RUSTC,
        "stop_reason": stop_reason,
        "steps": steps,
    }
    with open(OUT, "w", encoding="utf-8") as fh:
        json.dump(trace, fh, ensure_ascii=False, indent=1)

    if process_alive():
        gdb.execute("kill", to_string=True)


main()
