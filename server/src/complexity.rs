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
//! - **Várias variáveis**: cada parâmetro é um tamanho (n, m, k), e o que vem
//!   dele mede o mesmo tamanho (`let m = b.len()`). Laços aninhados sobre
//!   tamanhos diferentes dão n·m; um depois do outro, n + m. Um `while` que só
//!   desfaz o que o laço de fora avançou conta como O(1) por volta (amortizado).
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

/// Quantas variáveis de tamanho uma função pode ter (n, m, k).
pub const VARS: usize = 3;
/// Quantos termos uma soma guarda (`n² + m log m`); os menores saem.
const TERMS: usize = 4;

/// O crescimento numa variável x: `x^poly · log^log x`, vezes `base^x` ou `x!`.
/// A ordem dos campos é a ordem de crescimento (fatorial > exponencial > ...).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Growth {
    pub fact: bool,
    /// Base da exponencial (`2` em 2ⁿ); 0 quando não há.
    pub exp: u32,
    pub poly: u32,
    pub log: u32,
}

impl Growth {
    pub const ZERO: Growth = Growth {
        fact: false,
        exp: 0,
        poly: 0,
        log: 0,
    };

    fn times(self, o: Growth) -> Growth {
        Growth {
            fact: self.fact || o.fact,
            exp: self.exp.max(o.exp),
            poly: self.poly + o.poly,
            log: self.log + o.log,
        }
    }
}

/// Um termo: o produto do crescimento em cada variável (`n² · m`).
type Term = [Growth; VARS];

/// Um custo em notação O: a soma de termos que não se dominam (`n·m`,
/// `n + m`, `n log m`). Com uma variável só, é um termo só.
///
/// Os rótulos marcam cada variável com um caractere de uso privado
/// ([`var_mark`]); o relatório da função troca as marcas pelas letras
/// (n, m, k) e diz o que cada uma é.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    terms: [Term; TERMS],
    len: u8,
}

impl Default for Cost {
    fn default() -> Self {
        Cost::ONE
    }
}

const fn growth(poly: u32, log: u32) -> Growth {
    Growth {
        fact: false,
        exp: 0,
        poly,
        log,
    }
}

impl Cost {
    pub const ONE: Cost = Cost::single(0, Growth::ZERO);
    pub const LOG: Cost = Cost::single(0, growth(0, 1));
    pub const N: Cost = Cost::single(0, growth(1, 0));
    pub const NLOGN: Cost = Cost::single(0, growth(1, 1));

    /// Um crescimento numa variável só.
    pub const fn single(var: usize, g: Growth) -> Cost {
        let mut terms = [[Growth::ZERO; VARS]; TERMS];
        terms[0][var] = g;
        Cost { terms, len: 1 }
    }

    /// n na variável `var`.
    pub fn n_of(var: usize) -> Cost {
        Cost::single(var, growth(1, 0))
    }

    fn terms(&self) -> &[Term] {
        &self.terms[..self.len as usize]
    }

    /// Junta os termos: tira os repetidos e os dominados por outro (n some
    /// diante de n·m, mas fica ao lado de m), e ordena do maior ao menor.
    fn from_terms(mut list: Vec<Term>) -> Cost {
        list.sort();
        list.dedup();
        let all = list.clone();
        list.retain(|t| {
            !all
                .iter()
                .any(|o| o != t && (0..VARS).all(|i| t[i] <= o[i]))
        });
        if list.is_empty() {
            list.push([Growth::ZERO; VARS]);
        }
        list.sort_by(|a, b| (collapse(b), b).cmp(&(collapse(a), a)));
        list.truncate(TERMS);
        let mut terms = [[Growth::ZERO; VARS]; TERMS];
        for (i, t) in list.iter().enumerate() {
            terms[i] = *t;
        }
        Cost {
            terms,
            len: list.len() as u8,
        }
    }

    /// O que domina numa sequência: com uma variável, o maior dos dois; com
    /// variáveis diferentes, a soma (`n + m`).
    pub fn max(self, other: Cost) -> Cost {
        let mut list = self.terms().to_vec();
        list.extend_from_slice(other.terms());
        Cost::from_terms(list)
    }

    /// O produto (um custo repetido dentro de outro).
    pub fn times(self, other: Cost) -> Cost {
        let mut list = Vec::new();
        for a in self.terms() {
            for b in other.terms() {
                let mut t = [Growth::ZERO; VARS];
                for i in 0..VARS {
                    t[i] = a[i].times(b[i]);
                }
                list.push(t);
            }
        }
        Cost::from_terms(list)
    }

    pub fn is_one(self) -> bool {
        self == Cost::ONE
    }

    /// Um custo escrito na variável 0 (o n das constantes) passa para `var`.
    pub fn on(self, var: usize) -> Cost {
        let mut map = [0; VARS];
        map[0] = var;
        for (i, m) in map.iter_mut().enumerate().skip(1) {
            *m = i;
        }
        self.map_vars(map)
    }

    /// Troca as variáveis (as de quem é chamado pelas de quem chama). Duas que
    /// viram a mesma se multiplicam: n·m com n = m é n².
    pub fn map_vars(self, map: [usize; VARS]) -> Cost {
        let list = self
            .terms()
            .iter()
            .map(|t| {
                let mut out = [Growth::ZERO; VARS];
                for i in 0..VARS {
                    out[map[i]] = out[map[i]].times(t[i]);
                }
                out
            })
            .collect();
        Cost::from_terms(list)
    }

    /// Todos os termos deste custo aparecem em `total` (esta parte decide o total).
    pub fn within(self, total: Cost) -> bool {
        !self.is_one() && self.terms().iter().all(|t| total.terms().contains(t))
    }

