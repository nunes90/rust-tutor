"""Segue ponteiros a partir das variáveis e monta os objetos fora da stack.

Regra geral, para qualquer tipo: todo ponteiro encontrado no valor é seguido.
O endereço é classificado pelos mapeamentos de memória do processo:

    heap    [heap] ou memória anônima (alocações grandes vão por mmap)
    stack   [stack]
    static  dentro do próprio binário (literais como "oi")
    null    endereço 0
    invalid fora de qualquer mapeamento legível (lixo de variável não inicializada)

Só as coleções da biblioteca padrão precisam de uma regra própria, porque o
ponteiro delas não diz quantos elementos existem: o comprimento mora em outro
campo. São elas: Vec, String, VecDeque, as fatias (&[T], &str), que o GDB
representa como `data_ptr` + `length`, e a tabela do HashMap/HashSet
(hashbrown::raw::RawTable), cujo ponteiro aponta para o meio do bloco.

Em buffers com posições vazias (VecDeque, HashMap), só as posições ocupadas
são seguidas: as vazias têm lixo, que poderia parecer um ponteiro válido.

Um ponteiro comum (&T, Box<T>) para dentro de outro objeto, como `&v[1]` ou o
`self` de um método chamado em `v[0]`, não vira um objeto à parte: aponta para o
objeto que o contém, com `offset` e `size` do trecho (ver `HeapStep.finish`).

Cada objeto recebe um id estável ao longo do trace, pela chave
(endereço, tipo do elemento). Assim o frontend consegue acompanhar o mesmo
objeto de um passo para o outro, mesmo que ele cresça.
"""

import gdb

from layout import describe_layout

MAX_OBJECT_BYTES = 4096
MAX_OBJECTS = 200
MAX_DEPTH = 24
MAX_ARRAY_ELEMS = 64


class Registry:
    """Ids dos objetos, compartilhados entre todos os passos do trace."""

    def __init__(self):
        self.ids = {}

    def id_for(self, addr, type_name):
        key = (addr, type_name)
        if key not in self.ids:
            self.ids[key] = f"h{len(self.ids) + 1}"
        return self.ids[key]


class Mappings:
    def __init__(self, binary_path):
        self.regions = []
        try:
            text = gdb.execute("info proc mappings", to_string=True)
        except gdb.error:
            return
        for line in text.splitlines():
            parts = line.split()
            if len(parts) < 5 or not parts[0].startswith("0x"):
                continue
            start, end = int(parts[0], 16), int(parts[1], 16)
            perms = parts[4] if len(parts) >= 5 and not parts[4].startswith("0x") else ""
            objfile = parts[5] if len(parts) >= 6 else ""
            if objfile == "[heap]" or objfile == "":
                kind = "heap"
            elif objfile == "[stack]":
                kind = "stack"
            elif binary_path and objfile == binary_path:
                kind = "static"
            else:
                kind = "other"
            self.regions.append((start, end, perms, kind))

    def classify(self, addr, size=1):
        if addr == 0:
            return "null"
        for start, end, perms, kind in self.regions:
            if start <= addr < end:
                if addr + max(size, 1) > end or "r" not in perms:
                    return "invalid"
                return kind
        return "invalid"


