#!/usr/bin/env python3
"""Roda o traçador em cada exemplo e compara com o trace esperado.

    python3 tests/run_tests.py            # compara
    python3 tests/run_tests.py --update   # regrava os esperados (revise com git diff)
    python3 tests/run_tests.py 04_layout  # só os exemplos cujo nome contém o texto

Antes de comparar, o trace é normalizado para não depender da máquina:
    - endereços (da stack, do heap e nos destinos de ponteiros) viram rótulos na
      ordem em que aparecem (A1, A2, ...);
    - bytes de ponteiros, de padding e sem uso viram "??" (mudam a cada execução);
    - endereços dentro de textos viram 0x?;
    - a versão do rustc e o texto completo dos erros de compilação saem.
"""

import difflib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
EXPECTED = ROOT / "tests" / "expected"
MASKED_ROLES = {"padding", "unused"}


def normalize(trace, stdout):
    addr_labels = {}

    def label(addr):
        if addr not in addr_labels:
            addr_labels[addr] = f"A{len(addr_labels) + 1}"
        return addr_labels[addr]

    out = {k: trace.get(k) for k in ("version", "source", "stop_reason", "exit_code", "stdin")}
    if trace.get("panic"):
        out["panic"] = {k: trace["panic"].get(k) for k in ("message", "line")}
    out["compile_errors"] = [
        {k: e.get(k) for k in ("level", "code", "message", "line", "column", "label")}
        for e in trace.get("compile_errors", [])
    ]
    out["stdout"] = stdout
    out["steps"] = []
    for step in trace.get("steps", []):
        s = {k: step.get(k) for k in ("file", "line", "depth", "stdout_len", "panic") if k in step}
        s["frames"] = []
        for frame in step["frames"]:
            f = {"function": frame["function"], "file": frame.get("file"), "line": frame["line"],
                 "call": frame.get("call"), "locals": []}
            if "label" in frame:
                f["label"] = frame["label"]
            for var in frame["locals"]:
                f["locals"].append(normalize_block(var, label))
            s["frames"].append(f)
        s["heap"] = [normalize_block(obj, label) for obj in step.get("heap", [])]
        out["steps"].append(s)
    out["returns"] = {k: (re.sub(r"0x[0-9a-f]+", "0x?", v) if isinstance(v, str) else v)
                      for k, v in (trace.get("returns") or {}).items()}
    out["types"] = trace.get("types", [])
    return out


def normalize_block(block, label):
    """Normaliza uma variável ou um objeto do heap (os dois têm addr, bytes e layout)."""
    b = json.loads(json.dumps(block))
    if "addr" in b:
        b["addr"] = label(b["addr"])
    if "value" in b:
        b["value"] = re.sub(r"0x[0-9a-f]+", "0x?", b["value"])
    if "bytes" in b:
        b["bytes"] = mask_bytes(b["bytes"], b.get("layout"))
    for seg in (b.get("layout") or {}).get("segments", []):
        target = seg.get("points_to")
        if target and "addr" in target:
            target["addr"] = label(target["addr"])
    return b


def mask_bytes(text, layout):
    data = text.split()
    if not layout:
        return " ".join(data)
    for seg in layout.get("segments", []):
        if seg["role"] in MASKED_ROLES or seg.get("pointer"):
            for i in range(seg["offset"], min(len(data), seg["offset"] + seg["size"])):
                data[i] = "??"
    return " ".join(data)


def run_example(src):
    name = src.stem
    # Via bash, para não depender do bit de execução do run.sh.
    subprocess.run(["bash", str(ROOT / "scripts" / "run.sh"), str(src)], cwd=ROOT,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    trace_path = ROOT / "build" / f"{name}.trace.json"
    if not trace_path.exists():
        return None
    stdout_path = ROOT / "build" / f"{name}.stdout"
    stdout = stdout_path.read_text(errors="replace") if stdout_path.exists() else ""
    trace = json.loads(trace_path.read_text())
    if trace.get("stop_reason") == "compile_error":
        stdout = ""
    return normalize(trace, stdout)


def main(argv):
    update = "--update" in argv
    filters = [a for a in argv if not a.startswith("--")]
    EXPECTED.mkdir(parents=True, exist_ok=True)
    examples = sorted((ROOT / "examples").glob("*.rs"))
    if filters:
        examples = [e for e in examples if any(f in e.stem for f in filters)]

    failures = 0
    for src in examples:
        got = run_example(src)
        expected_path = EXPECTED / f"{src.stem}.json"
        if got is None:
            print(f"FALHOU  {src.stem}: nenhum trace gerado (veja build/{src.stem}.gdb.log)")
            failures += 1
            continue
        got_text = json.dumps(got, ensure_ascii=False, indent=1) + "\n"
        if update:
            expected_path.write_text(got_text)
            print(f"gravado {src.stem}")
            continue
        if not expected_path.exists():
            print(f"FALHOU  {src.stem}: sem trace esperado (rode com --update)")
            failures += 1
            continue
        want_text = expected_path.read_text()
        if got_text == want_text:
            print(f"ok      {src.stem}")
        else:
            failures += 1
            print(f"FALHOU  {src.stem}")
            diff = difflib.unified_diff(want_text.splitlines(), got_text.splitlines(),
                                        "esperado", "obtido", lineterm="", n=2)
            for line in list(diff)[:40]:
                print("        " + line)

    if not update:
        print(f"\n{len(examples) - failures} de {len(examples)} passaram")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
