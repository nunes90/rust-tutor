//! Estimativa de complexidade (`POST /api/complexity`).
//!
//! Lê o código com o `syn` (a árvore sintática de verdade, não expressões
//! regulares) e estima, para cada função, o tempo e o espaço em notação O.
//! Não executa nada: são heurísticas sobre a estrutura do código.
//!
//! - **Laços**: `for` sobre uma faixa ou coleção repete n vezes (uma faixa de
//!   constantes, como `0..10`, conta como O(1)); `while`/`loop` que dividem ou
//!   dobram uma variável a cada volta repetem log n vezes; os outros, n vezes.
//!   Laços aninhados multiplicam.
//! - **Chamadas da biblioteca padrão**: `sort` custa n log n, `binary_search`
//!   log n, `contains` n numa `Vec` e 1 num `HashSet`, e assim por diante. O
//!   tipo da coleção vem das declarações (`let v: Vec<_>`, `HashMap::new()`,
//!   parâmetros, campos de structs).
//! - **Iteradores**: uma cadeia como `v.iter().map(..).sum()` percorre os n
//!   elementos uma vez, e o corpo das closures conta em cada elemento.
//! - **Funções do próprio código**: o custo de quem é chamado entra no de
//!   quem chama.
//! - **Recursão**: conta quantas chamadas a si mesma cada execução faz (num
//!   caminho: `if`/`match` pegam o maior ramo) e como o argumento encolhe
//!   (`n - 1` ou `n / 2`). Com isso: uma chamada com `n - 1` é n; duas é 2ⁿ;
//!   chamadas com `n / 2` seguem o teorema mestre; com `n - 1` dentro de um
//!   laço, n!.
//! - **Espaço**: coleções criadas com tamanho n (`vec![0; n]`, `collect`,
//!   `clone`), crescimento dentro de laços (`push` em n voltas) e a pilha da
//!   recursão.
//!
//! Cada conclusão vem com a linha que a justifica.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use proc_macro2::Span;
use serde::Serialize;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::Visit;
use syn::{
    BinOp, Block, Expr, ExprMethodCall, FnArg, ImplItem, Item, Lit, Pat, Stmt, Token, Type, UnOp,
};

// ------------------------------------------------------------------ custo

/// Um custo em notação O: `n^poly · log^log n`, vezes `base^n` ou `n!`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    pub fact: bool,
    /// Base da exponencial (`2` em 2ⁿ); 0 quando não há.
    pub exp: u32,
    pub poly: u32,
    pub log: u32,
}

impl Default for Cost {
    fn default() -> Self {
        Cost::ONE
    }
}

impl Cost {
    pub const ONE: Cost = Cost {
        fact: false,
        exp: 0,
        poly: 0,
        log: 0,
    };
    pub const LOG: Cost = Cost {
        log: 1,
        ..Cost::ONE
    };
    pub const N: Cost = Cost {
        poly: 1,
        ..Cost::ONE
    };
    pub const NLOGN: Cost = Cost {
        poly: 1,
        log: 1,
        ..Cost::ONE
    };

    fn key(self) -> (bool, u32, u32, u32) {
        (self.fact, self.exp, self.poly, self.log)
    }

    /// O maior dos dois (o que domina numa sequência).
    pub fn max(self, other: Cost) -> Cost {
        if other.key() > self.key() {
            other
        } else {
            self
        }
    }

    /// O produto (um custo repetido dentro de outro).
    pub fn times(self, other: Cost) -> Cost {
        Cost {
            fact: self.fact || other.fact,
            exp: self.exp.max(other.exp),
            poly: self.poly + other.poly,
            log: self.log + other.log,
        }
    }

    pub fn is_one(self) -> bool {
        self == Cost::ONE
    }

    /// `O(n² log n)`, `O(2ⁿ)`, `O(1)`.
    pub fn label(self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let mut poly = String::new();
        if self.poly > 0 {
            poly.push('n');
            if self.poly > 1 {
                poly.push_str(&superscript(self.poly));
            }
        }
        if self.log > 0 {
            let log = if self.log > 1 {
                format!("log{} n", superscript(self.log))
            } else {
                "log n".to_string()
            };
            if poly.is_empty() {
                poly = log;
            } else {
                poly = format!("{poly} {log}");
            }
        }
        if !poly.is_empty() {
            parts.push(poly);
        }
        if self.fact {
            parts.push("n!".into());
        } else if self.exp > 0 {
            parts.push(format!("{}ⁿ", self.exp));
        }
        if parts.is_empty() {
            "O(1)".into()
        } else {
            format!("O({})", parts.join(" · "))
        }
    }

    /// A classe mais próxima da ferramenta Big-O (para a cor).
    pub fn class(self) -> &'static str {
        if self.fact {
            "fact"
        } else if self.exp > 0 {
            "2n"
        } else if self.poly >= 3 {
            "n3"
        } else if self.poly == 2 {
            "n2"
        } else if self.poly == 1 && self.log > 0 {
            "nlogn"
        } else if self.poly == 1 {
            "n"
        } else if self.log > 0 {
            "log"
        } else {
            "1"
        }
    }
}

fn superscript(n: u32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    n.to_string()
        .chars()
        .map(|c| DIGITS[c.to_digit(10).unwrap_or(0) as usize])
        .collect()
}

// ------------------------------------------------------------------ resposta

#[derive(Debug, Serialize)]
pub struct ComplexityResponse {
    pub ok: bool,
    pub error: Option<ParseError>,
    pub functions: Vec<FnReport>,
}

#[derive(Debug, Serialize)]
pub struct ParseError {
    pub message: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Serialize)]
pub struct FnReport {
    /// `main`, `Pilha::push`.
    pub name: String,
    pub line: usize,
    pub end_line: usize,
    pub time: String,
    pub time_class: &'static str,
    pub space: String,
    pub space_class: &'static str,
    /// O que é n nesta função (`n = tamanho de v`), quando dá para dizer.
    pub n_meaning: Option<String>,
    pub reasons: Vec<Reason>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Reason {
    pub line: usize,
    /// A linha do código, sem espaços nas pontas.
    pub code: String,
    pub text: String,
    /// `time` ou `space`.
    pub kind: &'static str,
    /// O custo que esta linha soma ao total (com os laços de fora).
    pub cost: String,
    /// Esta linha decide o resultado da função.
    pub dominant: bool,
}

pub fn analyze(code: &str) -> ComplexityResponse {
    let file = match syn::parse_file(code) {
        Ok(file) => file,
        Err(e) => {
            let start = e.span().start();
            return ComplexityResponse {
                ok: false,
                error: Some(ParseError {
                    message: e.to_string(),
                    line: start.line,
                    column: start.column + 1,
                }),
                functions: Vec::new(),
            };
        }
    };
    let mut an = Analyzer::new(code);
    an.collect(&file.items, None);
    let keys = an.order.clone();
    let functions = keys.iter().map(|k| an.report(k)).collect();
    ComplexityResponse {
        ok: true,
        error: None,
        functions,
    }
}

// ------------------------------------------------------------------ análise

/// O tipo de uma coleção, para saber o custo dos métodos.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Vec,
    Deque,
    Str,
    Array,
    HashMap,
    HashSet,
    BTreeMap,
    BTreeSet,
    Heap,
    Number,
}

impl Kind {
    fn hashed(self) -> bool {
        matches!(self, Kind::HashMap | Kind::HashSet)
    }
    fn tree(self) -> bool {
        matches!(self, Kind::BTreeMap | Kind::BTreeSet)
    }
    fn sequence(self) -> bool {
        matches!(self, Kind::Vec | Kind::Deque | Kind::Str | Kind::Array)
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Vec => "Vec",
            Kind::Deque => "VecDeque",
            Kind::Str => "String",
            Kind::Array => "array",
            Kind::HashMap => "HashMap",
            Kind::HashSet => "HashSet",
            Kind::BTreeMap => "BTreeMap",
            Kind::BTreeSet => "BTreeSet",
            Kind::Heap => "BinaryHeap",
            Kind::Number => "número",
        }
    }
}

struct FnItem {
    key: String,
    /// Nomes que contam como chamada a si mesma.
    self_names: Vec<String>,
    sig: syn::Signature,
    block: Block,
    line: usize,
    end_line: usize,
}

