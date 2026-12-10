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

Uso:
    python3 instrument.py entrada.rs saida.rs
    python3 instrument.py --tree projeto/ espelho/
    python3 instrument.py --repr-c entrada.rs saida.rs
    python3 instrument.py --tree --repr-c projeto/ espelho/

Com `--repr-c`, em vez de preparar para o traçador, põe `#[repr(C)]` em cada
struct e enum (na mesma linha), para comparar o layout com o da ordem declarada.

A segunda forma espelha um projeto Cargo inteiro: copia os arquivos (sem
`target/`, `.git` e pastas ocultas), prepara cada `.rs` e só regrava o que
mudou, para o Cargo não recompilar à toa. Sai com 3 se o projeto for grande
demais para espelhar (aí quem chama compila o original).
"""

import os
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


def code_mask(src):
    """O código com comentários, strings e caracteres trocados por espaços.

    Mantém o tamanho e as quebras de linha: uma posição no texto mascarado é a
    mesma no original.
    """
    out = list(src)
    i, n = 0, len(src)

    def blank(a, b):
        for k in range(a, min(b, n)):
            if out[k] != "\n":
                out[k] = " "

    while i < n:
        c = src[i]
        if src.startswith("//", i):
            j = src.find("\n", i)
            j = n if j < 0 else j
            blank(i, j)
            i = j
        elif src.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if src.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif src.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            blank(i, j)
            i = j
        elif (m := RAW_STRING.match(src, i)) and (i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")):
            end = src.find('"' + m.group(1), m.end())
            j = n if end < 0 else end + 1 + len(m.group(1))
            blank(i, j)
            i = j
        elif c == '"':
            j = _skip_string(src, i)
            blank(i, j)
            i = j
        elif c == "'":
            # caractere ('x', '\n', '\u{41}') ou lifetime ('a)
            if i + 1 < n and src[i + 1] == "\\":
                j = src.find("'", i + 2)
                j = n if j < 0 else j + 1
                blank(i, j)
                i = j
            elif i + 2 < n and src[i + 2] == "'":
                blank(i, i + 3)
                i += 3
            else:
                i += 1
        else:
            i += 1
    return "".join(out)


ITEM = re.compile(r"(?m)^([ \t]*)((?:pub(?:\([^)]*\))?\s+)?(struct|enum)\s+([A-Za-z_]\w*))")


def repr_c(src):
    """Põe `#[repr(C)]` antes de cada struct e enum que ainda não tem `repr`.

    Fica de fora o enum sem variantes, em que `repr(C)` não compila.
    """
    mask = code_mask(src)
    inserts = []
    for m in ITEM.finditer(mask):
        # os atributos logo acima (linhas seguidas começando com #[)
        above = mask[:m.start()].rstrip("\n").split("\n")
        attrs = []
        while above and above[-1].strip().startswith("#"):
            attrs.append(above.pop())
        if any("repr" in a for a in attrs):
            continue
        rest = mask[m.end():m.end() + 200]
        if m.group(3) == "enum" and re.match(r"\s*(<[^{]*>)?\s*\{\s*\}", rest):
            continue
        inserts.append(m.start(2))
    out = src
    for pos in reversed(inserts):
        out = out[:pos] + "#[repr(C)] " + out[pos:]
    return out


def instrument(src):
    out = src
    for pos in sorted(insertion_points(src), reverse=True):
        out = out[:pos] + CALL + out[pos:]
    return out


MAX_TREE_FILES = 5000
MAX_TREE_BYTES = 64 * 1024 * 1024
SKIP_DIRS = {"target", "node_modules"}
# arquivos que o Cargo gera no espelho e que o projeto pode não ter
KEEP_IN_MIRROR = {"Cargo.lock"}


class TooBig(Exception):
    pass


def _project_files(src):
    """Caminhos relativos dos arquivos do projeto, sem target/, .git e pastas ocultas."""
    files = []
    total = 0
    for dirpath, dirnames, filenames in os.walk(src):
        dirnames[:] = sorted(d for d in dirnames if d not in SKIP_DIRS and not d.startswith(".")
                             and not os.path.islink(os.path.join(dirpath, d)))
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            if not os.path.isfile(full):
                continue
            total += os.path.getsize(full)
            files.append(os.path.relpath(full, src))
            if len(files) > MAX_TREE_FILES or total > MAX_TREE_BYTES:
                raise TooBig()
    return files


def mirror_tree(src, dst, transform=None):
    """Espelha `src` em `dst`, com os `.rs` preparados. Devolve quantos arquivos mudaram."""
    transform = transform or instrument
    files = _project_files(src)
    changed = 0
    for rel in files:
        with open(os.path.join(src, rel), "rb") as fh:
            data = fh.read()
        if rel.endswith(".rs"):
            try:
                data = transform(data.decode("utf-8")).encode("utf-8")
            except UnicodeDecodeError:
                pass
        target = os.path.join(dst, rel)
        try:
            with open(target, "rb") as fh:
                if fh.read() == data:
                    continue
        except OSError:
            pass
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(target, "wb") as fh:
            fh.write(data)
        changed += 1
    # o que saiu do projeto sai do espelho
    wanted = set(files)
    for dirpath, dirnames, filenames in os.walk(dst, topdown=False):
        dirnames[:] = [d for d in dirnames if d not in SKIP_DIRS]
        rel_dir = os.path.relpath(dirpath, dst)
        if rel_dir.split(os.sep)[0] in SKIP_DIRS:
            continue
        for name in filenames:
            rel = os.path.normpath(os.path.join(rel_dir, name))
            if rel not in wanted and rel not in KEEP_IN_MIRROR:
                os.remove(os.path.join(dirpath, name))
                changed += 1
        if dirpath != dst and not os.listdir(dirpath):
            os.rmdir(dirpath)
    return changed


def main():
    args = sys.argv[1:]
    tree = "--tree" in args
    transform = repr_c if "--repr-c" in args else instrument
    paths = [a for a in args if a not in ("--tree", "--repr-c")]
    if len(paths) != 2:
        print("uso: instrument.py [--tree] [--repr-c] entrada saida", file=sys.stderr)
        sys.exit(2)
    if tree:
        try:
            mirror_tree(paths[0], paths[1], transform)
        except TooBig:
            print("projeto grande demais para espelhar", file=sys.stderr)
            sys.exit(3)
        return
    with open(paths[0], encoding="utf-8") as fh:
        src = fh.read()
    with open(paths[1], "w", encoding="utf-8") as fh:
        fh.write(transform(src))


if __name__ == "__main__":
    main()
