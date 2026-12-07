"""Layout genérico de um valor: quais bytes são dados, tag, nicho, padding ou sem uso.

Funciona para qualquer tipo, sem nada específico de nenhum: tudo vem das
informações de depuração (DWARF) que o compilador gera, lidas pelo GDB.

Resultado de `describe_layout(valor)`:
    segments: lista ordenada por offset, cobrindo todos os bytes do valor
        {"path": "V4.__0", "offset": 8, "size": 1, "role": "data", "type": "u8"}
        role: data | tag | niche | padding | unused
        pointer: true quando o campo é um ponteiro (o valor muda a cada execução)
    enums: um item por enum encontrado (o próprio valor ou campos dele)
        {"path": "", "type": "IpAddr", "active": "V4",
         "variants": {"V4": [["__0", 8, 1], ...], "V6": [...]},
         "kind": "niche" | "tag" | "unknown",
         "discriminant": {"offset": 0, "size": 8},
         "niche_in": "V6.__0.vec.buf.inner.cap"}      (só quando kind == "niche")

Como os enums são resolvidos (ver docs/PLANEJAMENTO.md, fase 1):
    - o tipo declarado (o do símbolo, ainda não resolvido) traz todas as
      variantes como campos, com seus offsets, e um campo artificial que é o
      discriminante;
    - o valor lido já vem resolvido para a variante ativa;
    - se o discriminante cai dentro de um campo de alguma variante, é nicho
      naquele campo; se não cai em nenhum, é uma tag separada.

Por isso o percurso carrega dois tipos: o do valor (resolvido) e o declarado.
"""

import gdb

MAX_DEPTH = 12
MAX_ARRAY_ELEMS = 64

_variant_cache = {}


def describe_layout(value, declared_type=None):
    """`declared_type`: o tipo do símbolo (sym.type). Sem ele, enums ficam como "unknown"."""
    segments = []
    enums = []
    enum_ranges = []
    decl = declared_type if declared_type is not None else value.type
    _walk(value, decl, 0, [], segments, enums, enum_ranges, 0)
    size = value.type.strip_typedefs().sizeof
    segments = _fill_gaps(segments, size, enum_ranges)
    return {"segments": segments, "enums": enums}


def _join(path):
    return ".".join(path)


def _is_rust_enum(t):
    return t.code in (gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_UNION) and any(f.artificial for f in t.fields())


def _walk(val, decl, base, path, segments, enums, enum_ranges, depth):
    t = val.type.strip_typedefs()
    decl = decl.strip_typedefs()
    if t.sizeof == 0:
        return
    if depth > MAX_DEPTH:
        _leaf(t, base, path, segments, role="data")
        return

    if _is_rust_enum(t) or _is_rust_enum(decl):
        _walk_enum(val, t, decl, base, path, segments, enums, enum_ranges, depth)
    elif t.code == gdb.TYPE_CODE_STRUCT:
        decl_fields = {str(f.name): f.type for f in decl.fields()} if decl.code == gdb.TYPE_CODE_STRUCT else {}
        for f in t.fields():
            if not hasattr(f, "bitpos") or f.bitpos is None or f.type.sizeof == 0:
                continue
            name = str(f.name)
            _walk(val[f], decl_fields.get(name, f.type), base + f.bitpos // 8, path + [name],
                  segments, enums, enum_ranges, depth + 1)
    elif t.code == gdb.TYPE_CODE_ARRAY:
        elem = t.target().strip_typedefs()
        n = t.sizeof // elem.sizeof if elem.sizeof else 0
        if 0 < n <= MAX_ARRAY_ELEMS:
            for i in range(n):
                _walk(val[i], t.target(), base + i * elem.sizeof, path + [f"[{i}]"],
                      segments, enums, enum_ranges, depth + 1)
        else:
            _leaf(t, base, path, segments, role="data")
    elif t.code == gdb.TYPE_CODE_ENUM:
        # enum sem dados (enum Cor { Vermelho, Verde }): o valor inteiro é a tag
        _leaf(t, base, path, segments, role="tag")
        enums.append({"path": _join(path), "type": str(t), "active": str(val).split("::")[-1],
                      "variants": {f.name.split("::")[-1]: [] for f in t.fields()},
                      "kind": "tag", "discriminant": {"offset": base, "size": t.sizeof}})
    else:
        _leaf(t, base, path, segments, role="data")


def _leaf(t, base, path, segments, role):
    seg = {"path": _join(path), "offset": base, "size": t.sizeof, "role": role, "type": str(t)}
    if t.code == gdb.TYPE_CODE_PTR:
        seg["pointer"] = True
    segments.append(seg)


