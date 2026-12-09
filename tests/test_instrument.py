#!/usr/bin/env python3
"""Testes de tracer/instrument.py: python3 tests/test_instrument.py"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tracer"))
from instrument import CALL, instrument  # noqa: E402

CASES = [
    # (entrada, quantas chamadas entram)
    ("fn main() {\n    let a = 1;\n    let b = 2;\n}\n", 1),
    ("fn main() {\n    let a = 1;\n    println!(\"{a}\");\n}\n", 1),
    ("fn f() -> i32 {\n    let a = 1;\n    a\n}\n", 0),
    ("fn main() {\n    for i in 0..3 {\n        let x = i;\n    }\n}\n", 1),
    ("fn main() {\n    for i in 0..3 {\n        let x = i;\n    }\n    let y = 2;\n}\n", 2),
    ("fn main() {\n    if true { let a = 1; } else { let b = 2; }\n    let c = 3;\n}\n", 3),
    ("struct S { a: i32 }\nfn main() { let s = S { a: 1 }; }\n", 1),
    ("fn main() {\n    let s = \"}; let x = 1;\";\n}\n", 1),
    ("fn main() {\n    let s = r#\"{ let\"# ;\n    // let z = 1; }\n}\n", 1),
    ("fn f<'a>(x: &'a str) {\n    let c = 'x';\n    let d = '\\'';\n}\n", 1),
    ("fn main() {\n    let v = vec![0; 3];\n    match v.len() { 3 => {}, _ => {} }\n}\n", 0),  # termina num match
    ("fn main() {\n    #[allow(unused)]\n    let a = 1;\n}\n", 1),
    ("fn main() {\n    let x = if true { 1 } else { 2 };\n}\n", 1),
    ("fn main() {\n    let Some(a) = Some(1) else { return; };\n}\n", 1),
    ("mod m { use std::fmt; }\ntrait T { fn f(); }\n", 0),
    # um bloco com variáveis que termina noutra instrução também recebe
    ("fn main() {\n    let v = vec![1];\n    println!(\"{v:?}\");\n}\n", 1),
    ("fn main() {\n    let v = vec![1];\n    for x in &v {\n        println!(\"{x}\");\n    }\n}\n", 1),
    ("fn f() -> i32 {\n    let v = 1;\n    if v > 0 { 1 } else { 2 }\n}\n", 0),
    ("fn main() {\n    println!(\"oi\");\n}\n", 0),
]


def main():
    failed = 0
    for src, expected in CASES:
        out = instrument(src)
        got = out.count(CALL)
        same_lines = out.count("\n") == src.count("\n")
        if got != expected or not same_lines:
            failed += 1
            print(f"FALHOU: esperava {expected}, veio {got}\n{src}\n---\n{out}")
    print(f"{len(CASES) - failed} de {len(CASES)} passaram")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