    /// O maior crescimento na variável 0 entre os termos.
    fn top0(self) -> Growth {
        self.terms().iter().map(|t| t[0]).max().unwrap_or_default()
    }

    /// Muda o crescimento na variável 0 de cada termo.
    fn adjust0(self, f: impl Fn(Growth) -> Growth) -> Cost {
        let list = self
            .terms()
            .iter()
            .map(|t| {
                let mut t = *t;
                t[0] = f(t[0]);
                t
            })
            .collect();
        Cost::from_terms(list)
    }

    fn has_exp(self) -> bool {
        self.terms()
            .iter()
            .any(|t| t.iter().any(|g| g.fact || g.exp > 0))
    }

    /// `O(n² log n)`, `O(n·m)`, `O(n + m)`, `O(2ⁿ)`, `O(1)`, com as variáveis
    /// marcadas (ver [`resolve_vars`]).
    pub fn label(self) -> String {
        if self.is_one() {
            return "O(1)".into();
        }
        let parts: Vec<String> = self.terms().iter().map(term_label).collect();
        format!("O({})", parts.join(" + "))
    }

    /// A classe mais próxima da ferramenta Big-O (para a cor), contando todas
    /// as variáveis como uma só (n·m como n²).
    pub fn class(self) -> &'static str {
        let g = self.terms().iter().map(collapse).max().unwrap_or_default();
        if g.fact {
            "fact"
        } else if g.exp > 0 {
            "2n"
        } else if g.poly >= 3 {
            "n3"
        } else if g.poly == 2 {
            "n2"
        } else if g.poly == 1 && g.log > 0 {
            "nlogn"
        } else if g.poly == 1 {
            "n"
        } else if g.log > 0 {
            "log"
        } else {
            "1"
        }
    }
}

/// O termo como se todas as variáveis fossem a mesma.
fn collapse(t: &Term) -> Growth {
    t.iter().fold(Growth::ZERO, |acc, g| acc.times(*g))
}

fn term_label(t: &Term) -> String {
    let mut polys = Vec::new();
    let mut logs = Vec::new();
    let mut tails = Vec::new();
    for (i, g) in t.iter().enumerate() {
        let x = var_mark(i);
        if g.poly > 0 {
            let mut p = x.to_string();
            if g.poly > 1 {
                p.push_str(&superscript(g.poly));
            }
            polys.push(p);
        }
        if g.log > 0 {
            if g.log > 1 {
                logs.push(format!("log{} {x}", superscript(g.log)));
            } else {
                logs.push(format!("log {x}"));
            }
        }
        if g.fact {
            tails.push(format!("{x}!"));
        } else if g.exp > 0 {
            tails.push(format!("{}{}", g.exp, var_sup_mark(i)));
        }
    }
    let mut head = polys.join("·");
    if !logs.is_empty() {
        if !head.is_empty() {
            head.push(' ');
        }
        head.push_str(&logs.join(" "));
    }
    let mut parts = Vec::new();
    if !head.is_empty() {
        parts.push(head);
    }
    parts.extend(tails);
    if parts.is_empty() {
        "1".into()
    } else {
        parts.join(" · ")
    }
}

fn superscript(n: u32) -> String {
    const DIGITS: [char; 10] = ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'];
    n.to_string()
        .chars()
        .map(|c| DIGITS[c.to_digit(10).unwrap_or(0) as usize])
        .collect()
}

/// A marca da variável `i` nos textos, trocada pela letra no relatório.
fn var_mark(i: usize) -> char {
    char::from_u32(0xE000 + i as u32).unwrap_or('n')
}

/// A marca da variável `i` como expoente (2ⁿ).
fn var_sup_mark(i: usize) -> char {
    char::from_u32(0xE010 + i as u32).unwrap_or('ⁿ')
}

/// As letras e os expoentes de cada letra que uma variável pode ter.
const LETTERS: [(char, char); VARS] = [('n', 'ⁿ'), ('m', 'ᵐ'), ('k', 'ᵏ')];

/// Troca as marcas das variáveis pelas letras (`letters[i]` é a da variável i).
fn resolve_vars(text: &str, letters: &[(char, char); VARS]) -> String {
    text.chars()
        .map(|c| {
            let u = c as u32;
            if (0xE000..0xE000 + VARS as u32).contains(&u) {
                letters[(u - 0xE000) as usize].0
            } else if (0xE010..0xE010 + VARS as u32).contains(&u) {
                letters[(u - 0xE010) as usize].1
            } else {
                c
            }
        })
        .collect()
}

/// As variáveis marcadas num texto.
fn vars_in(text: &str, used: &mut [bool; VARS]) {
    for c in text.chars() {
        let u = c as u32;
        for (i, flag) in used.iter_mut().enumerate() {
            if u == 0xE000 + i as u32 || u == 0xE010 + i as u32 {
                *flag = true;
            }
        }
    }
}

/// Num texto fixo que fala de n (`"ordenar custa n log n"`), põe a marca da
/// variável `var` no lugar de cada n solto (e de ⁿ).
fn on_var(text: &str, var: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let alone = |j: Option<usize>| {
            j.and_then(|j| chars.get(j))
                .is_none_or(|c| !c.is_alphanumeric() && *c != '_' && *c != '`')
        };
        if c == 'n' && alone(i.checked_sub(1)) && alone(Some(i + 1)) {
            out.push(var_mark(var));
        } else if c == 'ⁿ' {
            out.push(var_sup_mark(var));
        } else {
            out.push(c);
        }
    }
    out
}