def _walk_enum(val, t, decl, base, path, segments, enums, enum_ranges, depth):
    enum_ranges.append((base, base + t.sizeof))
    discr = next(f for f in t.fields() if f.artificial)
    d_off, d_size = discr.bitpos // 8, discr.type.sizeof
    active = next((f for f in t.fields() if not f.artificial), None)
    active_name = str(active.name) if active is not None else None

    info = {"path": _join(path), "type": str(t), "active": active_name,
            "discriminant": {"offset": base + d_off, "size": d_size}}
    variants = _variant_fields(decl)
    if variants is None:
        info["kind"] = "unknown"
        holder = None
    else:
        info["variants"] = {name: [list(f) for f in fields] for name, fields in variants.items()}
        holder = _niche_holder(variants, d_off, d_off + d_size)
        if holder is None:
            info["kind"] = "tag"
        else:
            info["kind"] = "niche"
            info["niche_in"] = _join(path + [holder[0], holder[1]])
    enums.append(info)

    if active is not None and active.type.sizeof > 0:
        decl_variant = next((f.type for f in decl.fields() if not f.artificial and str(f.name) == active_name),
                            active.type)
        _walk(val[active], decl_variant, base + active.bitpos // 8, path + [active_name],
              segments, enums, enum_ranges, depth + 1)

    # Os bytes do discriminante só viram um segmento próprio quando a variante
    # ativa não os cobre: tag separada, ou nicho visto de outra variante.
    if info["kind"] == "tag":
        segments.append({"path": _join(path + ["<tag>"]), "offset": base + d_off, "size": d_size,
                         "role": "tag", "type": str(discr.type)})
    elif info["kind"] == "niche" and holder[0] != active_name:
        segments.append({"path": _join(path + ["<nicho>"]), "offset": base + d_off, "size": d_size,
                         "role": "niche", "type": str(discr.type)})


def _variant_fields(decl):
    """{variante: [(campo, offset, tamanho), ...]} a partir do tipo declarado; None se não der.

    No tipo declarado de um enum, cada variante é um campo (uma struct com os
    dados dela) e o discriminante é o campo artificial.
    """
    if not _is_rust_enum(decl):
        return None
    key = str(decl)
    if key in _variant_cache:
        return _variant_cache[key]
    result = {}
    for f in decl.fields():
        if f.artificial:
            continue
        vt = f.type.strip_typedefs()
        base = f.bitpos // 8 if getattr(f, "bitpos", None) is not None else 0
        result[str(f.name)] = _flatten_type(vt, base, []) if vt.code == gdb.TYPE_CODE_STRUCT else []
    if len(result) < 2:
        result = None  # só a variante ativa: não é o tipo declarado
    _variant_cache[key] = result
    return result


def _flatten_type(t, base, path, depth=0):
    out = []
    for f in t.fields():
        if f.artificial or not hasattr(f, "bitpos") or f.bitpos is None or f.type.sizeof == 0:
            continue
        ft = f.type.strip_typedefs()
        off = base + f.bitpos // 8
        sub = path + [str(f.name)]
        if ft.code == gdb.TYPE_CODE_STRUCT and depth < MAX_DEPTH and not _is_rust_enum(ft):
            inner = _flatten_type(ft, off, sub, depth + 1)
            if inner:
                out.extend(inner)
                continue
        out.append((_join(sub), off, ft.sizeof))
    return out


def _niche_holder(variants, d0, d1):
    """Primeiro campo (mais interno) de alguma variante que cobre o discriminante."""
    for vname, fields in variants.items():
        for fname, off, size in fields:
            if off < d1 and d0 < off + size:
                return (vname, fname)
    return None


def _fill_gaps(segments, size, enum_ranges):
    """Ordena os segmentos e marca como padding ou sem uso os bytes que nenhum cobre."""
    covered = [False] * size
    for s in segments:
        for i in range(s["offset"], min(size, s["offset"] + s["size"])):
            covered[i] = True
    gaps = []
    i = 0
    while i < size:
        if covered[i]:
            i += 1
            continue
        j = i
        while j < size and not covered[j]:
            j += 1
        in_enum = any(a <= i and j <= b for a, b in enum_ranges)
        gaps.append({"path": "", "offset": i, "size": j - i, "role": "unused" if in_enum else "padding"})
        i = j
    return sorted(segments + gaps, key=lambda s: (s["offset"], -s["size"]))
