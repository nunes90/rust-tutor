#!/usr/bin/env python3
"""Testes de tracer/instrument.py: python3 tests/test_instrument.py"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "tracer"))
from instrument import CALL, instrument, repr_c  # noqa: E402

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


def check_tree():
    """O espelho de um projeto: .rs preparados, o resto igual, só regrava o que mudou."""
    import tempfile
    from instrument import mirror_tree

    with tempfile.TemporaryDirectory() as tmp:
        src, dst = Path(tmp, "proj"), Path(tmp, "espelho")
        (src / "src").mkdir(parents=True)
        (src / "target" / "debug").mkdir(parents=True)
        (src / ".git").mkdir()
        (src / "Cargo.toml").write_text('[package]\nname = "p"\n')
        (src / "src" / "main.rs").write_text("fn main() {\n    let a = 1;\n}\n")
        (src / "src" / "dados.txt").write_text("oi")
        (src / "target" / "debug" / "lixo").write_text("x")
        (src / ".git" / "HEAD").write_text("x")
        problems = []
        if mirror_tree(src, dst) != 3:
            problems.append("primeira cópia: esperava 3 arquivos")
        if CALL not in (dst / "src" / "main.rs").read_text():
            problems.append("main.rs não foi preparado")
        if (dst / "target").exists() or (dst / ".git").exists():
            problems.append("copiou target/ ou .git")
        if mirror_tree(src, dst) != 0:
            problems.append("segunda cópia regravou arquivos sem mudança")
        (src / "src" / "dados.txt").unlink()
        (dst / "Cargo.lock").write_text("gerado")
        if mirror_tree(src, dst) != 1 or (dst / "src" / "dados.txt").exists():
            problems.append("não tirou do espelho o arquivo apagado")
        if not (dst / "Cargo.lock").exists():
            problems.append("apagou o Cargo.lock do espelho")
        return problems


REPR_C_SRC = """// struct Comentario { a: u8 }
#[derive(Debug)]
pub enum IpAddr { V4(u8, u8, u8, u8), V6(String) }
#[repr(u8)]
enum Ja { A, B }
struct Ponto { a: u8, b: u32 }
pub(crate) struct Tupla(u8, u64);
enum Vazio {}
fn main() {
    let s = "struct NaoE { x: u8 }";
    let c = '"';
    struct Local<'a> { r: &'a u8 }
    let _ = r#"enum X { "# ;
}
"""


def check_repr_c():
    """`#[repr(C)]` em IpAddr, Ponto, Tupla e Local; nada em comentário, string,
    no que já tem repr e no enum vazio; as linhas não mudam."""
    out = repr_c(REPR_C_SRC)
    problems = []
    marked = [line.split("#[repr(C)] ")[1].split("{")[0].split("(")[0].strip()
              for line in out.splitlines() if "#[repr(C)] " in line]
    if marked != ["pub enum IpAddr", "struct Ponto", "pub", "struct Local<'a>"]:
        problems.append(f"repr(C) nos lugares errados: {marked}")
    if out.count("\n") != REPR_C_SRC.count("\n"):
        problems.append("repr(C) mudou o número de linhas")
    return problems


def main():
    failed = 0
    for problem in check_repr_c():
        failed += 1
        print(f"FALHOU (repr(C)): {problem}")
    for problem in check_tree():
        failed += 1
        print(f"FALHOU (espelho): {problem}")
    for src, expected in CASES:
        out = instrument(src)
        got = out.count(CALL)
        same_lines = out.count("\n") == src.count("\n")
        if got != expected or not same_lines:
            failed += 1
            print(f"FALHOU: esperava {expected}, veio {got}\n{src}\n---\n{out}")
    print(f"{len(CASES) + 2 - failed} de {len(CASES) + 2} passaram")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
