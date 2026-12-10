"""Layout dos tipos do programa (structs e enums), sem precisar de um valor.

Tudo vem das informações de depuração (DWARF) do binário, lidas pelo GDB: o
tamanho e o alinhamento de cada tipo, os campos na ordem em que foram
declarados (com o offset de cada um: a ordem na memória sai daí), as variantes
de um enum e onde fica o discriminante (uma tag separada ou um nicho dentro de
um campo de outra variante).

O valor da tag de cada variante não está na API do GDB; ele é descoberto
montando valores do tipo a partir de bytes (a tag com cada valor candidato, o
resto zerado) e vendo qual variante o GDB resolve.

Resultado de `describe_types(crate)`: uma lista, um item por tipo
    {"name": "Ponto", "kind": "struct", "size": 8, "align": 4,
     "fields": [{"name": "a", "offset": 6, "size": 1, "align": 1, "type": "u8"}, ...]}
    {"name": "IpAddr", "kind": "enum", "size": 24, "align": 8,
     "discriminant": {"offset": 0, "size": 8, "kind": "niche", "niche_in": "V6.0.vec.buf.inner.cap"},
     "variants": [{"name": "V4", "value": "0xffffffffffffffff", "fields": [...]}, ...]}
    {"name": "Cor", "kind": "c_enum", "size": 1, "align": 1,
     "discriminant": {"offset": 0, "size": 1, "kind": "tag"},
     "variants": [{"name": "Vermelho", "value": "0", "fields": []}, ...]}

Também roda sozinho, sem executar o programa (para o binário com #[repr(C)]):
    RT_CRATE=main RT_OUT=tipos.json gdb -batch -nx -x tracer/type_layout.py binario
"""

import json
import os
import re
import sys

import gdb

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from layout import _flatten_type, _is_rust_enum, _niche_holder  # noqa: E402

MAX_TYPES = 60
# Quantos valores tentar por variante ao procurar a tag de cada uma.
PROBE_EXTRA = 4


def describe_types(crate):
    out = []
    for name in _type_names(crate):
        try:
            t = gdb.lookup_type(name).strip_typedefs()
        except (gdb.error, RuntimeError):
            continue
        try:
            info = describe_type(t)
        except (gdb.error, RuntimeError, ValueError):
            continue
        if info is not None:
            info["name"] = name[len(crate) + 2:]
            out.append(info)
        if len(out) >= MAX_TYPES:
            break
    return out


def _type_names(crate):
    """Os tipos do crate em `info types`, sem módulos, blocos impl, closures e variantes."""
    try:
        text = gdb.execute(f"info types ^{re.escape(crate)}::", to_string=True)
    except gdb.error:
        return []
    names = []
    for line in text.splitlines():
        line = line.strip()
        m = re.match(r"^(?:\d+:\s*)?(?:(?:struct|enum|union|type)\s+)?(" + re.escape(crate) + r"::\S.*?);?$", line)
        if not m:
            continue
        name = m.group(1)
        if "{" in name or name in names:  # {impl#0}, {closure_env#0}; repetidos por unidade
            continue
        names.append(name)
    # uma variante (Forma::Circulo) aparece como tipo próprio: fica de fora
    enums = set()
    for name in names:
        try:
            t = gdb.lookup_type(name).strip_typedefs()
        except (gdb.error, RuntimeError):
            continue
        if _is_rust_enum(t):
            enums.add(name)
    return [n for n in names if not any(n.startswith(e + "::") for e in enums)]


def describe_type(t):
    size = t.sizeof
    align = _align(t)
    if t.code == gdb.TYPE_CODE_ENUM:
        return {
            "kind": "c_enum", "size": size, "align": align,
            "discriminant": {"offset": 0, "size": size, "kind": "tag"},
            "variants": [{"name": str(f.name).split("::")[-1], "value": str(f.enumval), "fields": []}
                         for f in t.fields()],
        }
    if _is_rust_enum(t):
        return _describe_enum(t, size, align)
    if t.code == gdb.TYPE_CODE_STRUCT:
        return {"kind": "struct", "size": size, "align": align, "fields": _fields(t, 0)}
    return None