#[derive(Clone, Copy)]
struct Summary {
    time: Cost,
    space: Cost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shrink {
    /// `n / 2`: divide a entrada (com o divisor).
    Half(u32),
    /// `&mut v[..p]` e `&mut v[p + 1..]`: duas partes num ponto qualquer (um pivô).
    Split,
    /// `n - 1`, `&v[1..]`, `i + 1`: tira um.
    Dec,
    /// Outra coisa (um filho da árvore, um vizinho do grafo).
    Other,
}

struct SelfCall {
    line: usize,
    shrink: Shrink,
}

/// O estado de uma função em análise.
#[derive(Default)]
struct FnState {
    key: String,
    self_names: Vec<String>,
    locals: HashMap<String, Kind>,
    closures: HashMap<String, Cost>,
    /// Variáveis que guardam uma metade (`let mid = (lo + hi) / 2`).
    half_vars: HashSet<String>,
    /// Produto das repetições dos laços em volta.
    mult: Vec<Cost>,
    space: Cost,
    reasons: Vec<(Reason, Cost)>,
    self_calls: Vec<SelfCall>,
    /// Alguma chamada a si mesma está dentro de um laço desta função.
    self_call_in_loop: bool,
}

impl FnState {
    fn mult(&self) -> Cost {
        self.mult.iter().fold(Cost::ONE, |acc, c| acc.times(*c))
    }
}

struct Analyzer<'a> {
    lines: Vec<&'a str>,
    items: HashMap<String, Rc<FnItem>>,
    /// Métodos do código por nome (para `x.metodo()`).
    methods: HashMap<String, String>,
    order: Vec<String>,
    /// Campos de structs por nome, com o tipo de coleção.
    fields: HashMap<String, Kind>,
    /// Structs e enums do código (uma árvore, uma lista ligada).
    user_types: HashSet<String>,
    done: HashMap<String, (Summary, Vec<Reason>, Option<String>)>,
    in_progress: HashSet<String>,
    stack: Vec<FnState>,
}

const ITER_SOURCES: &[&str] = &[
    "iter",
    "iter_mut",
    "into_iter",
    "chars",
    "bytes",
    "char_indices",
    "lines",
    "split_whitespace",
    "split",
    "keys",
    "values",
    "values_mut",
    "drain",
    "windows",
    "chunks",
    "chunks_exact",
];

const ITER_ADAPTERS: &[&str] = &[
    "map",
    "filter",
    "filter_map",
    "flat_map",
    "flatten",
    "enumerate",
    "zip",
    "rev",
    "skip",
    "take",
    "step_by",
    "cloned",
    "copied",
    "peekable",
    "take_while",
    "skip_while",
    "map_while",
    "inspect",
    "chain",
    "scan",
];

const ITER_CONSUMERS: &[&str] = &[
    "sum",
    "product",
    "count",
    "max",
    "min",
    "max_by",
    "min_by",
    "max_by_key",
    "min_by_key",
    "collect",
    "fold",
    "for_each",
    "any",
    "all",
    "find",
    "find_map",
    "position",
    "rposition",
    "last",
    "nth",
    "reduce",
    "unzip",
    "partition",
];

impl<'a> Analyzer<'a> {
    fn new(code: &'a str) -> Self {
        Analyzer {
            lines: code.lines().collect(),
            items: HashMap::new(),
            methods: HashMap::new(),
            order: Vec::new(),
            fields: HashMap::new(),
            user_types: HashSet::new(),
            done: HashMap::new(),
            in_progress: HashSet::new(),
            stack: Vec::new(),
        }
    }

    // -------------------------------------------------------------- coleta

    fn collect(&mut self, items: &[Item], prefix: Option<&str>) {
        for item in items {
            match item {
                Item::Fn(f) => {
                    let name = f.sig.ident.to_string();
                    let key = match prefix {
                        Some(p) => format!("{p}::{name}"),
                        None => name.clone(),
                    };
                    self.add_fn(key, vec![name], &f.sig, &f.block, f.span());
                }
                Item::Impl(imp) => {
                    let ty = type_name(&imp.self_ty).unwrap_or_else(|| "?".into());
                    for it in &imp.items {
                        if let ImplItem::Fn(f) = it {
                            let name = f.sig.ident.to_string();
                            let key = format!("{ty}::{name}");
                            self.methods.entry(name.clone()).or_insert(key.clone());
                            let names = vec![format!("Self::{name}"), key.clone(), name];
                            self.add_fn(key, names, &f.sig, &f.block, f.span());
                        }
                    }
                }
                Item::Enum(e) => {
                    self.user_types.insert(e.ident.to_string());
                }
                Item::Struct(s) => {
                    self.user_types.insert(s.ident.to_string());
                    for field in &s.fields {
                        if let (Some(id), Some(kind)) = (&field.ident, kind_of_type(&field.ty)) {
                            self.fields.insert(id.to_string(), kind);
                        }
                    }
                }
                Item::Mod(m) => {
                    if let Some((_, inner)) = &m.content {
                        let name = m.ident.to_string();
                        self.collect(inner, Some(&name));
                    }
                }
                _ => {}
            }
        }
    }

    fn add_fn(
        &mut self,
        key: String,
        self_names: Vec<String>,
        sig: &syn::Signature,
        block: &Block,
        span: Span,
    ) {
        self.order.push(key.clone());
        self.items.insert(
            key.clone(),
            Rc::new(FnItem {
                key,
                self_names,
                sig: sig.clone(),
                block: block.clone(),
                line: span.start().line,
                end_line: span.end().line,
            }),
        );
    }

    fn report(&mut self, key: &str) -> FnReport {
        let summary = self.summary(key);
        let item = self.items[key].clone();
        let (_, reasons, n_meaning) = self.done[key].clone();
        FnReport {
            name: item.key.clone(),
            line: item.line,
            end_line: item.end_line,
            time: summary.time.label(),
            time_class: summary.time.class(),
            space: summary.space.label(),
            space_class: summary.space.class(),
            n_meaning,
            reasons,
        }
    }

    /// Tempo e espaço de uma função do código (memorizado).
    fn summary(&mut self, key: &str) -> Summary {
        if let Some((s, _, _)) = self.done.get(key) {
            return *s;
        }
        let Some(item) = self.items.get(key).cloned() else {
            return Summary {
                time: Cost::ONE,
                space: Cost::ONE,
            };
        };
        self.in_progress.insert(key.to_string());
        let (summary, reasons, n_meaning) = self.analyze_fn(&item);
        self.in_progress.remove(key);
        self.done
            .insert(key.to_string(), (summary, reasons, n_meaning));
        summary
    }

    fn cur(&mut self) -> &mut FnState {
        self.stack.last_mut().expect("função em análise")
    }

    fn analyze_fn(&mut self, item: &FnItem) -> (Summary, Vec<Reason>, Option<String>) {
        let mut state = FnState {
            key: item.key.clone(),
            self_names: item.self_names.clone(),
            space: Cost::ONE,
            ..FnState::default()
        };
        // n: o tamanho da primeira coleção ou estrutura recebida; sem elas,
        // o valor do primeiro número
        let (mut collection, mut structure, mut number) = (None, None, None);
        for arg in &item.sig.inputs {
            if let FnArg::Typed(pt) = arg
                && let Pat::Ident(pi) = &*pt.pat
            {
                let name = pi.ident.to_string();
                match kind_of_type(&pt.ty) {
                    Some(kind) => {
                        state.locals.insert(name.clone(), kind);
                        if kind == Kind::Number {
                            number.get_or_insert(format!("n = valor de {name}"));
                        } else {
                            collection.get_or_insert(format!("n = tamanho de {name}"));
                        }
                    }
                    None if mentions_type(&pt.ty, &self.user_types) => {
                        structure.get_or_insert(format!("n = tamanho da estrutura em {name}"));
                    }
                    None => {}
                }
            }
        }
        let n_meaning = collection.or(structure).or(number);
        // `let mid = .../2` em qualquer ponto da função
        let mut halves = HalfVars::default();
        halves.visit_block(&item.block);
        state.half_vars = halves.0;

        self.stack.push(state);
        let walked = self.block(&item.block);
        let mut state = self.stack.pop().expect("função em análise");

        let mut time = walked;
        let mut space = state.space;
        let mut rec_reason = None;
        if !state.self_calls.is_empty() {
            let calls = SelfCount::count_block(&item.block, &state.self_names).max(1);
            let (t, s, text) = recurrence(walked, space, calls, &state);
            time = time.max(t);
            space = space.max(s);
            let first = &state.self_calls[0];
            rec_reason = Some((first.line, text, time));
        }

        let mut reasons: Vec<Reason> = Vec::new();
        if let Some((line, text, cost)) = rec_reason {
            reasons.push(Reason {
                line,
                code: self.code_at(line),
                text,
                kind: "time",
                cost: cost.label(),
                dominant: true,
            });
        }
        let space_final = space;
        for (mut r, cost) in state.reasons.drain(..) {
            r.dominant = match r.kind {
                "time" => cost == time && !time.is_one(),
                _ => cost == space_final && !space_final.is_one(),
            };
            reasons.push(r);
        }
        reasons.sort_by_key(|r| (r.line, r.kind != "time"));
        let n_meaning = n_meaning.filter(|_| !(time.is_one() && space.is_one()));
        (Summary { time, space }, reasons, n_meaning)
    }

    fn code_at(&self, line: usize) -> String {
        let text = self
            .lines
            .get(line.wrapping_sub(1))
            .copied()
            .unwrap_or("")
            .trim();
        let text = text.trim_end_matches('{').trim_end();
        let mut out: String = text.chars().take(80).collect();
        if text.chars().count() > 80 {
            out.push('…');
        }
        out
    }

