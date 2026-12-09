"""Texto curto e legível de um valor Rust lido pelo GDB (para os valores de retorno).

O texto cru do GDB mostra as entranhas da biblioteca padrão (`String {vec: Vec
{buf: RawVec {...`). Aqui `String` vira `"texto"`, `Vec` vira `[1, 2, 3]`,
enums viram `Some(4)` e structs, `Ponto { x: 1, y: 2 }`, como o `{:?}` do Rust.
"""

import gdb

MAX_ITEMS = 8
MAX_CHARS = 160
MAX_DEPTH = 9


def short_type(name):
    """`alloc::vec::Vec<i32, alloc::alloc::Global>` → `Vec`; `ex_19::Ponto` → `Ponto`."""
    base = name.split("<", 1)[0]
    return base.rsplit("::", 1)[-1]


def _is_rust_enum(t):
    return t.code in (gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_UNION) and any(f.artificial for f in t.fields())


def _first_pointer(val, depth=0):
    """O primeiro ponteiro dentro de uma struct (o buffer de um Vec)."""
    t = val.type.strip_typedefs()
    if t.code == gdb.TYPE_CODE_PTR:
        return val
    if t.code != gdb.TYPE_CODE_STRUCT or depth > 8:
        return None
    for f in t.fields():
        if f.artificial or not hasattr(f, "bitpos"):
            continue
        found = _first_pointer(val[f], depth + 1)
        if found is not None:
            return found
    return None


def _elements(ptr, elem_type, length, depth):
    items = []
    p = ptr.cast(elem_type.pointer())
    for i in range(min(length, MAX_ITEMS)):
        items.append(pretty((p + i).dereference(), depth + 1))
    if length > MAX_ITEMS:
        items.append(f"… +{length - MAX_ITEMS}")
    return items


def _read_utf8(ptr, length):
    data = bytes(gdb.selected_inferior().read_memory(int(ptr), min(length, 200)))
    text = data.decode("utf-8", errors="replace")
    return '"' + text.replace("\\", "\\\\").replace('"', '\\"').replace("\n", "\\n") + '"' + ("…" if length > 200 else "")


def pretty(val, depth=0):
    if depth > MAX_DEPTH:
        return "…"
    t = val.type.strip_typedefs()
    name = t.name or str(t)
    if t.code == gdb.TYPE_CODE_STRUCT and name == "alloc::string::String":
        vec = val["vec"]
        return _read_utf8(_first_pointer(vec), int(vec["len"]))
    if t.code == gdb.TYPE_CODE_STRUCT and name.startswith("alloc::vec::Vec<"):
        ptr = _first_pointer(val)
        items = _elements(ptr, t.template_argument(0), int(val["len"]), depth)
        return "[" + ", ".join(items) + "]"
    if t.code == gdb.TYPE_CODE_STRUCT and name == "&str":
        return str(val)
    fields = [f.name for f in t.fields()] if t.code == gdb.TYPE_CODE_STRUCT else []
    if t.code == gdb.TYPE_CODE_STRUCT and "data_ptr" in fields and "length" in fields:
        target = val["data_ptr"].type.strip_typedefs().target()
        items = _elements(val["data_ptr"], target, int(val["length"]), depth)
        return "[" + ", ".join(items) + "]"
    if t.code == gdb.TYPE_CODE_STRUCT and name.startswith("alloc::boxed::Box<"):
        ptr = _first_pointer(val)
        return pretty(ptr.cast(t.template_argument(0).pointer()).dereference(), depth + 1)
    if _is_rust_enum(t):
        active = _active_variant(val, t, name)
        if active is None:
            return short_type(name)
        variant = str(active.name)
        inner = val[active]
        it = inner.type.strip_typedefs()
        payload = [f for f in it.fields() if not f.artificial] if it.code == gdb.TYPE_CODE_STRUCT else []
        if not payload:
            return variant
        return variant + _struct_body(inner, payload, depth)
    if t.code == gdb.TYPE_CODE_STRUCT:
        own = [f for f in t.fields() if not f.artificial]
        label = short_type(name) if not name.startswith("(") else ""
        return label + _struct_body(val, own, depth)
    if t.code == gdb.TYPE_CODE_FLT:
        number = float(val)
        return repr(number)
    if t.code == gdb.TYPE_CODE_PTR:
        target = t.target().strip_typedefs()
        if target.code in (gdb.TYPE_CODE_INT, gdb.TYPE_CODE_FLT, gdb.TYPE_CODE_BOOL, gdb.TYPE_CODE_STRUCT):
            # O GDB mostra o Box<T> como `*mut T` (sem nome); o {:?} do Rust mostra só
            # o conteúdo. Referências têm o tipo `&T`.
            prefix = "&" if str(val.type).startswith("&") else ""
            try:
                return prefix + pretty(val.dereference(), depth + 1)
            except gdb.MemoryError:
                return str(val)
    if t.code == gdb.TYPE_CODE_CHAR:
        # o GDB escreve um char do Rust como "46 '.'"; o {:?} é só '.'
        text = str(val)
        quote = text.find("'")
        return text[quote:] if quote >= 0 else text
    if t.code == gdb.TYPE_CODE_ENUM:
        return str(val).rsplit("::", 1)[-1]
    return str(val)


def _active_variant(val, t, name):
    """A variante ativa de um enum.

    Lido de uma variável, o valor já vem com o tipo da variante ativa (um campo
    só). Um valor de retorno vem com o tipo declarado, que tem todas as
    variantes como campos; aí a ativa sai do texto do GDB (`Option<i32>::Some(0)`).
    """
    variants = [f for f in t.fields() if not f.artificial]
    if len(variants) <= 1:
        return variants[0] if variants else None
    text = str(val)
    if text.startswith(name + "::"):
        rest = text[len(name) + 2:]
        ident = ""
        for ch in rest:
            if ch.isalnum() or ch == "_":
                ident += ch
            else:
                break
        for f in variants:
            if str(f.name) == ident:
                return f
    return None


def _struct_body(val, fields, depth):
    if all(str(f.name).startswith("__") for f in fields):
        parts = [pretty(val[f], depth + 1) for f in fields]
        return "(" + ", ".join(parts) + ")"
    parts = [f"{f.name}: {pretty(val[f], depth + 1)}" for f in fields]
    return " { " + ", ".join(parts) + " }"


def describe(val):
    """Texto do valor, cortado em MAX_CHARS; o texto do GDB se algo falhar."""
    try:
        text = pretty(val)
    except (gdb.error, gdb.MemoryError, RuntimeError, ValueError, TypeError, AttributeError):
        text = str(val)
    if len(text) > MAX_CHARS:
        text = text[:MAX_CHARS] + "…"
    return text