class HeapStep:
    """Os objetos alcançáveis num passo."""

    def __init__(self, registry, mappings):
        self.registry = registry
        self.mappings = mappings
        self.objects = {}
        # Objetos criados só por um ponteiro comum (um único T, sem coleção).
        self.plain = set()

    def follow(self, value, base=0):
        """Segue os ponteiros de `value`; devolve {offset do ponteiro: destino}."""
        pointers = {}
        self._walk(value, base, pointers, 0)
        return pointers

    def object_list(self):
        return [self.objects[k] for k in sorted(self.objects, key=lambda i: int(i[1:]))]

    def finish(self, layouts):
        """Junta ponteiros para dentro de outro objeto ao objeto que os contém.

        `layouts`: os layouts das variáveis do passo. Um objeto criado só por um
        ponteiro comum, cujos bytes ficam inteiros dentro de outro objeto (um
        elemento de um Vec, um campo de um Box), sai da lista; os ponteiros para
        ele passam a apontar para o objeto maior, com `offset` somado. Assim
        `&v[1]` mostra uma seta até o elemento 1 do buffer, e não uma cópia solta.
        """
        spans = {oid: (int(o["addr"], 16), int(o["addr"], 16) + o["size"])
                 for oid, o in self.objects.items()}
        moved = {}
        candidates = sorted((oid for oid in self.plain
                             if oid in self.objects and "collection" not in self.objects[oid]),
                            key=lambda i: int(i[1:]))
        # 1. Logo depois do fim de um buffer (o `end` de um slice::Iter): limite
        # válido, mas os bytes ali não são do objeto, e lidos como um T eles podem
        # até cobrir o bloco seguinte. Vem primeiro para esse objeto fantasma nunca
        # servir de recipiente na etapa 2. Só buffers de coleções contam: dois
        # blocos do heap nunca ficam colados (o malloc põe um cabeçalho entre eles).
        for oid in candidates:
            if self.objects[oid]["kind"] != "heap":
                continue
            start = spans[oid][0]
            best = next((cid for cid in sorted(spans, key=lambda i: int(i[1:]))
                         if cid not in candidates and spans[cid][1] == start
                         and self.objects[cid]["kind"] == "heap"), None)
            if best is not None:
                moved[oid] = (best, start - spans[best][0], 0)
        # 2. Dentro de outro objeto: um elemento de um buffer, um campo de um Box.
        for oid in candidates:
            if oid in moved:
                continue
            obj = self.objects[oid]
            start, end = spans[oid]
            best = None
            for cid, (cstart, cend) in sorted(spans.items(), key=lambda i: int(i[0][1:])):
                if cid == oid or cid in moved or self.objects[cid]["kind"] != obj["kind"]:
                    continue
                if cstart <= start and end <= cend and cend - cstart > end - start:
                    if best is None or cend - cstart > spans[best][1] - spans[best][0]:
                        best = cid  # o maior: o buffer inteiro, não um pedaço dele
            if best is not None:
                moved[oid] = (best, start - spans[best][0], None)
        if not moved:
            return
        for oid in moved:
            del self.objects[oid]
        all_layouts = list(layouts) + [o.get("layout") for o in self.objects.values()]
        for layout in all_layouts:
            for seg in (layout or {}).get("segments", []):
                target = seg.get("points_to")
                if target and target.get("id") in moved:
                    cid, offset, size = moved[target["id"]]
                    target["id"] = cid
                    target["offset"] = offset + target.get("offset", 0)
                    if size is not None:
                        target["size"] = size  # 0: aponta para o fim, não para um valor

    # ------------------------------------------------------------ percurso

    def _walk(self, val, base, pointers, depth):
        if depth > MAX_DEPTH:
            return
        t = val.type.strip_typedefs()
        if t.sizeof == 0:
            return
        if t.code == gdb.TYPE_CODE_PTR:
            self._pointer(val, base, pointers, depth)
        elif t.code == gdb.TYPE_CODE_ARRAY:
            elem = t.target().strip_typedefs()
            n = t.sizeof // elem.sizeof if elem.sizeof else 0
            for i in range(min(n, MAX_ARRAY_ELEMS)):
                self._walk(val[i], base + i * elem.sizeof, pointers, depth + 1)
        elif t.code in (gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_UNION):
            name = t.name or ""
            fields = [f for f in t.fields() if getattr(f, "bitpos", None) is not None]
            names = {str(f.name) for f in fields}
            if any(f.artificial for f in t.fields()):  # enum: só a variante ativa
                for f in fields:
                    if not f.artificial and f.type.sizeof > 0:
                        self._walk(val[f], base + f.bitpos // 8, pointers, depth + 1)
            elif name.startswith("alloc::vec::Vec<"):
                self._vec(val, base, pointers, depth)
            elif name == "alloc::string::String":
                vec_field = next(f for f in fields if str(f.name) == "vec")
                self._vec(val[vec_field], base + vec_field.bitpos // 8, pointers, depth, text=True)
            elif name.startswith("alloc::collections::vec_deque::VecDeque<"):
                self._vec_deque(val, base, pointers, depth)
            elif name.startswith("alloc::collections::binary_heap::BinaryHeap<") and "data" in names:
                # BinaryHeap<T>: um Vec<T> organizado como árvore (os filhos de i
                # ficam em 2i + 1 e 2i + 2)
                data = next(f for f in fields if str(f.name) == "data")
                self._vec(val[data], base + data.bitpos // 8, pointers, depth, owner="BinaryHeap")
            elif name.startswith("hashbrown::raw::RawTable<"):
                self._raw_table(val, base, pointers, depth)
            elif {"data_ptr", "length"} <= names:
                self._slice(val, t, base, pointers, depth)
            elif {"pointer", "vtable"} <= names and "dyn " in str(_field(val, "pointer").type):
                self._dyn(val, base, pointers, depth)
            else:
                for f in fields:
                    if f.type.sizeof > 0:
                        self._walk(val[f], base + f.bitpos // 8, pointers, depth + 1)

    def _pointer(self, ptr, offset, pointers, depth):
        addr = int(ptr)
        target = ptr.type.strip_typedefs().target()
        try:
            size = target.strip_typedefs().sizeof
        except gdb.error:
            size = 0  # tipo sem tamanho conhecido (dyn Trait)
        region = self.mappings.classify(addr, size)
        if region in ("null", "invalid", "other") or size == 0:
            pointers[offset] = {"kind": region if size else "unsized", "addr": hex(addr)}
        elif region == "stack":
            pointers[offset] = {"kind": "stack", "addr": hex(addr)}
        else:
            oid = self._object(addr, target, 1, region, depth)
            if oid is None:
                pointers[offset] = {"kind": "invalid", "addr": hex(addr)}
                return
            self.plain.add(oid)
            # `size`: quanto do objeto o ponteiro enxerga. Se o objeto for um buffer
            # maior (o mesmo endereço também é o início de um Vec), é só um elemento.
            pointers[offset] = {"kind": region, "id": oid, "offset": 0, "size": size}

    def _dyn(self, val, base, pointers, depth):
        """Ponteiro largo de um trait object (`Box<dyn T>`, `&dyn T`): dados + vtable.

        `dyn T` não tem tamanho conhecido, mas o tipo concreto está na vtable:
        [drop_in_place, tamanho, alinhamento, métodos...]. O primeiro parâmetro de um
        método é o `self` com o tipo concreto (`*mut Quadrado`). Com ele, o ponteiro
        de dados é seguido como um ponteiro comum.
        """
        data = _field(val, "pointer")
        vtable = _field(val, "vtable")
        data_off = base + _offset_of(val, "pointer")
        vt_off = base + _offset_of(val, "vtable")
        concrete = self._dyn_concrete(int(vtable))
        if concrete is None:
            pointers[data_off] = {"kind": "unsized", "addr": hex(int(data))}
            return
        pointers[vt_off] = {"kind": "vtable", "addr": hex(int(vtable)), "type": str(concrete)}
        if int(data) == 0:
            pointers[data_off] = {"kind": "null", "addr": "0x0"}
            return
        self._pointer(data.cast(concrete.pointer()), data_off, pointers, depth)

    def _dyn_concrete(self, vtable_addr):
        """Tipo concreto de um trait object, pelos métodos da vtable; None se não achar."""
        if vtable_addr == 0:
            return None
        inferior = gdb.selected_inferior()
        try:
            size = int.from_bytes(bytes(inferior.read_memory(vtable_addr + 8, 8)), "little")
            words = [int.from_bytes(bytes(inferior.read_memory(vtable_addr + 8 * k, 8)), "little")
                     for k in range(3, 8)]
        except gdb.MemoryError:
            return None
        for addr in words:
            if not addr:
                continue
            block = gdb.block_for_pc(addr)
            while block is not None and block.function is None:
                block = block.superblock
            if block is None:
                continue
            fn_type = block.function.type
            if fn_type.code != gdb.TYPE_CODE_FUNC or not fn_type.fields():
                continue
            self_type = fn_type.fields()[0].type.strip_typedefs()
            if self_type.code in (gdb.TYPE_CODE_PTR, gdb.TYPE_CODE_REF):
                target = self_type.target()
                if target.strip_typedefs().sizeof == size:  # confere com o tamanho da vtable
                    return target
        return None

    def _vec(self, vec, base, pointers, depth, text=False, owner=None):
        """Vec<T> (e String, que é um Vec<u8>): ponteiro + len + capacidade.

        `owner`: a coleção que guarda os itens neste Vec (o BinaryHeap), para o
        frontend desenhar o objeto como ela.
        """
        t = vec.type.strip_typedefs()
        elem = gdb.lookup_type("u8") if text else t.template_argument(0)
        length = int(_field(vec, "len"))
        ptr, ptr_off = _first_pointer(vec, 0)
        cap = _first_int(_find(vec, "cap"))
        extra = {"collection": "String" if text else "Vec"}
        if owner:
            extra["owner"] = owner
        self._buffer(ptr, base + ptr_off, elem, length, cap, pointers, depth, extra=extra, text=text)

    def _vec_deque(self, dq, base, pointers, depth):
        """VecDeque<T>: buffer circular; mostra a capacidade inteira e onde a fila começa."""
        elem = dq.type.strip_typedefs().template_argument(0)
        length = int(_field(dq, "len"))
        head = _first_int(_field(dq, "head"))
        ptr, ptr_off = _first_pointer(_field(dq, "buf"), _offset_of(dq, "buf"))
        cap = _first_int(_find(dq, "cap"))
        live = [(head + k) % cap for k in range(length)] if cap else []
        self._buffer(ptr, base + ptr_off, elem, cap if length else 0, cap, pointers, depth,
                     extra={"collection": "VecDeque", "head": head, "len": length}, live=live)

    def _raw_table(self, table, base, pointers, depth):
        """Tabela do HashMap/HashSet (hashbrown).

        O bloco alocado tem as posições (buckets) e, logo depois, um byte de
        controle por posição. O ponteiro `ctrl` aponta para o primeiro byte de
        controle, então a posição i fica em ctrl - (i + 1) * tamanho. Byte de
        controle com o bit mais alto apagado = posição ocupada.

        O objeto criado cobre só as posições (do endereço mais baixo para o
        mais alto); `occupied` lista os índices ocupados nessa ordem.
        """
        elem = table.type.strip_typedefs().template_argument(0).strip_typedefs()
        inner = _field(table, "table")
        inner_off = _offset_of(table, "table")
        items = int(_field(inner, "items"))
        buckets = int(_field(inner, "bucket_mask")) + 1
        ctrl, ctrl_off = _first_pointer(_field(inner, "ctrl"), inner_off + _offset_of(inner, "ctrl"))
        ptr_offset = base + ctrl_off
        if ctrl is None:
            return
        if items == 0:
            pointers[ptr_offset] = {"kind": "empty", "capacity": buckets}
            return
        ctrl_addr = int(ctrl)
        start = ctrl_addr - buckets * elem.sizeof
        if self.mappings.classify(start, buckets * (elem.sizeof + 1)) != "heap":
            pointers[ptr_offset] = {"kind": "invalid", "addr": hex(ctrl_addr)}
            return
        try:
            control = bytes(gdb.selected_inferior().read_memory(ctrl_addr, buckets))
        except gdb.MemoryError:
            pointers[ptr_offset] = {"kind": "invalid", "addr": hex(ctrl_addr)}
            return
        # posição i (contada a partir de ctrl) fica no índice buckets - 1 - i do bloco
        occupied = sorted(buckets - 1 - i for i, c in enumerate(control) if c & 0x80 == 0)
        oid = self._object(start, elem, buckets, "heap", depth,
                           info={"collection": "HashMap", "len": items, "buckets": buckets,
                                 "occupied": occupied},
                           live=occupied)
        pointers[ptr_offset] = {"kind": "heap", "id": oid, "offset": buckets * elem.sizeof} if oid \
            else {"kind": "invalid", "addr": hex(ctrl_addr)}

    def _slice(self, val, t, base, pointers, depth):
        """&[T], &str, Box<[T]>: data_ptr + length."""
        data = next(f for f in t.fields() if str(f.name) == "data_ptr")
        ptr = val[data]
        length = int(_field(val, "length"))
        elem = ptr.type.strip_typedefs().target()
        is_str = (t.name or "").endswith("str")
        self._buffer(ptr, base + data.bitpos // 8, elem, length, None, pointers, depth,
                     extra={"collection": "str" if is_str else "slice"}, text=is_str)

    def _buffer(self, ptr, ptr_offset, elem, count, cap, pointers, depth, extra, text=False, live=None):
        if ptr is None:
            return
        addr = int(ptr)
        if count == 0:
            pointers[ptr_offset] = {"kind": "empty", "capacity": cap}
            return
        if cap is not None and count > cap:
            pointers[ptr_offset] = {"kind": "invalid", "addr": hex(addr)}  # lixo: len > capacidade
            return
        elem = elem.strip_typedefs()
        region = self.mappings.classify(addr, elem.sizeof * count)
        if region not in ("heap", "static", "stack"):
            pointers[ptr_offset] = {"kind": region, "addr": hex(addr)}
            return
        if region == "stack":
            pointers[ptr_offset] = {"kind": "stack", "addr": hex(addr)}
            return
        info = dict(extra)
        info["len"] = info.get("len", count)
        if cap is not None:
            info["capacity"] = cap
        oid = self._object(addr, elem, count, region, depth, info, text, live)
        pointers[ptr_offset] = {"kind": region, "id": oid} if oid else {"kind": "invalid", "addr": hex(addr)}

    def _object(self, addr, elem, count, region, depth, info=None, text=False, live=None):
        """Cria (ou reaproveita) o objeto em `addr` com `count` elementos do tipo `elem`."""
        elem = elem.strip_typedefs()
        oid = self.registry.id_for(addr, str(elem))
        if oid in self.objects:
            existing = self.objects[oid]
            # Uma fatia (&v[..]) pode ter sido visitada antes do Vec dono do buffer.
            # A visão do dono traz mais informação (capacidade), então ela vence.
            owner_kinds = ("Vec", "String", "VecDeque")
            if not (info and info.get("collection") in owner_kinds
                    and existing.get("collection") not in owner_kinds):
                return oid
            del self.objects[oid]
        if len(self.objects) >= MAX_OBJECTS:
            return None
        truncated = False
        if elem.sizeof * count > MAX_OBJECT_BYTES:
            count = max(1, MAX_OBJECT_BYTES // max(elem.sizeof, 1))
            truncated = True
        obj_type = elem if count == 1 and not info else elem.array(count - 1)
        try:
            value = gdb.Value(addr).cast(obj_type.pointer()).dereference()
            raw = bytes(gdb.selected_inferior().read_memory(addr, obj_type.sizeof))
        except (gdb.error, gdb.MemoryError):
            return None
        obj = {"id": oid, "kind": region, "addr": hex(addr), "type": str(obj_type),
               "size": obj_type.sizeof, "bytes": raw.hex(" ")}
        if info:
            obj.update(info)
        if truncated:
            obj["truncated"] = True
        if text:
            obj["text"] = raw.decode("utf-8", errors="replace")
        self.objects[oid] = obj  # antes de seguir os ponteiros internos: evita laços
        try:
            obj["layout"] = describe_layout(value, obj_type)
        except (gdb.error, gdb.MemoryError, RuntimeError, StopIteration) as exc:
            obj["layout_error"] = str(exc)
            return oid
        if live is not None:
            mark_free_slots(obj["layout"], elem.sizeof, set(live))
        inner = {}
        if live is None:
            self._walk(value, 0, inner, depth + 1)
        else:
            for i in live:
                if i < count:
                    self._walk(value[i], i * elem.sizeof, inner, depth + 1)
        attach_pointers(obj["layout"], inner)
        return oid


def mark_free_slots(layout, elem_size, live):
    """Em buffers com posições vazias, os bytes das posições livres viram `unused`.

    Essas posições nunca foram escritas (ou foram liberadas) e têm lixo, que muda
    de uma máquina para outra. O caminho do segmento é mantido.
    """
    if not elem_size:
        return
    for seg in layout.get("segments", []):
        if seg["offset"] // elem_size not in live:
            seg["role"] = "unused"
            seg.pop("pointer", None)


def attach_pointers(layout, pointers):
    """Coloca `points_to` nos segmentos de ponteiro do layout, casando pelo offset."""
    if not layout or not pointers:
        return
    for seg in layout.get("segments", []):
        target = pointers.get(seg["offset"])
        if target is not None and seg.get("pointer"):
            seg["points_to"] = target


# ---------------------------------------------------------------- auxiliares

def _fields(val):
    t = val.type.strip_typedefs()
    if t.code not in (gdb.TYPE_CODE_STRUCT, gdb.TYPE_CODE_UNION):
        return []
    return [f for f in t.fields() if getattr(f, "bitpos", None) is not None]


def _field(val, name):
    for f in _fields(val):
        if str(f.name) == name:
            return val[f]
    raise gdb.error(f"campo {name} não encontrado em {val.type}")


def _offset_of(val, name):
    for f in _fields(val):
        if str(f.name) == name:
            return f.bitpos // 8
    return 0


def _find(val, name, depth=0):
    """Primeiro campo com esse nome, procurando em profundidade."""
    if depth > MAX_DEPTH:
        return None
    for f in _fields(val):
        if str(f.name) == name:
            return val[f]
    for f in _fields(val):
        found = _find(val[f], name, depth + 1)
        if found is not None:
            return found
    return None


def _first_pointer(val, base, depth=0):
    """(ponteiro, offset) do primeiro ponteiro dentro de `val`."""
    t = val.type.strip_typedefs()
    if t.code == gdb.TYPE_CODE_PTR:
        return val, base
    if depth > MAX_DEPTH:
        return None, base
    for f in _fields(val):
        ptr, off = _first_pointer(val[f], base + f.bitpos // 8, depth + 1)
        if ptr is not None:
            return ptr, off
    return None, base


def _first_int(val, depth=0):
    """Primeiro inteiro dentro de `val` (capacidade e índices vêm embrulhados em structs)."""
    if val is None or depth > MAX_DEPTH:
        return None
    t = val.type.strip_typedefs()
    if t.code == gdb.TYPE_CODE_INT:
        return int(val)
    for f in _fields(val):
        found = _first_int(val[f], depth + 1)
        if found is not None:
            return found
    return None