    fn reason(&mut self, span: Span, kind: &'static str, cost: Cost, text: String) {
        let line = span.start().line;
        let code = self.code_at(line);
        self.cur().reasons.push((
            Reason {
                line,
                code,
                text,
                kind,
                cost: cost.label(),
                dominant: false,
            },
            cost,
        ));
    }

    fn time_reason(&mut self, span: Span, own: Cost, text: String) {
        let total = self.cur().mult().times(own);
        let text = if total != own {
            format!("{text}; dentro dos laços em volta, soma {}", total.label())
        } else {
            text
        };
        self.reason(span, "time", total, text);
    }

    fn space_reason(&mut self, span: Span, size: Cost, text: String) {
        let st = self.cur();
        st.space = st.space.max(size);
        self.reason(span, "space", size, text);
    }

    // -------------------------------------------------------------- tempo

    fn block(&mut self, block: &Block) -> Cost {
        let mut cost = Cost::ONE;
        for stmt in &block.stmts {
            cost = cost.max(self.stmt(stmt));
        }
        cost
    }

    fn stmt(&mut self, stmt: &Stmt) -> Cost {
        match stmt {
            Stmt::Local(local) => {
                let Some(init) = &local.init else {
                    return Cost::ONE;
                };
                let name = pat_name(&local.pat);
                if let Some(name) = &name {
                    if let Expr::Closure(c) = &*init.expr {
                        let body = self.expr(&c.body);
                        self.cur().closures.insert(name.clone(), body);
                        return Cost::ONE;
                    }
                    let kind = pat_type(&local.pat)
                        .and_then(kind_of_type)
                        .or_else(|| self.kind_of_expr(&init.expr));
                    if let Some(kind) = kind {
                        self.cur().locals.insert(name.clone(), kind);
                    }
                }
                let mut cost = self.expr(&init.expr);
                if let Some((_, other)) = &init.diverge {
                    cost = cost.max(self.expr(other));
                }
                cost
            }
            Stmt::Expr(e, _) => self.expr(e),
            Stmt::Macro(m) => self.macro_cost(&m.mac),
            Stmt::Item(_) => Cost::ONE,
        }
    }