def _fields(t, base):
    out = []
    for f in t.fields():
        if f.artificial or getattr(f, "bitpos", None) is None:
            continue
        ft = f.type.strip_typedefs()
        out.append({
            "name": _field_name(f.name),
            "offset": base + f.bitpos // 8,
            "size": ft.sizeof,
            "align": _align(ft),
            "type": str(f.type),
        })
    return out


def _field_name(name):
    name = str(name)
    return name[2:] if re.fullmatch(r"__\d+", name) else name


def _align(t):
    try:
        return int(t.alignof)
    except (AttributeError, gdb.error, RuntimeError):
        return None


def _describe_enum(t, size, align):
    discr = next(f for f in t.fields() if f.artificial)
    d_off, d_size = discr.bitpos // 8, discr.type.sizeof
    variants = []
    flat = {}
    for f in t.fields():
        if f.artificial:
            continue
        vt = f.type.strip_typedefs()
        base = f.bitpos // 8 if getattr(f, "bitpos", None) is not None else 0
        name = str(f.name)
        is_struct = vt.code == gdb.TYPE_CODE_STRUCT
        variants.append({"name": name, "value": None, "fields": _fields(vt, base) if is_struct else []})
        flat[name] = _flatten_type(vt, base, []) if is_struct else []
    holder = _niche_holder(flat, d_off, d_off + d_size)
    discriminant = {"offset": d_off, "size": d_size, "kind": "tag" if holder is None else "niche"}
    if holder is not None:
        discriminant["niche_in"] = ".".join(_field_name(p) for p in [holder[0]] + holder[1].split("."))
        discriminant["dataful"] = holder[0]
    _probe_values(t, d_off, d_size, variants, discriminant)
    return {"kind": "enum", "size": size, "align": align, "discriminant": discriminant, "variants": variants}


def _probe_values(t, d_off, d_size, variants, discriminant):
    """O valor do discriminante de cada variante, montando valores a partir de bytes."""
    n = len(variants)
    bits = 8 * d_size
    top = (1 << bits) - 1
    candidates = list(range(0, n + PROBE_EXTRA))
    if bits > 8:
        half = 1 << (bits - 1)
        candidates += [half + i for i in range(n + PROBE_EXTRA)]
    candidates += [top - i for i in range(n + PROBE_EXTRA)]
    by_name = {v["name"]: v for v in variants}
    seen = {}
    for value in candidates:
        if value < 0 or value > top:
            continue
        raw = bytearray(t.sizeof)
        raw[d_off:d_off + d_size] = value.to_bytes(d_size, "little")
        name = _resolve(t, bytes(raw))
        if name is None or name not in by_name:
            continue
        seen.setdefault(name, []).append(value)
    dataful = discriminant.get("dataful")
    for name, values in seen.items():
        if name == dataful:
            # no nicho, a variante com os dados vale para qualquer valor fora
            # dos usados pelas outras: não tem um valor próprio
            continue
        v = values[0]
        by_name[name]["value"] = str(v) if d_size <= 2 or v < 1 << 16 else hex(v)


def _resolve(t, raw):
    try:
        val = gdb.Value(raw, t)
        rt = val.type.strip_typedefs()
        active = [f for f in rt.fields() if not f.artificial]
        if len(active) == 1:
            return str(active[0].name)
        # o tipo não foi resolvido para uma variante: tenta pelo texto
        text = str(val)
    except (gdb.error, RuntimeError, ValueError, TypeError):
        return None
    m = re.match(r"^[\w:<>, ]*::(\w+)", text)
    return m.group(1) if m else None


if __name__ == "__main__" and os.environ.get("RT_OUT") and not os.environ.get("RT_SOURCE"):
    gdb.execute("set pagination off")
    crate = os.environ["RT_CRATE"]
    with open(os.environ["RT_OUT"], "w", encoding="utf-8") as fh:
        json.dump({"types": describe_types(crate)}, fh, ensure_ascii=False, indent=1)
