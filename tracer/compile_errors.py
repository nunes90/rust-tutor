"""Converte os diagnósticos do rustc (--error-format=json) num trace sem passos.

Uso: python3 compile_errors.py diagnosticos.json fonte.rs saida.trace.json "rustc --version"
"""

import json
import os
import sys


def main(diag_path, source, out, rustc):
    errors = []
    with open(diag_path, encoding="utf-8") as fh:
        for raw in fh:
            raw = raw.strip()
            if not raw.startswith("{"):
                continue
            d = json.loads(raw)
            if d.get("level") not in ("error", "warning"):
                continue
            if d.get("message", "").startswith("aborting due to"):
                continue
            span = next((s for s in d.get("spans", []) if s.get("is_primary")), None)
            errors.append({
                "level": d["level"],
                "code": (d.get("code") or {}).get("code"),
                "message": d.get("message"),
                "file": os.path.basename(span["file_name"]) if span else None,
                "line": span["line_start"] if span else None,
                "column": span["column_start"] if span else None,
                "end_line": span["line_end"] if span else None,
                "end_column": span["column_end"] if span else None,
                "label": span.get("label") if span else None,
                "rendered": d.get("rendered"),
            })
    trace = {
        "version": 4,
        "source": os.path.basename(source),
        "rustc": rustc,
        "stop_reason": "compile_error",
        "compile_errors": errors,
        "steps": [],
    }
    with open(out, "w", encoding="utf-8") as fh:
        json.dump(trace, fh, ensure_ascii=False, indent=1)


if __name__ == "__main__":
    main(*sys.argv[1:5])