    fn exprs<'e>(&mut self, es: impl IntoIterator<Item = &'e Expr>) -> Cost {
        let mut cost = Cost::ONE;
        for e in es {
            cost = cost.max(self.expr(e));
        }
        cost
    }

    fn expr(&mut self, e: &Expr) -> Cost {
        match e {
            Expr::Array(a) => self.exprs(&a.elems),
            Expr::Assign(a) => self.expr(&a.left).max(self.expr(&a.right)),
            Expr::Await(a) => self.expr(&a.base),
            Expr::Binary(b) => self.expr(&b.left).max(self.expr(&b.right)),
            Expr::Block(b) => self.block(&b.block),
            Expr::Unsafe(b) => self.block(&b.block),
            Expr::Break(b) => b.expr.as_ref().map_or(Cost::ONE, |e| self.expr(e)),
            Expr::Return(r) => r.expr.as_ref().map_or(Cost::ONE, |e| self.expr(e)),
            Expr::Call(c) => self.call(c),
            Expr::Cast(c) => self.expr(&c.expr),
            Expr::Closure(_) => Cost::ONE,
            Expr::Field(f) => self.expr(&f.base),
            Expr::ForLoop(f) => self.for_loop(f),
            Expr::Group(g) => self.expr(&g.expr),
            Expr::Paren(p) => self.expr(&p.expr),
            Expr::If(i) => {
                let cond = self.expr(&i.cond);
                let then = self.block(&i.then_branch);
                let other = i
                    .else_branch
                    .as_ref()
                    .map_or(Cost::ONE, |(_, e)| self.expr(e));
                cond.max(then).max(other)
            }
            Expr::Index(i) => self.expr(&i.expr).max(self.expr(&i.index)),
            Expr::Let(l) => self.expr(&l.expr),
            Expr::Loop(l) => self.loop_like(e.span(), None, &l.body, "loop"),
            Expr::While(w) => self.loop_like(e.span(), Some(&w.cond), &w.body, "while"),
            Expr::Macro(m) => self.macro_cost(&m.mac),
            Expr::Match(m) => {
                let mut cost = self.expr(&m.expr);
                for arm in &m.arms {
                    cost = cost.max(self.expr(&arm.body));
                    if let Some((_, g)) = &arm.guard {
                        cost = cost.max(self.expr(g));
                    }
                }
                cost
            }
            Expr::MethodCall(mc) => self.method_call(mc),
            Expr::Range(r) => {
                let a = r.start.as_ref().map_or(Cost::ONE, |e| self.expr(e));
                let b = r.end.as_ref().map_or(Cost::ONE, |e| self.expr(e));
                a.max(b)
            }
            Expr::Reference(r) => self.expr(&r.expr),
            Expr::Repeat(r) => {
                let elem = self.expr(&r.expr);
                if is_const_expr(&r.len) {
                    elem
                } else {
                    self.space_reason(e.span(), Cost::N, "array com n elementos".into());
                    elem.times(Cost::N)
                }
            }
            Expr::Struct(s) => self.exprs(s.fields.iter().map(|f| &f.expr)),
            Expr::Try(t) => self.expr(&t.expr),
            Expr::Tuple(t) => self.exprs(&t.elems),
            Expr::Unary(u) => self.expr(&u.expr),
            _ => Cost::ONE,
        }
    }

    // -------------------------------------------------------------- laços

    fn push_loop(&mut self, iterations: Cost) {
        self.cur().mult.push(iterations);
    }

    fn pop_loop(&mut self) {
        self.cur().mult.pop();
    }

    fn for_loop(&mut self, f: &syn::ExprForLoop) -> Cost {
        let span = f.for_token.span;
        let (iterations, per_item, once, what) = match self.iter_chain(&f.expr) {
            Some(chain) => (chain.size, chain.per_item, chain.once, chain.what),
            None => {
                let once = self.expr(&f.expr);
                let (size, what) = self.size_of(&f.expr);
                (size, Cost::ONE, once, what)
            }
        };
        if iterations.is_one() {
            self.time_reason(
                span,
                Cost::ONE,
                format!("{what}: um número fixo de voltas, que não cresce com a entrada (conta como constante)"),
            );
        } else {
            let total = self.cur().mult().times(iterations);
            let nested = !self.cur().mult().is_one();
            let text = if nested {
                format!(
                    "{what}: {} voltas, dentro de outro laço: {} no total",
                    short(iterations),
                    total.label()
                )
            } else {
                format!("{what}: {} voltas", short(iterations))
            };
            self.reason(span, "time", total, text);
        }
        self.push_loop(iterations);
        let body = self.block(&f.body).max(per_item);
        self.pop_loop();
        once.max(iterations.times(body))
    }

    fn loop_like(&mut self, span: Span, cond: Option<&Expr>, body: &Block, word: &str) -> Cost {
        let cond_cost = cond.map_or(Cost::ONE, |c| self.expr(c));
        let halves = self.cur().half_vars.clone();
        let mut finder = Halving {
            half_vars: &halves,
            found: false,
        };
        finder.visit_block(body);
        let (iterations, text) = if finder.found {
            (
                Cost::LOG,
                format!("`{word}` que divide (ou dobra) uma variável a cada volta: log n voltas"),
            )
        } else if let Some(Expr::Let(l)) = cond
            && let Expr::MethodCall(mc) = &*l.expr
            && matches!(
                mc.method.to_string().as_str(),
                "pop" | "pop_front" | "pop_back" | "next"
            )
        {
            (
                Cost::N,
                format!("`{word} let` que esvazia uma coleção: até n voltas"),
            )
        } else {
            (
                Cost::N,
                format!("`{word}` sem um limite fixo: assumindo até n voltas"),
            )
        };
        let total = self.cur().mult().times(iterations);
        let text = if self.cur().mult().is_one() {
            text
        } else {
            format!("{text}, dentro de outro laço: {} no total", total.label())
        };
        self.reason(span, "time", total, text);
        self.push_loop(iterations);
        let body_cost = self.block(body).max(cond_cost);
        self.pop_loop();
        iterations.times(body_cost)
    }

    /// Quantas voltas um `for` dá sobre uma expressão que não é cadeia de iterador.
    fn size_of(&self, e: &Expr) -> (Cost, String) {
        match e {
            Expr::Range(r) => {
                let constant = r.start.as_ref().is_none_or(|s| is_const_expr(s))
                    && r.end.as_ref().is_some_and(|s| is_const_expr(s));
                let text = format!("laço sobre `{}`", tokens(e));
                (if constant { Cost::ONE } else { Cost::N }, text)
            }
            Expr::Array(_) => (Cost::ONE, "laço sobre uma lista fixa".into()),
            Expr::Paren(p) => self.size_of(&p.expr),
            Expr::Reference(r) => self.size_of(&r.expr),
            Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                (Cost::ONE, "laço sobre uma lista fixa".into())
            }
            Expr::Path(p) if p.path.segments.len() == 1 => {
                let name = p.path.segments[0].ident.to_string();
                let local = self.stack.last().and_then(|s| s.locals.get(&name)).copied();
                if local == Some(Kind::Array) {
                    (
                        Cost::ONE,
                        format!("laço sobre o array `{name}` (tamanho fixo)"),
                    )
                } else {
                    (Cost::N, format!("laço sobre os n elementos de `{name}`"))
                }
            }
            _ => (Cost::N, format!("laço sobre `{}`", tokens(e))),
        }
    }

    // -------------------------------------------------------------- iteradores

    /// Se `e` é uma cadeia de iterador (`v.iter().map(..)`), quantos itens
    /// ela produz e quanto custa cada um.
    fn iter_chain(&mut self, e: &Expr) -> Option<Chain> {
        match e {
            Expr::Paren(p) => self.iter_chain(&p.expr),
            Expr::Range(_) => {
                let (size, what) = self.size_of(e);
                let once = self.expr(e);
                Some(Chain {
                    size,
                    per_item: Cost::ONE,
                    once,
                    what,
                })
            }
            Expr::MethodCall(mc) => {
                let method = mc.method.to_string();
                if ITER_SOURCES.contains(&method.as_str()) {
                    let (size, base) = match &*mc.receiver {
                        Expr::Array(_) => (Cost::ONE, "uma lista fixa".to_string()),
                        r => {
                            let (size, _) = self.size_of(r);
                            (size, format!("`{}`", tokens(r)))
                        }
                    };
                    let once = self.expr(&mc.receiver).max(self.exprs(&mc.args));
                    let what = format!("percorre {base} com `.{method}()`");
                    return Some(Chain {
                        size,
                        per_item: Cost::ONE,
                        once,
                        what,
                    });
                }
                if ITER_ADAPTERS.contains(&method.as_str()) {
                    let mut chain = self.iter_chain(&mc.receiver)?;
                    if method == "take" && mc.args.first().is_some_and(is_const_expr) {
                        chain.size = Cost::ONE;
                    }
                    if method == "flat_map" || method == "flatten" {
                        chain.what = format!("{} e achata os itens", chain.what);
                    }
                    for arg in &mc.args {
                        chain.per_item = chain.per_item.max(self.closure_body(arg));
                    }
                    return Some(chain);
                }
                None
            }
            _ => None,
        }
    }

    /// O custo do corpo se `e` é uma closure; o de `e` em si se não for.
    fn closure_body(&mut self, e: &Expr) -> Cost {
        match e {
            Expr::Closure(c) => self.expr(&c.body),
            Expr::Path(p) => {
                let name = p
                    .path
                    .segments
                    .last()
                    .map(|s| s.ident.to_string())
                    .unwrap_or_default();
                match self.user_fn(&name) {
                    Some(key) => self.callee_cost(&key, e.span()),
                    None => Cost::ONE,
                }
            }
            other => self.expr(other),
        }
    }

    // -------------------------------------------------------------- chamadas

    fn user_fn(&self, name: &str) -> Option<String> {
        if self.items.contains_key(name) {
            return Some(name.to_string());
        }
        if let Some(rest) = name.strip_prefix("Self::")
            && let Some(state) = self.stack.last()
            && let Some((ty, _)) = state.key.rsplit_once("::")
        {
            let key = format!("{ty}::{rest}");
            if self.items.contains_key(&key) {
                return Some(key);
            }
        }
        None
    }

    fn is_self_call(&self, name: &str) -> bool {
        self.stack
            .last()
            .is_some_and(|s| s.self_names.iter().any(|n| n == name))
    }

    fn record_self_call(&mut self, span: Span, args: &Punctuated<Expr, Token![,]>) {
        let halves = self.cur().half_vars.clone();
        let shrink =
            args.iter()
                .map(|a| shrink_of(a, &halves))
                .fold(Shrink::Other, |acc, s| match (acc, s) {
                    (Shrink::Half(d), _) | (_, Shrink::Half(d)) => Shrink::Half(d),
                    (Shrink::Split, _) | (_, Shrink::Split) => Shrink::Split,
                    (Shrink::Dec, _) | (_, Shrink::Dec) => Shrink::Dec,
                    _ => Shrink::Other,
                });
        let in_loop = !self.cur().mult().is_one();
        let st = self.cur();
        st.self_calls.push(SelfCall {
            line: span.start().line,
            shrink,
        });
        if in_loop {
            st.self_call_in_loop = true;
        }
    }

    /// Custo de chamar uma função do código (com a razão).
    fn callee_cost(&mut self, key: &str, span: Span) -> Cost {
        if self.in_progress.contains(key) {
            self.time_reason(
                span,
                Cost::ONE,
                format!("`{key}` chama de volta a função atual (recursão mútua): não estimado"),
            );
            return Cost::ONE;
        }
        let s = self.summary(key);
        if !s.time.is_one() {
            self.time_reason(
                span,
                s.time,
                format!("chama `{key}`, que custa {}", s.time.label()),
            );
        }
        if !s.space.is_one() {
            self.space_reason(
                span,
                s.space,
                format!("`{key}` usa {} de memória", s.space.label()),
            );
        }
        s.time
    }

    fn call(&mut self, c: &syn::ExprCall) -> Cost {
        let args = self.exprs(&c.args);
        let Expr::Path(p) = &*c.func else {
            return self.expr(&c.func).max(args);
        };
        let full = path_string(&p.path);
        if self.is_self_call(&full) {
            self.record_self_call(c.span(), &c.args);
            return args;
        }
        if let Some(key) = self.user_fn(&full) {
            return args.max(self.callee_cost(&key, c.span()));
        }
        if let Some(cost) = self.cur().closures.get(&full).copied() {
            if !cost.is_one() {
                self.time_reason(
                    c.span(),
                    cost,
                    format!("chama a closure `{full}`, que custa {}", cost.label()),
                );
            }
            return args.max(cost);
        }
        // construtores com tamanho
        let last = p
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        if last == "with_capacity" && c.args.first().is_some_and(|a| !is_const_expr(a)) {
            self.space_reason(c.span(), Cost::N, "reserva espaço para n elementos".into());
        }
        args
    }

    fn method_call(&mut self, mc: &ExprMethodCall) -> Cost {
        let method = mc.method.to_string();
        let span = mc.method.span();

        // self.metodo(...) recursivo, ou um método do código
        if matches!(&*mc.receiver, Expr::Path(p) if p.path.is_ident("self"))
            && self.is_self_call(&method)
        {
            self.record_self_call(mc.span(), &mc.args);
            return self.exprs(&mc.args);
        }

        if ITER_CONSUMERS.contains(&method.as_str())
            && let Some(chain) = self.iter_chain(&mc.receiver)
        {
            let mut per_item = chain.per_item;
            for arg in &mc.args {
                per_item = per_item.max(self.closure_body(arg));
            }
            let own = chain.size.times(per_item);
            if !own.is_one() {
                let what = if per_item.is_one() {
                    format!("`.{method}()` {}: {} passos", chain.what, short(chain.size))
                } else {
                    format!(
                        "`.{method}()` {}: {} itens × {} por item",
                        chain.what,
                        short(chain.size),
                        per_item.label()
                    )
                };
                self.time_reason(span, own, what);
            }
            if method == "collect" && !chain.size.is_one() {
                self.space_reason(
                    span,
                    chain.size,
                    "`.collect()` monta uma coleção com n itens".into(),
                );
            }
            return chain.once.max(own);
        }

        let receiver = self.expr(&mc.receiver);
        let args = self.exprs(&mc.args).max(self.closure_args(mc));
        let base = receiver.max(args);

        let kind = self.kind_of_expr(&mc.receiver);
        if let Some(key) = self.methods.get(&method).cloned()
            && std_cost(&method, kind).is_none()
        {
            return base.max(self.callee_cost(&key, mc.span()));
        }

        let growth = matches!(
            method.as_str(),
            "push" | "push_back" | "push_front" | "insert" | "push_str" | "entry"
        );
        if growth && kind != Some(Kind::Number) {
            let mult = self.cur().mult();
            if !mult.is_one() {
                self.space_reason(
                    span,
                    mult,
                    format!(
                        "`.{method}()` dentro de laço: a coleção cresce até {} itens",
                        short(mult)
                    ),
                );
            }
        }
        if matches!(
            method.as_str(),
            "clone" | "to_vec" | "to_owned" | "to_string" | "concat" | "join" | "repeat"
        ) && (kind.is_some_and(|k| k != Kind::Number)
            || matches!(method.as_str(), "to_vec" | "concat" | "join"))
        {
            self.space_reason(
                span,
                Cost::N,
                format!("`.{method}()` faz uma cópia com n itens"),
            );
        }

        match std_cost(&method, kind) {
            Some((cost, why)) => {
                if !cost.is_one() {
                    let text = match kind {
                        Some(k) => format!("`.{method}()` em {}: {}", k.name(), why),
                        None => format!("`.{method}()`: {why}"),
                    };
                    self.time_reason(span, cost, text);
                }
                base.max(cost)
            }
            None => base,
        }
    }

    /// Closures passadas a métodos que as chamam por elemento (`sort_by`, `retain`).
    fn closure_args(&mut self, mc: &ExprMethodCall) -> Cost {
        let method = mc.method.to_string();
        let mut cost = Cost::ONE;
        for arg in &mc.args {
            if let Expr::Closure(c) = arg {
                let body = self.expr(&c.body);
                let times = match method.as_str() {
                    m if m.starts_with("sort") => Cost::NLOGN,
                    "retain" | "dedup_by" | "dedup_by_key" | "binary_search_by" => Cost::N,
                    _ => Cost::ONE,
                };
                cost = cost.max(times.times(body));
            }
        }
        cost
    }

    fn macro_cost(&mut self, mac: &syn::Macro) -> Cost {
        let name = mac
            .path
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        if name == "vec" {
            if let Ok(rep) = mac.parse_body_with(parse_vec_repeat) {
                let (elem, len) = rep;
                let elem_cost = self.expr(&elem);
                if is_const_expr(&len) {
                    return elem_cost;
                }
                // vec![vec![0; n]; n]
                let inner = match &elem {
                    Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                        match m.mac.parse_body_with(parse_vec_repeat) {
                            Ok((_, l)) if !is_const_expr(&l) => Cost::N,
                            _ => Cost::ONE,
                        }
                    }
                    _ => Cost::ONE,
                };
                let size = Cost::N.times(inner);
                self.space_reason(
                    mac.path.span(),
                    size,
                    format!("`vec![..; {}]` cria {} posições", tokens(&len), short(size)),
                );
                self.time_reason(
                    mac.path.span(),
                    size,
                    format!("preencher o vetor custa {}", size.label()),
                );
                return elem_cost.max(size);
            }
            if let Ok(items) = mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
            {
                return self.exprs(&items);
            }
            return Cost::ONE;
        }
        match mac.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated) {
            Ok(args) => self.exprs(&args),
            Err(_) => Cost::ONE,
        }
    }

    fn kind_of_expr(&self, e: &Expr) -> Option<Kind> {
        match e {
            Expr::Path(p) if p.path.segments.len() == 1 => {
                let name = p.path.segments[0].ident.to_string();
                self.stack.last().and_then(|s| s.locals.get(&name)).copied()
            }
            Expr::Field(f) => match &f.member {
                syn::Member::Named(id) => self.fields.get(&id.to_string()).copied(),
                syn::Member::Unnamed(_) => None,
            },
            Expr::Reference(r) => self.kind_of_expr(&r.expr),
            Expr::Paren(p) => self.kind_of_expr(&p.expr),
            Expr::Unary(u) if matches!(u.op, UnOp::Deref(_)) => self.kind_of_expr(&u.expr),
            Expr::Call(c) => match &*c.func {
                Expr::Path(p) => {
                    let segs: Vec<String> = p
                        .path
                        .segments
                        .iter()
                        .map(|s| s.ident.to_string())
                        .collect();
                    if segs.len() >= 2 {
                        kind_of_name(&segs[segs.len() - 2])
                    } else {
                        None
                    }
                }
                _ => None,
            },
            Expr::Macro(m) if m.mac.path.is_ident("vec") => Some(Kind::Vec),
            Expr::Macro(m) if m.mac.path.is_ident("format") => Some(Kind::Str),
            Expr::Array(_) | Expr::Repeat(_) => Some(Kind::Array),
            Expr::Lit(l) => match &l.lit {
                Lit::Int(_) | Lit::Float(_) => Some(Kind::Number),
                Lit::Str(_) => Some(Kind::Str),
                _ => None,
            },
            Expr::MethodCall(mc) => match mc.method.to_string().as_str() {
                "to_vec" => Some(Kind::Vec),
                "to_string" | "to_owned" | "to_uppercase" | "to_lowercase" | "repeat" => {
                    self.kind_of_expr(&mc.receiver).or(Some(Kind::Str))
                }
                "clone" => self.kind_of_expr(&mc.receiver),
                "collect" => {
                    mc.turbofish
                        .as_ref()
                        .and_then(|t| t.args.first())
                        .and_then(|a| match a {
                            syn::GenericArgument::Type(t) => kind_of_type(t),
                            _ => None,
                        })
                }
                "len" | "count" => Some(Kind::Number),
                _ => None,
            },
            _ => None,
        }
    }
}