/// Para os testes e as mensagens fora de uma função: as marcas viram n, m, k.
pub fn plain(text: &str) -> String {
    resolve_vars(text, &LETTERS)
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

/// De onde vem uma variável de tamanho da função.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarSource {
    /// `&self`: o tamanho do que a struct guarda.
    Receiver,
    /// O parâmetro de índice i (sem contar o `self`).
    Arg(usize),
    /// As colunas do parâmetro i, uma matriz (`grade[0].len()`).
    Columns(usize),
}

/// Uma variável de tamanho (n, m, k): de qual parâmetro vem e o que significa.
#[derive(Clone, Debug)]
struct SizeVar {
    source: VarSource,
    name: String,
    /// `tamanho de v`, `valor de n`.
    meaning: String,
    number: bool,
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
    /// Nomes que medem uma variável de tamanho: os parâmetros e o que vem
    /// deles (`let n = v.len()` mede a variável de `v`).
    size_vars: HashMap<String, usize>,
    /// Numa matriz, a variável das colunas de cada variável de linhas.
    columns: HashMap<usize, usize>,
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
    /// Para cada laço em volta, as variáveis que ele avança de um passo fixo
    /// em cada volta (`j += 1`), fora dos laços de dentro.
    steps: Vec<HashSet<String>>,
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
    done: HashMap<String, (Summary, Vec<Reason>, Vec<SizeVar>)>,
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
        let (_, mut reasons, vars) = self.done[key].clone();
        let time = summary.time.label();
        let space = summary.space.label();
        let (letters, used) = self.letters(key);
        let mut meanings: Vec<(char, String)> = (0..VARS)
            .filter(|i| used[*i])
            .filter_map(|i| {
                let l = letters[i].0;
                match vars.get(i) {
                    Some(v) => Some((l, format!("{l} = {}", v.meaning))),
                    // sem parâmetros (o `main`): tudo é o mesmo n
                    None if i == 0 => Some((
                        l,
                        format!(
                            "{l} = tamanho dos dados que a função monta: sem parâmetros, todas as coleções dela contam como o mesmo {l}"
                        ),
                    )),
                    None => None,
                }
            })
            .collect();
        meanings.sort_by_key(|(l, _)| LETTERS.iter().position(|x| x.0 == *l));
        let n_meaning = (!meanings.is_empty()).then(|| {
            meanings
                .into_iter()
                .map(|(_, m)| m)
                .collect::<Vec<_>>()
                .join(", ")
        });
        for r in &mut reasons {
            r.text = resolve_vars(&r.text, &letters);
            r.cost = resolve_vars(&r.cost, &letters);
        }
        FnReport {
            name: item.key.clone(),
            line: item.line,
            end_line: item.end_line,
            time: resolve_vars(&time, &letters),
            time_class: summary.time.class(),
            space: resolve_vars(&space, &letters),
            space_class: summary.space.class(),
            n_meaning,
            reasons,
        }
    }

    /// As letras das variáveis de uma função já analisada e quais aparecem em
    /// algum custo. Um parâmetro número chamado n, m ou k fica com o próprio
    /// nome; as outras variáveis pegam as letras livres na ordem.
    fn letters(&self, key: &str) -> ([(char, char); VARS], [bool; VARS]) {
        let mut used = [false; VARS];
        let Some((summary, reasons, vars)) = self.done.get(key) else {
            return (LETTERS, used);
        };
        vars_in(&summary.time.label(), &mut used);
        vars_in(&summary.space.label(), &mut used);
        for r in reasons {
            vars_in(&r.text, &mut used);
            vars_in(&r.cost, &mut used);
        }
        let mut letters: [Option<(char, char)>; VARS] = [None; VARS];
        for (i, v) in vars.iter().enumerate().take(VARS) {
            if used[i] && v.number {
                letters[i] = LETTERS.iter().find(|l| v.name == l.0.to_string()).copied();
            }
        }
        for i in 0..VARS {
            if used[i] && letters[i].is_none() {
                letters[i] = LETTERS
                    .iter()
                    .find(|l| !letters.contains(&Some(**l)))
                    .copied();
            }
        }
        (std::array::from_fn(|i| letters[i].unwrap_or(LETTERS[i])), used)
    }

    /// As variáveis de tamanho de uma função, na ordem: o `self`, as coleções,
    /// as estruturas do código e os números (até três).
    fn size_vars_of(&self, sig: &syn::Signature) -> Vec<SizeVar> {
        let mut out = Vec::new();
        let (mut collections, mut structures, mut numbers) = (Vec::new(), Vec::new(), Vec::new());
        let mut index = 0;
        for arg in &sig.inputs {
            match arg {
                FnArg::Receiver(_) => out.push(SizeVar {
                    source: VarSource::Receiver,
                    name: "self".into(),
                    meaning: "tamanho de `self`".into(),
                    number: false,
                }),
                FnArg::Typed(pt) => {
                    if let Pat::Ident(pi) = &*pt.pat {
                        let name = pi.ident.to_string();
                        let source = VarSource::Arg(index);
                        match kind_of_type(&pt.ty) {
                            Some(Kind::Number) => numbers.push(SizeVar {
                                source,
                                meaning: format!("valor de `{name}`"),
                                name,
                                number: true,
                            }),
                            Some(_) if is_matrix(&pt.ty) => {
                                collections.push(SizeVar {
                                    source,
                                    meaning: format!("linhas de `{name}`"),
                                    name: name.clone(),
                                    number: false,
                                });
                                collections.push(SizeVar {
                                    source: VarSource::Columns(index),
                                    meaning: format!("colunas de `{name}`"),
                                    name: format!("{name}[..]"),
                                    number: false,
                                });
                            }
                            Some(_) => collections.push(SizeVar {
                                source,
                                meaning: format!("tamanho de `{name}`"),
                                name,
                                number: false,
                            }),
                            None if mentions_type(&pt.ty, &self.user_types) => {
                                structures.push(SizeVar {
                                    source,
                                    meaning: format!("tamanho da estrutura em `{name}`"),
                                    name,
                                    number: false,
                                })
                            }
                            None => {}
                        }
                    }
                    index += 1;
                }
            }
        }
        out.extend(collections);
        out.extend(structures);
        out.extend(numbers);
        out.truncate(VARS);
        out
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

    fn analyze_fn(&mut self, item: &FnItem) -> (Summary, Vec<Reason>, Vec<SizeVar>) {
        let mut state = FnState {
            key: item.key.clone(),
            self_names: item.self_names.clone(),
            space: Cost::ONE,
            ..FnState::default()
        };
        for arg in &item.sig.inputs {
            if let FnArg::Typed(pt) = arg
                && let Pat::Ident(pi) = &*pt.pat
                && let Some(kind) = kind_of_type(&pt.ty)
            {
                state.locals.insert(pi.ident.to_string(), kind);
            }
        }
        // n, m, k: os tamanhos que vêm dos parâmetros
        let vars = self.size_vars_of(&item.sig);
        for (i, v) in vars.iter().enumerate() {
            match v.source {
                VarSource::Columns(a) => {
                    if let Some(rows) = vars.iter().position(|r| r.source == VarSource::Arg(a)) {
                        state.columns.insert(rows, i);
                    }
                }
                _ => {
                    state.size_vars.insert(v.name.clone(), i);
                }
            }
        }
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
            // a recursão encolhe a variável 0 (o n da função)
            rec_reason = Some((first.line, on_var(&text, 0), time));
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
                "time" => cost.within(time),
                _ => cost.within(space_final),
            };
            reasons.push(r);
        }
        reasons.sort_by_key(|r| (r.line, r.kind != "time"));
        (Summary { time, space }, reasons, vars)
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
                // `let (n, m) = (a.len(), b.len())`
                if let (Pat::Tuple(pt), Expr::Tuple(et)) = (&local.pat, &*init.expr) {
                    for (p, e) in pt.elems.iter().zip(&et.elems) {
                        if let (Some(name), Some(var)) = (pat_name(p), self.var_of(e)) {
                            self.cur().size_vars.insert(name, var);
                        }
                    }
                }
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
                    // `let n = v.len()`, `let w = v.clone()`: medem a variável de v
                    if let Some(var) = self.var_of(&init.expr) {
                        self.cur().size_vars.insert(name.clone(), var);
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
                    let size = self.size_cost(&r.len);
                    self.space_reason(
                        e.span(),
                        size,
                        format!("array com {} elementos", short(size)),
                    );
                    elem.times(size)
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
        // `for linha in &grade`: cada linha mede as colunas
        if let (Some(name), Some(var)) = (pat_name(&f.pat), self.var_of_item(&f.expr)) {
            self.cur().size_vars.insert(name, var);
        }
        self.push_loop(iterations);
        self.cur().steps.push(step_vars(&f.body));
        let body = self.block(&f.body).max(per_item);
        self.cur().steps.pop();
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
        // as variáveis que a condição compara (`i < a.len() && j < b.len()`)
        let vars = cond.map(|c| self.compared_vars(c)).unwrap_or_default();
        let first = vars.first().copied().unwrap_or(0);
        // `while j > 0 && ... { j = falha[j - 1]; }` dentro de um laço que faz
        // `j += 1`: o while só desfaz o que o laço de fora avançou
        let amortized = cond.and_then(|c| {
            let outer = self.cur().steps.last()?;
            positive_tests(c)
                .into_iter()
                .find(|x| outer.contains(x) && !step_vars_deep(body).contains(x))
        });
        let (iterations, text) = if let Some(x) = &amortized {
            (
                Cost::ONE,
                format!(
                    "`{word}` que faz `{x}` voltar: o laço de fora avança `{x}` um passo por volta, então, somando tudo, o `{word}` não volta mais vezes do que o laço de fora avançou (análise amortizada). Em média, O(1) por volta do laço de fora"
                ),
            )
        } else if finder.found {
            (
                Cost::LOG.on(first),
                on_var(
                    &format!("`{word}` que divide (ou dobra) uma variável a cada volta: log n voltas"),
                    first,
                ),
            )
        } else if let Some(Expr::Let(l)) = cond
            && let Expr::MethodCall(mc) = &*l.expr
            && matches!(
                mc.method.to_string().as_str(),
                "pop" | "pop_front" | "pop_back" | "next"
            )
        {
            let var = self.var_or_n(&mc.receiver);
            (
                Cost::n_of(var),
                on_var(&format!("`{word} let` que esvazia uma coleção: até n voltas"), var),
            )
        } else if vars.len() >= 2 {
            // cada volta avança um dos índices (a intercalação do merge)
            let total = vars
                .iter()
                .fold(Cost::ONE, |acc, v| acc.max(Cost::n_of(*v)));
            let label = short(total);
            (
                total,
                format!("`{word}` que avança enquanto as duas condições valem: até {label} voltas"),
            )
        } else if vars.len() == 1 {
            (
                Cost::n_of(first),
                on_var(&format!("`{word}` limitado por um tamanho da entrada: até n voltas"), first),
            )
        } else {
            (
                Cost::n_of(first),
                on_var(&format!("`{word}` sem um limite fixo: assumindo até n voltas"), first),
            )
        };
        let total = self.cur().mult().times(iterations);
        let text = if self.cur().mult().is_one() || amortized.is_some() {
            text
        } else {
            format!("{text}, dentro de outro laço: {} no total", total.label())
        };
        self.reason(span, "time", total, text);
        self.push_loop(iterations);
        self.cur().steps.push(step_vars(body));
        let body_cost = self.block(body).max(cond_cost);
        self.cur().steps.pop();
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
                let size = if constant {
                    Cost::ONE
                } else {
                    Cost::n_of(self.var_or_n(e))
                };
                (size, text)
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
                    let var = self.var_or_n(e);
                    (
                        Cost::n_of(var),
                        format!("laço sobre os {} elementos de `{name}`", var_mark(var)),
                    )
                }
            }
            _ => (Cost::n_of(self.var_or_n(e)), format!("laço sobre `{}`", tokens(e))),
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
                    Some(key) => self.callee_cost(&key, e.span(), None, &[]),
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

    /// As variáveis de quem é chamado passam a ser as de quem chama, pelos
    /// argumentos: `conta(v, x)` mede o n de `conta` com o tamanho de `v`.
    /// O que não dá para ligar vira o n de quem chama.
    fn callee_vars(&self, key: &str, recv: Option<&Expr>, args: &[&Expr]) -> [usize; VARS] {
        let mut map = [0; VARS];
        let Some(item) = self.items.get(key) else {
            return map;
        };
        let has_self = matches!(item.sig.inputs.first(), Some(FnArg::Receiver(_)));
        // `Tipo::metodo(&x, ...)`: o primeiro argumento é o self
        let (recv, args) = match (recv, args.split_first()) {
            (None, Some((first, rest))) if has_self => (Some(*first), rest),
            _ => (recv, args),
        };
        for (i, v) in self.size_vars_of(&item.sig).iter().enumerate() {
            map[i] = match v.source {
                VarSource::Receiver => recv.and_then(|e| self.var_of(e)),
                VarSource::Arg(a) => args.get(a).and_then(|e| self.var_of(e)),
                VarSource::Columns(a) => args.get(a).and_then(|e| self.var_of_item(e)),
            }
            .unwrap_or(0);
        }
        map
    }

    /// Custo de chamar uma função do código (com a razão).
    fn callee_cost(
        &mut self,
        key: &str,
        span: Span,
        recv: Option<&Expr>,
        args: &[&Expr],
    ) -> Cost {
        if self.in_progress.contains(key) {
            self.time_reason(
                span,
                Cost::ONE,
                format!("`{key}` chama de volta a função atual (recursão mútua): não estimado"),
            );
            return Cost::ONE;
        }
        let own = self.summary(key);
        let map = self.callee_vars(key, recv, args);
        let s = Summary {
            time: own.time.map_vars(map),
            space: own.space.map_vars(map),
        };
        if !s.time.is_one() {
            // dois tamanhos de quem é chamado que aqui são o mesmo (n·m vira n²)
            let (letters, used) = self.letters(key);
            let merged: Vec<usize> = (0..VARS).filter(|i| used[*i]).map(|i| map[i]).collect();
            let mut distinct = merged.clone();
            distinct.sort();
            distinct.dedup();
            let text = if distinct.len() < merged.len() {
                format!(
                    "chama `{key}`, que custa {} com os tamanhos dela; aqui eles vêm do mesmo tamanho, então custa {}",
                    resolve_vars(&own.time.label(), &letters),
                    s.time.label()
                )
            } else {
                format!("chama `{key}`, que custa {}", s.time.label())
            };
            self.time_reason(span, s.time, text);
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
            let list: Vec<&Expr> = c.args.iter().collect();
            return args.max(self.callee_cost(&key, c.span(), None, &list));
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
        if last == "with_capacity"
            && let Some(a) = c.args.first()
            && !is_const_expr(a)
        {
            let size = self.size_cost(a);
            self.space_reason(
                c.span(),
                size,
                format!("reserva espaço para {} elementos", short(size)),
            );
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
                    format!("`.collect()` monta uma coleção com {} itens", short(chain.size)),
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
            let list: Vec<&Expr> = mc.args.iter().collect();
            return base.max(self.callee_cost(&key, mc.span(), Some(&mc.receiver), &list));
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
            let var = self.var_or_n(&mc.receiver);
            self.space_reason(
                span,
                Cost::n_of(var),
                format!("`.{method}()` faz uma cópia com {} itens", var_mark(var)),
            );
        }

        match std_cost(&method, kind) {
            Some((cost, why)) => {
                // `a.extend_from_slice(&b)` passa pelos itens de b
                let measured = match method.as_str() {
                    "extend" | "extend_from_slice" | "append" => mc.args.first(),
                    _ => None,
                };
                let var = measured
                    .and_then(|a| self.var_of(a))
                    .unwrap_or_else(|| self.var_or_n(&mc.receiver));
                let cost = cost.on(var);
                let why = on_var(why, var);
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
                let var = self.var_or_n(&mc.receiver);
                let times = match method.as_str() {
                    m if m.starts_with("sort") => Cost::NLOGN.on(var),
                    "retain" | "dedup_by" | "dedup_by_key" | "binary_search_by" => Cost::n_of(var),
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
                // vec![vec![0; m]; n]
                let inner = match &elem {
                    Expr::Macro(m) if m.mac.path.is_ident("vec") => {
                        match m.mac.parse_body_with(parse_vec_repeat) {
                            Ok((_, l)) if !is_const_expr(&l) => self.size_cost(&l),
                            _ => Cost::ONE,
                        }
                    }
                    _ => Cost::ONE,
                };
                let size = self.size_cost(&len).times(inner);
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

    /// Qual variável de tamanho uma expressão mede: `v.len()`, `n - 1`,
    /// `0..m`, `self.itens`, `&a[..]`. `None` quando não dá para dizer.
    fn var_of(&self, e: &Expr) -> Option<usize> {
        let st = self.stack.last()?;
        match e {
            Expr::Path(p) if p.path.segments.len() == 1 => {
                st.size_vars.get(&p.path.segments[0].ident.to_string()).copied()
            }
            Expr::Field(f) => self.var_of(&f.base),
            Expr::MethodCall(mc) => self.var_of(&mc.receiver),
            // uma linha de uma matriz mede as colunas
            Expr::Index(i) => self.var_of_item(&i.expr).or_else(|| self.var_of(&i.expr)),
            Expr::Binary(b) => self.var_of(&b.left).or_else(|| self.var_of(&b.right)),
            Expr::Unary(u) => self.var_of(&u.expr),
            Expr::Paren(p) => self.var_of(&p.expr),
            Expr::Group(g) => self.var_of(&g.expr),
            Expr::Reference(r) => self.var_of(&r.expr),
            Expr::Cast(c) => self.var_of(&c.expr),
            Expr::Try(t) => self.var_of(&t.expr),
            Expr::Range(r) => r
                .end
                .as_deref()
                .and_then(|e| self.var_of(e))
                .or_else(|| r.start.as_deref().and_then(|e| self.var_of(e))),
            Expr::Call(c) => c.args.iter().find_map(|a| self.var_of(a)),
            Expr::Macro(m) if m.mac.path.is_ident("vec") => m
                .mac
                .parse_body_with(parse_vec_repeat)
                .ok()
                .and_then(|(_, len)| self.var_of(&len)),
            _ => None,
        }
    }

    /// Se `e` é uma matriz, a variável das colunas (o tamanho de cada item).
    fn var_of_item(&self, e: &Expr) -> Option<usize> {
        let var = self.var_of(e)?;
        self.stack.last()?.columns.get(&var).copied()
    }

    /// O tamanho que uma expressão dá, como custo: `a.len() + b.len()` é
    /// n + m, `n * m` é n·m, `m + 1` é m.
    fn size_cost(&self, e: &Expr) -> Cost {
        match strip(e) {
            Expr::Binary(b) if matches!(b.op, BinOp::Add(_) | BinOp::Mul(_)) => {
                let parts: Vec<Cost> = [&*b.left, &*b.right]
                    .into_iter()
                    .filter(|x| !is_const_expr(x))
                    .map(|x| self.size_cost(x))
                    .collect();
                match (parts.as_slice(), &b.op) {
                    ([a, c], BinOp::Mul(_)) => a.times(*c),
                    ([a, c], _) => a.max(*c),
                    ([a], _) => *a,
                    _ => Cost::ONE,
                }
            }
            e => Cost::n_of(self.var_or_n(e)),
        }
    }

    /// A variável que a expressão mede; sem saber, o n da função.
    fn var_or_n(&self, e: &Expr) -> usize {
        self.var_of(e).unwrap_or(0)
    }

    /// As variáveis com que uma condição compara (`i < n && j < m`: n e m).
    fn compared_vars(&self, cond: &Expr) -> Vec<usize> {
        struct Find<'s, 'a> {
            an: &'s Analyzer<'a>,
            vars: Vec<usize>,
        }
        impl<'ast> Visit<'ast> for Find<'_, '_> {
            fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
                if matches!(
                    b.op,
                    BinOp::Lt(_) | BinOp::Le(_) | BinOp::Gt(_) | BinOp::Ge(_) | BinOp::Ne(_)
                ) {
                    // `texto[i] != padrao[j]` compara itens, não um limite
                    let bound = |e: &Expr| match strip(e) {
                        Expr::Index(_) => None,
                        e => self.an.var_of(e),
                    };
                    let v = bound(&b.right).or_else(|| bound(&b.left));
                    if let Some(v) = v
                        && !self.vars.contains(&v)
                    {
                        self.vars.push(v);
                    }
                }
                syn::visit::visit_expr_binary(self, b);
            }
        }
        let mut f = Find {
            an: self,
            vars: Vec::new(),
        };
        f.visit_expr(cond);
        f.vars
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
            let p = f.top0().poly as f64;
            let fexp = f.has_exp();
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
                (Cost::single(0, growth(up, 0)), how)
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
            let time = f.adjust0(|g| Growth {
                fact: true,
                poly: g.poly.saturating_sub(1),
                ..g
            });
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
            let time = f.times(Cost::single(
                0,
                Growth {
                    exp: a,
                    ..Growth::ZERO
                },
            ));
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

/// `&[Vec<T>]`, `Vec<Vec<T>>`, `[[T; N]; M]`: uma coleção de sequências.
fn is_matrix(ty: &Type) -> bool {
    let seq = |t: &Type| kind_of_type(t).is_some_and(Kind::sequence);
    match ty {
        Type::Reference(r) => is_matrix(&r.elem),
        Type::Paren(p) => is_matrix(&p.elem),
        Type::Slice(s) => seq(&s.elem),
        Type::Array(a) => seq(&a.elem),
        Type::Path(tp) => {
            let Some(last) = tp.path.segments.last() else {
                return false;
            };
            if !matches!(last.ident.to_string().as_str(), "Vec" | "VecDeque") {
                return false;
            }
            match &last.arguments {
                syn::PathArguments::AngleBracketed(ab) => matches!(
                    ab.args.first(),
                    Some(syn::GenericArgument::Type(t)) if seq(t)
                ),
                _ => false,
            }
        }
        _ => false,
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

/// Tira parênteses, referências e conversões: `(&v[i])` é `v[i]`.
fn strip(e: &Expr) -> &Expr {
    match e {
        Expr::Paren(p) => strip(&p.expr),
        Expr::Group(g) => strip(&g.expr),
        Expr::Reference(r) => strip(&r.expr),
        Expr::Cast(c) => strip(&c.expr),
        e => e,
    }
}

/// Variáveis que um bloco avança de um passo fixo (`j += 1`, `j = j + 1`).
/// Com `deep`, olha também dentro dos laços de dentro.
fn steps_in(block: &Block, deep: bool) -> HashSet<String> {
    struct Find {
        deep: bool,
        out: HashSet<String>,
    }
    impl Find {
        fn add(&mut self, target: &Expr) {
            if let Expr::Path(p) = strip(target)
                && p.path.segments.len() == 1
            {
                self.out.insert(p.path.segments[0].ident.to_string());
            }
        }
    }
    impl<'ast> Visit<'ast> for Find {
        fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
            if matches!(b.op, BinOp::AddAssign(_)) && lit_u32(&b.right).is_some() {
                self.add(&b.left);
            }
            syn::visit::visit_expr_binary(self, b);
        }
        fn visit_expr_assign(&mut self, a: &'ast syn::ExprAssign) {
            if let Expr::Binary(b) = strip(&a.right)
                && matches!(b.op, BinOp::Add(_))
                && lit_u32(&b.right).is_some()
                && quote_tokens(&b.left) == quote_tokens(&a.left)
            {
                self.add(&a.left);
            }
            syn::visit::visit_expr_assign(self, a);
        }
        fn visit_expr_for_loop(&mut self, f: &'ast syn::ExprForLoop) {
            if self.deep {
                syn::visit::visit_expr_for_loop(self, f);
            }
        }
        fn visit_expr_while(&mut self, w: &'ast syn::ExprWhile) {
            if self.deep {
                syn::visit::visit_expr_while(self, w);
            }
        }
        fn visit_expr_loop(&mut self, l: &'ast syn::ExprLoop) {
            if self.deep {
                syn::visit::visit_expr_loop(self, l);
            }
        }
        fn visit_expr_closure(&mut self, _: &'ast syn::ExprClosure) {}
    }
    let mut f = Find {
        deep,
        out: HashSet::new(),
    };
    f.visit_block(block);
    f.out
}

fn step_vars(block: &Block) -> HashSet<String> {
    steps_in(block, false)
}

fn step_vars_deep(block: &Block) -> HashSet<String> {
    steps_in(block, true)
}

/// Variáveis que a condição exige positivas (`j > 0`, `j != 0`, `0 < j`).
fn positive_tests(cond: &Expr) -> Vec<String> {
    struct Find(Vec<String>);
    impl<'ast> Visit<'ast> for Find {
        fn visit_expr_binary(&mut self, b: &'ast syn::ExprBinary) {
            let zero = |e: &Expr| lit_u32(e) == Some(0);
            let name = |e: &Expr| match strip(e) {
                Expr::Path(p) if p.path.segments.len() == 1 => {
                    Some(p.path.segments[0].ident.to_string())
                }
                _ => None,
            };
            let found = match b.op {
                BinOp::Gt(_) | BinOp::Ne(_) if zero(&b.right) => name(&b.left),
                BinOp::Lt(_) | BinOp::Ne(_) if zero(&b.left) => name(&b.right),
                _ => None,
            };
            if let Some(n) = found {
                self.0.push(n);
            }
            syn::visit::visit_expr_binary(self, b);
        }
    }
    let mut f = Find(Vec::new());
    f.visit_expr(cond);
    f.0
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
        let l = |c: Cost| plain(&c.label());
        let g = |fact, exp, poly, log| Growth {
            fact,
            exp,
            poly,
            log,
        };
        assert_eq!(l(Cost::ONE), "O(1)");
        assert_eq!(l(Cost::NLOGN), "O(n log n)");
        assert_eq!(l(Cost::single(0, g(false, 0, 2, 1))), "O(n² log n)");
        assert_eq!(l(Cost::single(0, g(false, 2, 0, 0))), "O(2ⁿ)");
        assert_eq!(l(Cost::single(0, g(true, 0, 1, 0))), "O(n · n!)");
        assert_eq!(l(Cost::single(0, g(false, 0, 0, 2))), "O(log² n)");
        // duas variáveis
        let n = Cost::n_of(0);
        let m = Cost::n_of(1);
        assert_eq!(l(n.times(m)), "O(n·m)");
        assert_eq!(l(n.max(m)), "O(n + m)");
        assert_eq!(l(n.times(Cost::LOG.on(1))), "O(n log m)");
        assert_eq!(l(n.times(n).max(m)), "O(n² + m)");
        // n some diante de n·m; n·m com m = n é n²
        assert_eq!(l(n.max(n.times(m))), "O(n·m)");
        assert_eq!(l(n.times(m).map_vars([0, 0, 2])), "O(n²)");
        assert_eq!(n.times(m).class(), "n2");
        assert_eq!(on_var("ordenar custa n log n", 1), "ordenar custa \u{e001} log \u{e001}");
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
        // os itens da pilha e os de xs são tamanhos diferentes
        assert_eq!(time_of(code, "Pilha::todos").0, "O(n·m)");
        let r = analyze(code);
        let todos = r.functions.iter().find(|f| f.name == "Pilha::todos").unwrap();
        assert_eq!(
            todos.n_meaning.as_deref(),
            Some("n = tamanho de `self`, m = tamanho de `xs`")
        );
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
            Some("n = tamanho da estrutura em `raiz`")
        );
        assert!(ins.reasons[0].text.contains("caminho só"));
        let tam = r.functions.iter().find(|f| f.name == "tamanho").unwrap();
        assert_eq!(tam.time, "O(n)");
        assert!(tam.reasons[0].text.contains("visitado uma vez"));
    }

    #[test]
    fn duas_variaveis() {
        let code = r#"
            fn pares(a: &[i32], b: &[i32]) -> usize {
                let mut c = 0;
                for x in a { for y in b { if x == y { c += 1; } } }
                c
            }
            fn em_sequencia(a: &[i32], b: &[i32]) -> i32 {
                let mut s = 0;
                for x in a { s += x; }
                for y in b { s += y; }
                s
            }
            fn em_comum(a: &[i32], b: &[i32]) -> usize {
                a.iter().filter(|x| b.binary_search(x).is_ok()).count()
            }
            fn ordena_os_dois(mut a: Vec<i32>, mut b: Vec<i32>) { a.sort(); b.sort(); }
            fn tabela(a: &[u8], b: &[u8]) -> usize {
                let (n, m) = (a.len(), b.len());
                let dp = vec![vec![0; m + 1]; n + 1];
                dp[n][m]
            }
            fn grade(g: &[Vec<char>]) -> usize {
                let mut c = 0;
                for linha in g { for x in linha { if *x == '#' { c += 1; } } }
                c
            }
            fn chama(a: &[i32], b: &[i32]) -> usize { let mut c = 0; for x in a { c += conta(b, *x); } c }
            fn conta(v: &[i32], x: i32) -> usize { v.iter().filter(|y| **y == x).count() }
            fn numeros(linhas: usize, colunas: usize) -> usize { let mut c = 0; for _ in 0..linhas { for _ in 0..colunas { c += 1; } } c }
        "#;
        assert_eq!(time_of(code, "pares").0, "O(n·m)");
        assert_eq!(time_of(code, "em_sequencia").0, "O(n + m)");
        assert_eq!(time_of(code, "em_comum").0, "O(n log m)");
        assert_eq!(time_of(code, "ordena_os_dois").0, "O(n log n + m log m)");
        assert_eq!(time_of(code, "tabela"), ("O(n·m)".into(), "O(n·m)".into()));
        assert_eq!(time_of(code, "grade").0, "O(n·m)");
        assert_eq!(time_of(code, "chama").0, "O(n·m)");
        assert_eq!(time_of(code, "numeros").0, "O(n·m)");
        let r = analyze(code);
        let meaning = |name: &str| {
            r.functions
                .iter()
                .find(|f| f.name == name)
                .and_then(|f| f.n_meaning.clone())
        };
        assert_eq!(
            meaning("grade").as_deref(),
            Some("n = linhas de `g`, m = colunas de `g`")
        );
        assert_eq!(
            meaning("numeros").as_deref(),
            Some("n = valor de `linhas`, m = valor de `colunas`")
        );
        // só o b entra na conta: ele vira o n
        let code = "fn f(a: &[i32], b: &[i32]) -> i32 { b.iter().sum() }";
        assert_eq!(time_of(code, "f").0, "O(n)");
        let r = analyze(code);
        assert_eq!(r.functions[0].n_meaning.as_deref(), Some("n = tamanho de `b`"));
    }

    #[test]
    fn main_e_tamanhos_juntados() {
        let code = r#"
            fn pares(a: &[i32], b: &[i32]) -> usize {
                let mut c = 0;
                for x in a { for y in b { if x == y { c += 1; } } }
                c
            }
            fn main() {
                let v: Vec<i32> = (0..10).collect();
                let w: Vec<i32> = (0..5).collect();
                println!("{}", pares(&v, &w));
            }
        "#;
        let r = analyze(code);
        let main = r.functions.iter().find(|f| f.name == "main").unwrap();
        assert_eq!(main.time, "O(n²)");
        assert!(
            main.n_meaning.as_deref().unwrap().contains("sem parâmetros"),
            "{:?}",
            main.n_meaning
        );
        let call = main
            .reasons
            .iter()
            .find(|r| r.text.contains("pares"))
            .unwrap();
        assert!(
            call.text.contains("custa O(n·m) com os tamanhos dela") && call.text.ends_with("O(n²)"),
            "{}",
            call.text
        );
    }

    #[test]
    fn while_amortizado() {
        let code = r#"
            fn kmp(texto: &[char], padrao: &[char], falha: &[usize]) -> bool {
                let mut j = 0;
                for i in 0..texto.len() {
                    while j > 0 && texto[i] != padrao[j] { j = falha[j - 1]; }
                    if texto[i] == padrao[j] { j += 1; }
                    if j == padrao.len() { return true; }
                }
                false
            }
            fn intercala(a: &[i32], b: &[i32]) -> Vec<i32> {
                let mut out = Vec::with_capacity(a.len() + b.len());
                let (mut i, mut j) = (0, 0);
                while i < a.len() && j < b.len() {
                    if a[i] <= b[j] { out.push(a[i]); i += 1; } else { out.push(b[j]); j += 1; }
                }
                out
            }
        "#;
        assert_eq!(time_of(code, "kmp").0, "O(n)");
        let r = analyze(code);
        let kmp = r.functions.iter().find(|f| f.name == "kmp").unwrap();
        assert!(kmp.reasons.iter().any(|r| r.text.contains("amortizada")));
        assert_eq!(
            time_of(code, "intercala"),
            ("O(n + m)".into(), "O(n + m)".into())
        );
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
        assert_eq!(f.n_meaning.as_deref(), Some("n = tamanho de `v`"));
    }
}
