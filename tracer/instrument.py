"""Prepara o código para o traçador: as variáveis de um bloco aparecem até o `}`.

O escopo de uma variável do Rust começa depois do `let` e vai até o fim do
bloco, mas o código do `}` (os drops) fica fora dele. Então, no passo do `}`,
a última variável declarada já sumiu; e se o `let` é a última instrução, o
escopo dela não tem nenhuma instrução de máquina, e o LLVM descarta a variável
inteira: ela não aparece nas informações de depuração. Em

    fn main() {
        let a = 1;
        let b = 2;
    }

o `b` nunca apareceria. Aqui, antes do `}` de um bloco que declara variáveis e
termina numa instrução com `;` (ou num laço, que vale `()`), entra
`::core::hint::black_box(());`, na mesma linha: os números de linha não mudam,
e a chamada (que não faz nada) fica dentro do escopo de todas as variáveis do
bloco, como o último passo antes do `}`.

A análise é por tokens, sem um parser completo: comentários, strings (inclusive
brutas, r#"..."#), caracteres e lifetimes são pulados, e cada `{`, `(` e `[`
abre um nível. Um bloco recebe a chamada quando, no nível dele, alguma
instrução começa com `let` e a última coisa antes do `}` é um `;` ou o `}` de um
`for`, `while` ou `loop`. Um bloco que termina numa expressão (o valor dele) não
muda. Só blocos de código têm `let`, então structs, match e `use {...}` não
entram.

Se o código preparado não compilar (uma `const fn`, por exemplo), quem chama
compila o original.

Uso: python3 instrument.py entrada.rs saida.rs
"""

import re
import sys

CALL = "::core::hint::black_box(()); "
RAW_STRING = re.compile(r'(?:b|c)?r(#*)"')


class Frame:
    def __init__(self, kind):
        self.kind = kind  # "{", "(" ou "["
        self.first = None  # primeira palavra da instrução atual
        self.pending_attr = False
        self.last_first = None  # primeira palavra da última instrução fechada com ;
        self.clean_after_semicolon = False
        # a última coisa do bloco é um laço (for, while, loop), que vale ()
        self.clean_after_loop = False
        self.has_let = False  # o bloco declara alguma variável


def _skip_string(src, i):
    """i aponta para a aspa de abertura; devolve o índice depois da de fechamento."""
    i += 1
    while i < len(src):
        if src[i] == "\\":
            i += 2
            continue
        if src[i] == '"':
            return i + 1
        i += 1
    return i


def insertion_points(src):
    """Posições dos `}` que fecham um bloco terminado num `let`."""
    points = []
    stack = []
    i = 0
    n = len(src)

    def token(text):
        """Um token significativo no nível atual."""
        if not stack:
            return
        top = stack[-1]
        if top.kind != "{":
            return
        top.clean_after_semicolon = False
        top.clean_after_loop = False
        if top.first is None:
            if text == "#":
                top.pending_attr = True
            elif text == "[" and top.pending_attr:
                pass  # o colchete do atributo; o conteúdo fica num nível próprio
            else:
                top.first = text
                top.pending_attr = False

    while i < n:
        c = src[i]
        # comentários
        if src.startswith("//", i):
            j = src.find("\n", i)
            i = n if j < 0 else j
            continue
        if src.startswith("/*", i):
            depth = 1
            i += 2
            while i < n and depth:
                if src.startswith("/*", i):
                    depth += 1
                    i += 2
                elif src.startswith("*/", i):
                    depth -= 1
                    i += 2
                else:
                    i += 1
            continue
        if c.isspace():
            i += 1
            continue
        # strings brutas: r"..", r#".."#, br"..", cr".."
        m = RAW_STRING.match(src, i)
        if m and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            hashes = m.group(1)
            end = src.find('"' + hashes, m.end())
            token("STR")
            i = n if end < 0 else end + 1 + len(hashes)
            continue
        if c == '"':
            token("STR")
            i = _skip_string(src, i)
            continue
        if c == "'":
            # caractere ('a', '\n', '\u{e9}') ou lifetime ('a, 'static)
            if i + 1 < n and src[i + 1] == "\\":
                j = src.find("'", i + 2)
                i = n if j < 0 else j + 1
                token("CHAR")
                continue
            if i + 2 < n and src[i + 2] == "'":
                i += 3
                token("CHAR")
                continue
            j = i + 1
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            i = j
            token("LIFETIME")
            continue
        if c.isalpha() or c == "_":
            j = i
            while j < n and (src[j].isalnum() or src[j] == "_"):
                j += 1
            word = src[i:j]
            # b"..", c"..": o prefixo e a string viram um token só
            if word in ("b", "c") and j < n and src[j] == '"':
                token("STR")
                i = _skip_string(src, j)
                continue
            if word in ("b",) and j < n and src[j] == "'":
                k = src.find("'", j + 2 if j + 1 < n and src[j + 1] == "\\" else j + 1)
                token("CHAR")
                i = n if k < 0 else k + 1
                continue
            token(word)
            i = j
            continue
        if c in "{([":
            token(c)
            stack.append(Frame(c))
            i += 1
            continue
        if c in "})]":
            closed = stack.pop() if stack else None
            if closed and c == "}" and closed.kind == "{":
                if closed.has_let and (closed.clean_after_semicolon or closed.clean_after_loop):
                    points.append(i)
            # O fim de um bloco pode fechar uma instrução do nível de cima sem ;
            # (`if x { .. }`, `for .. { .. }`, um `fn` aninhado). Uma instrução que
            # começa com `let` só termina no ;, então só as outras recomeçam aqui.
            if stack and stack[-1].kind == "{" and c == "}":
                top = stack[-1]
                top.clean_after_semicolon = False
                top.clean_after_loop = top.first in ("for", "while", "loop")
                if top.first != "let":
                    top.first = None
            i += 1
            continue
        if c == ";":
            if stack and stack[-1].kind == "{":
                top = stack[-1]
                top.last_first = top.first
                top.has_let = top.has_let or top.first == "let"
                top.first = None
                top.pending_attr = False
                top.clean_after_semicolon = True
            i += 1
            continue
        token(c)
        i += 1
    return points


def instrument(src):
    out = src
    for pos in sorted(insertion_points(src), reverse=True):
        out = out[:pos] + CALL + out[pos:]
    return out


def main():
    if len(sys.argv) != 3:
        print("uso: instrument.py entrada.rs saida.rs", file=sys.stderr)
        sys.exit(2)
    with open(sys.argv[1], encoding="utf-8") as fh:
        src = fh.read()
    with open(sys.argv[2], "w", encoding="utf-8") as fh:
        fh.write(instrument(src))


if __name__ == "__main__":
    main()