struct Chain {
    size: Cost,
    per_item: Cost,
    once: Cost,
    what: String,
}

/// Custo dos métodos da biblioteca padrão, pelo tipo do receptor.
fn std_cost(method: &str, kind: Option<Kind>) -> Option<(Cost, &'static str)> {
    use Cost as C;
    let hashed = kind.is_some_and(Kind::hashed);
    let tree = kind.is_some_and(Kind::tree);
    let seq = kind.is_some_and(Kind::sequence);
    let heap = kind == Some(Kind::Heap);
    let out = match method {
        "sort"
        | "sort_unstable"
        | "sort_by"
        | "sort_by_key"
        | "sort_unstable_by"
        | "sort_unstable_by_key"
        | "sort_by_cached_key" => (C::NLOGN, "ordenar custa n log n"),
        "binary_search" | "binary_search_by" | "binary_search_by_key" | "partition_point" => {
            (C::LOG, "busca binária, log n")
        }
        "contains" if hashed => (C::ONE, "consulta por hash, O(1) em média"),
        "contains" if tree => (C::LOG, "consulta na árvore, log n"),
        "contains" if seq => (C::N, "procura item por item, n"),
        "contains" => (C::N, "procura item por item, n (num HashSet seria O(1))"),
        "get" | "get_mut" | "contains_key" | "entry" | "insert" | "remove" if hashed => {
            (C::ONE, "operação por hash, O(1) em média")
        }
        "get" | "get_mut" | "contains_key" | "entry" | "insert" | "remove" | "first_key_value"
        | "last_key_value" | "pop_first" | "pop_last" | "range"
            if tree =>
        {
            (C::LOG, "operação na árvore, log n")
        }
        "insert" | "remove" if kind == Some(Kind::Vec) || kind == Some(Kind::Str) => {
            (C::N, "desloca os itens seguintes, n")
        }
        "push" | "pop" if heap => (C::LOG, "reorganiza o heap, log n"),
        "push" | "pop" | "push_back" | "pop_back" | "push_front" | "pop_front" | "len"
        | "is_empty" | "swap" | "first" | "last" | "peek" | "get" | "get_mut" | "insert"
        | "remove" | "entry" | "contains_key" | "unwrap" | "expect" | "abs" | "min" | "max"
        | "pow" | "sqrt" | "trim" | "starts_with" | "ends_with" | "parse" => (C::ONE, "O(1)"),
        "reverse" | "retain" | "dedup" | "fill" | "rotate_left" | "rotate_right"
        | "copy_from_slice" | "clone_from_slice" | "to_uppercase" | "to_lowercase" | "replace"
        | "extend" | "extend_from_slice" | "append" | "split_off" | "concat" | "join"
        | "repeat" | "to_vec" | "find" | "rfind" | "iter_sum" => (C::N, "passa pelos n itens"),
        "clone" | "to_owned" | "to_string" if kind.is_some_and(|k| k != Kind::Number) => {
            (C::N, "copia os n itens")
        }
        "clone" | "to_owned" | "to_string" | "push_str" => (C::ONE, "O(1)"),
        _ => return None,
    };
    Some(out)
}

/// Recursão: tempo e espaço a partir do trabalho de uma chamada (`f`),
/// do número de chamadas a si mesma num caminho (`a`) e de como n encolhe.
fn recurrence(f: Cost, own_space: Cost, a: u32, state: &FnState) -> (Cost, Cost, String) {
    let shrink = state
        .self_calls
        .iter()
        .map(|c| c.shrink)
        .fold(Shrink::Other, |acc, s| match (acc, s) {
            (Shrink::Half(d), _) | (_, Shrink::Half(d)) => Shrink::Half(d),
            (Shrink::Split, _) | (_, Shrink::Split) => Shrink::Split,
            (Shrink::Dec, _) | (_, Shrink::Dec) => Shrink::Dec,
            _ => Shrink::Other,
        });
    let calls = if a == 1 {
        "uma chamada".to_string()
    } else {
        format!("{a} chamadas")
    };
    match shrink {
        Shrink::Half(b) => {
            // T(n) = a·T(n/b) + f(n): teorema mestre
            let c = (a as f64).ln() / (b as f64).ln();
            let p = f.poly as f64;
            let fexp = f.exp > 0 || f.fact;
            let (time, how) = if fexp || c < p - 1e-9 {
                (f, "o trabalho de cada chamada domina".to_string())
            } else if (c - p).abs() < 1e-9 {
                (
                    f.times(Cost::LOG),
                    "o trabalho é o mesmo em cada nível: × log n níveis".to_string(),
                )
            } else {
                let up = c.ceil() as u32;
                let exact = (c - c.round()).abs() < 1e-9;
                let how = if exact {
                    "as chamadas dominam".to_string()
                } else {
                    format!("as chamadas dominam: n^{:.2}, arredondado para cima", c)
                        .replace('.', ",")
                };
                (
                    Cost {
                        poly: up,
                        ..Cost::ONE
                    },
                    how,
                )
            };
            let space = own_space.max(Cost::LOG);
            let text = format!(
                "recursão: {calls} a si mesma com n/{b}, e {} por chamada; pelo teorema mestre, {how}: {}. A pilha tem log n níveis",
                f.label(),
                time.label()
            );
            (time, space, text)
        }
        Shrink::Split => {
            // T(n) = T(k) + T(n - k - 1) + f(n): o pior caso é o pivô na ponta
            let time = f.times(Cost::N);
            let average = if a >= 2 { f.times(Cost::LOG) } else { f };
            let text = format!(
                "recursão: {calls} a si mesma com as partes de um corte num ponto qualquer (um pivô). No pior caso (pivô sempre na ponta), n níveis × {} = {}; em média, {}. A pilha chega a n níveis no pior caso",
                f.label(),
                time.label(),
                average.label()
            );
            (time, own_space.times(Cost::N), text)
        }
        Shrink::Dec if state.self_call_in_loop => {
            let rest = Cost {
                poly: f.poly.saturating_sub(1),
                ..f
            };
            let time = Cost { fact: true, ..rest };
            let text = format!(
                "recursão dentro de um laço, com um item a menos a cada nível: n · (n−1) · … · 1 caminhos, {}. A pilha chega a n níveis",
                time.label()
            );
            (
                time,
                own_space.max(Cost::N).max(own_space.times(Cost::N)),
                text,
            )
        }
        Shrink::Dec if a >= 2 => {
            let time = f.times(Cost {
                exp: a,
                ..Cost::ONE
            });
            let text = format!(
                "recursão: {calls} a si mesma, cada uma com um item a menos: a árvore de chamadas dobra a cada nível, {}. A pilha chega a n níveis",
                time.label()
            );
            (time, own_space.times(Cost::N), text)
        }
        Shrink::Dec => {
            let time = f.times(Cost::N);
            let text = format!(
                "recursão: uma chamada a si mesma com um item a menos: n níveis × {} por nível = {}. A pilha chega a n níveis",
                f.label(),
                time.label()
            );
            (time, own_space.times(Cost::N), text)
        }
        Shrink::Other if a == 1 && !state.self_call_in_loop => {
            let time = f.times(Cost::N);
            let text = format!(
                "recursão que desce por um caminho só da estrutura (um filho por vez): até n níveis × {} = {} no pior caso, com a árvore degenerada numa lista; numa árvore equilibrada, log n níveis",
                f.label(),
                time.label()
            );
            (time, own_space.times(Cost::N), text)
        }
        Shrink::Other => {
            let time = f.times(Cost::N);
            let extra = if state.self_call_in_loop {
                " (limite superior; num grafo com listas de adjacência fica O(V + E))"
            } else {
                ""
            };
            let text = format!(
                "recursão sobre partes da estrutura (filhos, vizinhos): cada elemento é visitado uma vez, n × {} = {}{extra}. A pilha chega a n níveis no pior caso",
                f.label(),
                time.label()
            );
            (time, own_space.times(Cost::N), text)
        }
    }
}

// ------------------------------------------------------------------ apoio

fn short(c: Cost) -> String {
    let label = c.label();
    label
        .strip_prefix("O(")
        .and_then(|s| s.strip_suffix(')'))
        .map(str::to_string)
        .unwrap_or(label)
}

fn tokens(e: &Expr) -> String {
    let text = quote_tokens(e);
    let text: String = text.chars().take(40).collect();
    text
}

fn quote_tokens(e: &Expr) -> String {
    use quote::ToTokens;
    let s = e.to_token_stream().to_string();
    // o ToTokens separa tudo com espaços; junta os casos comuns
    s.replace(" . ", ".")
        .replace(" .. ", "..")
        .replace(" ..= ", "..=")
        .replace(" (", "(")
        .replace("( ", "(")
        .replace(" )", ")")
        .replace("& ", "&")
        .replace(" [", "[")
        .replace("[ ", "[")
        .replace(" ]", "]")
        .replace(" ,", ",")
}

fn path_string(p: &syn::Path) -> String {
    p.segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn type_name(ty: &Type) -> Option<String> {
    match ty {
        Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
        Type::Reference(r) => type_name(&r.elem),
        _ => None,
    }
}

fn kind_of_name(name: &str) -> Option<Kind> {
    Some(match name {
        "Vec" => Kind::Vec,
        "VecDeque" => Kind::Deque,
        "String" | "str" => Kind::Str,
        "HashMap" => Kind::HashMap,
        "HashSet" => Kind::HashSet,
        "BTreeMap" => Kind::BTreeMap,
        "BTreeSet" => Kind::BTreeSet,
        "BinaryHeap" => Kind::Heap,
        "i8" | "i16" | "i32" | "i64" | "i128" | "isize" | "u8" | "u16" | "u32" | "u64" | "u128"
        | "usize" | "f32" | "f64" => Kind::Number,
        _ => return None,
    })
}

fn kind_of_type(ty: &Type) -> Option<Kind> {
    match ty {
        Type::Reference(r) => kind_of_type(&r.elem),
        Type::Slice(_) => Some(Kind::Vec),
        Type::Array(_) => Some(Kind::Array),
        Type::Paren(p) => kind_of_type(&p.elem),
        Type::Path(tp) => {
            let last = tp.path.segments.last()?;
            let name = last.ident.to_string();
            if matches!(name.as_str(), "Box" | "Rc" | "Arc" | "RefCell" | "Option")
                && let syn::PathArguments::AngleBracketed(ab) = &last.arguments
                && let Some(syn::GenericArgument::Type(inner)) = ab.args.first()
            {
                return kind_of_type(inner);
            }
            kind_of_name(&name)
        }
        _ => None,
    }
}

/// O tipo cita uma struct ou enum do código (`Option<Box<No>>`).
fn mentions_type(ty: &Type, names: &HashSet<String>) -> bool {
    struct Find<'n>(&'n HashSet<String>, bool);
    impl<'ast> Visit<'ast> for Find<'_> {
        fn visit_path_segment(&mut self, seg: &'ast syn::PathSegment) {
            if self.0.contains(&seg.ident.to_string()) {
                self.1 = true;
            }
            syn::visit::visit_path_segment(self, seg);
        }
    }
    let mut f = Find(names, false);
    f.visit_type(ty);
    f.1
}

fn pat_name(p: &Pat) -> Option<String> {
    match p {
        Pat::Ident(pi) => Some(pi.ident.to_string()),
        Pat::Type(pt) => pat_name(&pt.pat),
        _ => None,
    }
}

fn pat_type(p: &Pat) -> Option<&Type> {
    match p {
        Pat::Type(pt) => Some(&pt.ty),
        _ => None,
    }
}

/// Literais, constantes em MAIÚSCULAS e contas entre eles.
fn is_const_expr(e: &Expr) -> bool {
    match e {
        Expr::Lit(_) => true,
        Expr::Path(p) => p.path.segments.last().is_some_and(|s| {
            let id = s.ident.to_string();
            id.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
                && id.chars().any(|c| c.is_ascii_uppercase())
        }),
        Expr::Binary(b) => is_const_expr(&b.left) && is_const_expr(&b.right),
        Expr::Unary(u) => is_const_expr(&u.expr),
        Expr::Paren(p) => is_const_expr(&p.expr),
        Expr::Cast(c) => is_const_expr(&c.expr),
        Expr::Group(g) => is_const_expr(&g.expr),
        _ => false,
    }
}

fn lit_u32(e: &Expr) -> Option<u32> {
    match e {
        Expr::Lit(l) => match &l.lit {
            Lit::Int(i) => i.base10_parse().ok(),
            _ => None,
        },
        Expr::Paren(p) => lit_u32(&p.expr),
        _ => None,
    }
}

fn parse_vec_repeat(input: syn::parse::ParseStream) -> syn::Result<(Expr, Expr)> {
    let elem: Expr = input.parse()?;
    input.parse::<Token![;]>()?;
    let len: Expr = input.parse()?;
    Ok((elem, len))
}

/// Como um argumento de uma chamada recursiva encolhe a entrada.
fn shrink_of(e: &Expr, halves: &HashSet<String>) -> Shrink {
    struct Find<'h> {
        halves: &'h HashSet<String>,
        half: Option<u32>,
        dec: bool,
        split: bool,
    }
    impl<'ast> Visit<'ast> for Find<'_> {
        fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
            match b.op {
                BinOp::Div(_) => {
                    if let Some(d) = lit_u32(&b.right).filter(|d| *d >= 2) {
                        self.half = Some(d);
                    }
                }
                BinOp::Shr(_) => {
                    if let Some(k) = lit_u32(&b.right).filter(|k| *k >= 1) {
                        self.half = Some(1 << k.min(8));
                    }
                }
                BinOp::Sub(_) | BinOp::Add(_) if lit_u32(&b.right).is_some() => {
                    self.dec = true;
                }
                _ => {}
            }
            syn::visit::visit_expr_binary(self, b);
        }
        fn visit_expr_path(&mut self, p: &'ast syn::ExprPath) {
            if p.path.segments.len() == 1
                && self.halves.contains(&p.path.segments[0].ident.to_string())
            {
                self.half = Some(2);
            }
        }
        fn visit_expr_range(&mut self, r: &'ast syn::ExprRange) {
            // &v[1..], &v[..n - 1]
            if r.start
                .as_ref()
                .is_some_and(|s| lit_u32(s).is_some_and(|v| v >= 1))
            {
                self.dec = true;
            }
            // &mut v[..p], &mut v[p..]: corta num ponto que não é a metade (um pivô)
            let bare = |e: &Expr| matches!(e, Expr::Path(p) if p.path.segments.len() == 1);
            if r.start.as_deref().is_some_and(bare) || r.end.as_deref().is_some_and(bare) {
                self.split = true;
            }
            syn::visit::visit_expr_range(self, r);
        }
        fn visit_expr_method_call(&mut self, mc: &'ast ExprMethodCall) {
            // v.split_at(mid), v.len() / 2 já caem nos outros casos
            if mc.method == "split_at" || mc.method == "split_at_mut" {
                self.half = self.half.or(Some(2));
            }
            syn::visit::visit_expr_method_call(self, mc);
        }
    }
    let mut f = Find {
        halves,
        half: None,
        dec: false,
        split: false,
    };
    f.visit_expr(e);
    match (f.half, f.split, f.dec) {
        (Some(d), _, _) => Shrink::Half(d),
        (None, true, _) => Shrink::Split,
        (None, false, true) => Shrink::Dec,
        _ => Shrink::Other,
    }
}

/// `let mid = (lo + hi) / 2`: variáveis que guardam uma metade.
#[derive(Default)]
struct HalfVars(HashSet<String>);

impl<'ast> Visit<'ast> for HalfVars {
    fn visit_local(&mut self, l: &'ast syn::Local) {
        if let (Some(name), Some(init)) = (pat_name(&l.pat), &l.init)
            && halves_something(&init.expr)
        {
            self.0.insert(name);
        }
        syn::visit::visit_local(self, l);
    }
}

fn halves_something(e: &Expr) -> bool {
    struct Find(bool);
    impl<'ast> Visit<'ast> for Find {
        fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
            if matches!(b.op, BinOp::Div(_)) && lit_u32(&b.right).is_some_and(|d| d >= 2)
                || matches!(b.op, BinOp::Shr(_)) && lit_u32(&b.right).is_some_and(|k| k >= 1)
            {
                self.0 = true;
            }
            syn::visit::visit_expr_binary(self, b);
        }
    }
    let mut f = Find(false);
    f.visit_expr(e);
    f.0
}

/// Um laço `while`/`loop` que divide ou dobra uma variável a cada volta.
struct Halving<'h> {
    half_vars: &'h HashSet<String>,
    found: bool,
}

impl<'ast> Visit<'ast> for Halving<'_> {
    fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
        let by_lit = |e: &Expr| lit_u32(e).is_some_and(|v| v >= 2);
        match b.op {
            BinOp::DivAssign(_) | BinOp::MulAssign(_) if by_lit(&b.right) => self.found = true,
            BinOp::ShrAssign(_) | BinOp::ShlAssign(_)
                if lit_u32(&b.right).is_some_and(|v| v >= 1) =>
            {
                self.found = true
            }
            _ => {}
        }
        syn::visit::visit_expr_binary(self, b);
    }
    fn visit_expr_assign(&mut self, a: &'ast syn::ExprAssign) {
        // x = x / 2, lo = mid + 1, hi = mid
        let mut uses_half = false;
        struct Uses<'h>(&'h HashSet<String>, &'h mut bool);
        impl<'ast> Visit<'ast> for Uses<'_> {
            fn visit_expr_path(&mut self, p: &'ast syn::ExprPath) {
                if p.path.segments.len() == 1
                    && self.0.contains(&p.path.segments[0].ident.to_string())
                {
                    *self.1 = true;
                }
            }
        }
        Uses(self.half_vars, &mut uses_half).visit_expr(&a.right);
        if uses_half || halves_something(&a.right) {
            self.found = true;
        }
        syn::visit::visit_expr_assign(self, a);
    }
    fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
}

/// Quantas chamadas a si mesma uma execução faz, no caminho com mais delas:
/// sequências somam, `if`/`match` pegam o maior ramo.
struct SelfCount;

impl SelfCount {
    fn count_block(b: &Block, names: &[String]) -> u32 {
        b.stmts.iter().map(|s| Self::count_stmt(s, names)).sum()
    }

    fn count_stmt(s: &Stmt, names: &[String]) -> u32 {
        match s {
            Stmt::Local(l) => l.init.as_ref().map_or(0, |i| {
                Self::count(&i.expr, names)
                    + i.diverge.as_ref().map_or(0, |(_, e)| Self::count(e, names))
            }),
            Stmt::Expr(e, _) => Self::count(e, names),
            Stmt::Macro(m) => Self::count_macro(&m.mac, names),
            Stmt::Item(_) => 0,
        }
    }

    fn count_macro(m: &syn::Macro, names: &[String]) -> u32 {
        m.parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated)
            .map(|args| args.iter().map(|a| Self::count(a, names)).sum())
            .unwrap_or(0)
    }

    fn count(e: &Expr, names: &[String]) -> u32 {
        match e {
            Expr::If(i) => {
                let then = Self::count_block(&i.then_branch, names);
                let other = i
                    .else_branch
                    .as_ref()
                    .map_or(0, |(_, e)| Self::count(e, names));
                Self::count(&i.cond, names) + then.max(other)
            }
            Expr::Match(m) => {
                let arms = m
                    .arms
                    .iter()
                    .map(|a| Self::count(&a.body, names))
                    .max()
                    .unwrap_or(0);
                Self::count(&m.expr, names) + arms
            }
            Expr::Block(b) => Self::count_block(&b.block, names),
            Expr::Unsafe(b) => Self::count_block(&b.block, names),
            Expr::ForLoop(f) => Self::count_block(&f.body, names).min(1),
            Expr::While(w) => Self::count_block(&w.body, names).min(1),
            Expr::Loop(l) => Self::count_block(&l.body, names).min(1),
            Expr::Macro(m) => Self::count_macro(&m.mac, names),
            Expr::Closure(_) => 0,
            Expr::Call(c) => {
                let own = match &*c.func {
                    Expr::Path(p) if names.contains(&path_string(&p.path)) => 1,
                    _ => 0,
                };
                own + c.args.iter().map(|a| Self::count(a, names)).sum::<u32>()
            }
            Expr::MethodCall(mc) => {
                let own = u32::from(
                    matches!(&*mc.receiver, Expr::Path(p) if p.path.is_ident("self"))
                        && names.contains(&mc.method.to_string()),
                );
                own + Self::count(&mc.receiver, names)
                    + mc.args.iter().map(|a| Self::count(a, names)).sum::<u32>()
            }
            other => {
                // o resto: soma tudo que houver dentro
                struct All<'n>(&'n [String], u32);
                impl<'ast> Visit<'ast> for All<'_> {
                    fn visit_expr(&mut self, e: &'ast Expr) {
                        self.1 += SelfCount::count(e, self.0);
                    }
                }
                let mut all = All(names, 0);
                syn::visit::visit_expr(&mut all, other);
                all.1
            }
        }
    }
}

// ------------------------------------------------------------------ testes

#[cfg(test)]
mod tests {
    use super::*;

    fn time_of(code: &str, name: &str) -> (String, String) {
        let r = analyze(code);
        assert!(r.ok, "{:?}", r.error);
        let f = r
            .functions
            .iter()
            .find(|f| f.name == name)
            .unwrap_or_else(|| panic!("sem {name}"));
        (f.time.clone(), f.space.clone())
    }

    #[test]
    fn rotulos() {
        assert_eq!(Cost::ONE.label(), "O(1)");
        assert_eq!(Cost::NLOGN.label(), "O(n log n)");
        assert_eq!(
            Cost {
                poly: 2,
                log: 1,
                ..Cost::ONE
            }
            .label(),
            "O(n² log n)"
        );
        assert_eq!(
            Cost {
                exp: 2,
                ..Cost::ONE
            }
            .label(),
            "O(2ⁿ)"
        );
        assert_eq!(
            Cost {
                fact: true,
                poly: 1,
                ..Cost::ONE
            }
            .label(),
            "O(n · n!)"
        );
        assert_eq!(
            Cost {
                log: 2,
                ..Cost::ONE
            }
            .label(),
            "O(log² n)"
        );
    }

    #[test]
    fn lacos() {
        let code = r#"
            fn soma(v: &[i32]) -> i32 { let mut s = 0; for x in v { s += x; } s }
            fn pares(v: &[i32]) -> usize {
                let mut c = 0;
                for i in 0..v.len() { for j in i + 1..v.len() { if v[i] == v[j] { c += 1; } } }
                c
            }
            fn fixo() -> i32 { let mut s = 0; for i in 0..10 { s += i; } s }
            fn tres(n: usize) -> usize { let mut c = 0; for _ in 0..n { for _ in 0..n { for _ in 0..n { c += 1; } } } c }
        "#;
        assert_eq!(time_of(code, "soma").0, "O(n)");
        assert_eq!(time_of(code, "pares").0, "O(n²)");
        assert_eq!(time_of(code, "fixo").0, "O(1)");
        assert_eq!(time_of(code, "tres").0, "O(n³)");
    }

    #[test]
    fn while_que_divide() {
        let code = r#"
            fn busca(v: &[i32], alvo: i32) -> Option<usize> {
                let (mut lo, mut hi) = (0, v.len());
                while lo < hi {
                    let mid = (lo + hi) / 2;
                    if v[mid] < alvo { lo = mid + 1; } else if v[mid] > alvo { hi = mid; } else { return Some(mid); }
                }
                None
            }
            fn bits(mut n: u64) -> u32 { let mut c = 0; while n > 0 { c += 1; n /= 2; } c }
            fn conta(n: u64) -> u64 { let mut i = 0; while i < n { i += 1; } i }
        "#;
        assert_eq!(time_of(code, "busca").0, "O(log n)");
        assert_eq!(time_of(code, "bits").0, "O(log n)");
        assert_eq!(time_of(code, "conta").0, "O(n)");
    }

    #[test]
    fn biblioteca_padrao() {
        let code = r#"
            use std::collections::HashSet;
            fn ordena(mut v: Vec<i32>) -> Vec<i32> { v.sort(); v }
            fn dup_vec(v: &[i32]) -> bool {
                let mut vistos = Vec::new();
                for x in v { if vistos.contains(x) { return true; } vistos.push(*x); }
                false
            }
            fn dup_set(v: &[i32]) -> bool {
                let mut vistos = HashSet::new();
                for x in v { if !vistos.insert(*x) { return true; } }
                false
            }
            fn quadrados(v: &[i32]) -> i32 { v.iter().map(|x| x * x).sum() }
            fn copia(v: &[i32]) -> Vec<i32> { v.iter().filter(|x| **x > 0).cloned().collect() }
        "#;
        assert_eq!(time_of(code, "ordena").0, "O(n log n)");
        assert_eq!(time_of(code, "dup_vec"), ("O(n²)".into(), "O(n)".into()));
        assert_eq!(time_of(code, "dup_set"), ("O(n)".into(), "O(n)".into()));
        assert_eq!(time_of(code, "quadrados"), ("O(n)".into(), "O(1)".into()));
        assert_eq!(time_of(code, "copia"), ("O(n)".into(), "O(n)".into()));
    }

    #[test]
    fn recursao() {
        let code = r#"
            fn fib(n: u64) -> u64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }
            fn fat(n: u64) -> u64 { if n == 0 { 1 } else { n * fat(n - 1) } }
            fn merge_sort(v: &[i32]) -> Vec<i32> {
                if v.len() <= 1 { return v.to_vec(); }
                let mid = v.len() / 2;
                let a = merge_sort(&v[..mid]);
                let b = merge_sort(&v[mid..]);
                let mut out = Vec::with_capacity(v.len());
                let (mut i, mut j) = (0, 0);
                while i < a.len() && j < b.len() {
                    if a[i] <= b[j] { out.push(a[i]); i += 1; } else { out.push(b[j]); j += 1; }
                }
                out.extend_from_slice(&a[i..]);
                out.extend_from_slice(&b[j..]);
                out
            }
            fn busca(v: &[i32], alvo: i32, lo: usize, hi: usize) -> bool {
                if lo >= hi { return false; }
                let mid = (lo + hi) / 2;
                if v[mid] == alvo { true } else if v[mid] < alvo { busca(v, alvo, mid + 1, hi) } else { busca(v, alvo, lo, mid) }
            }
            fn permuta(v: &mut Vec<i32>, k: usize) {
                if k == v.len() { return; }
                for i in k..v.len() { v.swap(k, i); permuta(v, k + 1); v.swap(k, i); }
            }
        "#;
        assert_eq!(time_of(code, "fib"), ("O(2ⁿ)".into(), "O(n)".into()));
        assert_eq!(time_of(code, "fat"), ("O(n)".into(), "O(n)".into()));
        assert_eq!(
            time_of(code, "merge_sort"),
            ("O(n log n)".into(), "O(n)".into())
        );
        assert_eq!(
            time_of(code, "busca"),
            ("O(log n)".into(), "O(log n)".into())
        );
        assert_eq!(time_of(code, "permuta").0, "O(n!)");
    }

    #[test]
    fn quick_sort_pelo_pior_caso() {
        let code = r#"
            fn quick_sort(v: &mut [i32]) {
                if v.len() <= 1 { return; }
                let p = particao(v);
                quick_sort(&mut v[..p]);
                quick_sort(&mut v[p + 1..]);
            }
            fn particao(v: &mut [i32]) -> usize {
                let pivo = v[v.len() - 1];
                let mut i = 0;
                for j in 0..v.len() - 1 { if v[j] < pivo { v.swap(i, j); i += 1; } }
                let ultimo = v.len() - 1;
                v.swap(i, ultimo);
                i
            }
            fn soma(v: &[i32]) -> i32 { if v.is_empty() { 0 } else { v[0] + soma(&v[1..]) } }
        "#;
        assert_eq!(time_of(code, "quick_sort"), ("O(n²)".into(), "O(n)".into()));
        let r = analyze(code);
        let q = r.functions.iter().find(|f| f.name == "quick_sort").unwrap();
        let rec = q
            .reasons
            .iter()
            .find(|r| r.text.contains("pivô"))
            .expect("razão da recursão");
        assert!(rec.text.contains("em média, O(n log n)"), "{}", rec.text);
        assert_eq!(time_of(code, "soma").0, "O(n)");
    }

    #[test]
    fn chamadas_e_metodos() {
        let code = r#"
            struct Pilha { itens: Vec<i32> }
            impl Pilha {
                fn tem(&self, x: i32) -> bool { self.itens.contains(&x) }
                fn todos(&self, xs: &[i32]) -> bool { xs.iter().all(|x| self.tem(*x)) }
            }
            fn quad(v: &[i32]) -> usize { let mut c = 0; for x in v { c += conta(v, *x); } c }
            fn conta(v: &[i32], x: i32) -> usize { v.iter().filter(|y| **y == x).count() }
            fn matriz(n: usize) -> Vec<Vec<i32>> { vec![vec![0; n]; n] }
        "#;
        assert_eq!(time_of(code, "Pilha::tem").0, "O(n)");
        assert_eq!(time_of(code, "Pilha::todos").0, "O(n²)");
        assert_eq!(time_of(code, "quad").0, "O(n²)");
        assert_eq!(time_of(code, "matriz"), ("O(n²)".into(), "O(n²)".into()));
    }

    #[test]
    fn arvore() {
        let code = r#"
            struct No { v: i32, esq: Option<Box<No>>, dir: Option<Box<No>> }
            fn inserir(raiz: &mut Option<Box<No>>, v: i32) {
                match raiz {
                    None => *raiz = Some(Box::new(No { v, esq: None, dir: None })),
                    Some(no) => if v < no.v { inserir(&mut no.esq, v) } else { inserir(&mut no.dir, v) },
                }
            }
            fn tamanho(no: &Option<Box<No>>) -> usize {
                match no { None => 0, Some(n) => 1 + tamanho(&n.esq) + tamanho(&n.dir) }
            }
        "#;
        let r = analyze(code);
        let ins = r.functions.iter().find(|f| f.name == "inserir").unwrap();
        assert_eq!(ins.time, "O(n)");
        assert_eq!(
            ins.n_meaning.as_deref(),
            Some("n = tamanho da estrutura em raiz")
        );
        assert!(ins.reasons[0].text.contains("caminho só"));
        let tam = r.functions.iter().find(|f| f.name == "tamanho").unwrap();
        assert_eq!(tam.time, "O(n)");
        assert!(tam.reasons[0].text.contains("visitado uma vez"));
    }

    #[test]
    fn erro_de_sintaxe() {
        let r = analyze("fn main() { let x = ; }");
        assert!(!r.ok);
        let e = r.error.unwrap();
        assert_eq!(e.line, 1);
    }

    #[test]
    fn razoes_com_linha() {
        let code = "fn f(v: &[i32]) -> i32 {\n    let mut s = 0;\n    for x in v {\n        s += x;\n    }\n    s\n}\n";
        let r = analyze(code);
        let f = &r.functions[0];
        let laco = f
            .reasons
            .iter()
            .find(|r| r.line == 3)
            .expect("razão do laço");
        assert_eq!(laco.code, "for x in v");
        assert!(laco.dominant);
        assert_eq!(f.n_meaning.as_deref(), Some("n = tamanho de v"));
    }
}
