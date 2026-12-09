//! Testador de regex com o crate `regex` de verdade (`POST /api/regex`).
//!
//! Devolve as correspondências com os grupos, o texto com a substituição, os
//! erros com a posição no padrão e uma explicação da estrutura do padrão, a
//! partir da árvore do `regex-syntax`. Posições saem em unidades UTF-16 (as do
//! JavaScript), não em bytes: assim o destaque cai no lugar certo mesmo com
//! acentos e emoji.

use regex::RegexBuilder;
use regex_syntax::ast::{
    self, AssertionKind, Ast, ClassPerlKind, ClassUnicodeKind, GroupKind, RepetitionKind,
    RepetitionRange,
};
use serde::{Deserialize, Serialize};

/// Mais que isso e a resposta para de listar (o texto pode ter milhares).
pub const MAX_MATCHES: usize = 1000;

#[derive(Debug, Default, Deserialize)]
pub struct RegexFlags {
    /// `i`: maiúsculas e minúsculas iguais.
    #[serde(default)]
    pub case_insensitive: bool,
    /// `m`: `^` e `$` valem no começo e no fim de cada linha.
    #[serde(default)]
    pub multi_line: bool,
    /// `s`: `.` também casa com `\n`.
    #[serde(default)]
    pub dot_matches_new_line: bool,
    /// `x`: espaços e comentários `#` no padrão são ignorados.
    #[serde(default)]
    pub ignore_whitespace: bool,
    /// `U`: inverte guloso e preguiçoso.
    #[serde(default)]
    pub swap_greed: bool,
}

#[derive(Debug, Deserialize)]
pub struct RegexRequest {
    pub pattern: String,
    pub text: String,
    #[serde(default)]
    pub flags: RegexFlags,
    /// Se vier, a resposta traz `replaced` (`replace_all`, com `$1` e `${nome}`).
    #[serde(default)]
    pub replacement: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Group {
    pub index: usize,
    pub name: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct Capture {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, Serialize)]
pub struct Match {
    pub start: usize,
    pub end: usize,
    pub text: String,
    /// Um por grupo (o 0 é a correspondência inteira); `None` se o grupo não participou.
    pub captures: Vec<Option<Capture>>,
}

#[derive(Debug, Serialize)]
pub struct Explained {
    pub depth: usize,
    pub text: String,
    /// Trecho do padrão (UTF-16).
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum RegexResponse {
    Ok {
        groups: Vec<Group>,
        matches: Vec<Match>,
        truncated: bool,
        replaced: Option<String>,
        explanation: Vec<Explained>,
    },
    Error {
        message: String,
        /// Onde está o erro no padrão (UTF-16), quando o parser sabe.
        start: Option<usize>,
        end: Option<usize>,
    },
}

/// Offset em bytes → offset em unidades UTF-16.
fn utf16(text: &str, byte: usize) -> usize {
    text[..byte.min(text.len())].encode_utf16().count()
}

pub fn run(req: &RegexRequest) -> RegexResponse {
    let f = &req.flags;
    let built = RegexBuilder::new(&req.pattern)
        .case_insensitive(f.case_insensitive)
        .multi_line(f.multi_line)
        .dot_matches_new_line(f.dot_matches_new_line)
        .ignore_whitespace(f.ignore_whitespace)
        .swap_greed(f.swap_greed)
        .build();
    let re = match built {
        Ok(re) => re,
        Err(err) => return error(req, err),
    };

    let groups = re
        .capture_names()
        .enumerate()
        .map(|(index, name)| Group {
            index,
            name: name.map(str::to_string),
        })
        .collect();
    let text = &req.text;
    let mut matches = Vec::new();
    let mut truncated = false;
    for caps in re.captures_iter(text) {
        if matches.len() == MAX_MATCHES {
            truncated = true;
            break;
        }
        let whole = caps.get(0).expect("o grupo 0 sempre existe");
        matches.push(Match {
            start: utf16(text, whole.start()),
            end: utf16(text, whole.end()),
            text: whole.as_str().to_string(),
            captures: caps
                .iter()
                .map(|c| {
                    c.map(|m| Capture {
                        start: utf16(text, m.start()),
                        end: utf16(text, m.end()),
                        text: m.as_str().to_string(),
                    })
                })
                .collect(),
        });
    }
    let replaced = req
        .replacement
        .as_ref()
        .map(|r| re.replace_all(text, r.as_str()).into_owned());

    let mut parser = ast::parse::ParserBuilder::new()
        .ignore_whitespace(f.ignore_whitespace)
        .build();
    let explanation = parser
        .parse(&req.pattern)
        .map(|tree| {
            let mut out = Vec::new();
            explain(&tree, &req.pattern, 0, &mut out);
            out
        })
        .unwrap_or_default();
    RegexResponse::Ok {
        groups,
        matches,
        truncated,
        replaced,
        explanation,
    }
}

/// Erro de compilação: a mensagem do crate e, se o parser souber, onde está.
fn error(req: &RegexRequest, err: regex::Error) -> RegexResponse {
    let mut parser = ast::parse::ParserBuilder::new()
        .ignore_whitespace(req.flags.ignore_whitespace)
        .build();
    let span = match parser.parse(&req.pattern) {
        Err(e) => Some(*e.span()),
        Ok(tree) => {
            // A árvore é válida, mas a tradução falhou (ex.: classe Unicode que não existe).
            let mut translator = regex_syntax::hir::translate::Translator::new();
            translator
                .translate(&req.pattern, &tree)
                .err()
                .map(|e| *e.span())
        }
    };
    RegexResponse::Error {
        message: err.to_string(),
        start: span.map(|s| utf16(&req.pattern, s.start.offset)),
        end: span.map(|s| utf16(&req.pattern, s.end.offset)),
    }
}

fn push(out: &mut Vec<Explained>, pattern: &str, depth: usize, span: &ast::Span, text: String) {
    out.push(Explained {
        depth,
        text,
        start: utf16(pattern, span.start.offset),
        end: utf16(pattern, span.end.offset),
    });
}

fn char_name(c: char) -> String {
    match c {
        ' ' => "um espaço".into(),
        '\n' => "uma quebra de linha".into(),
        '\t' => "um tab".into(),
        '\r' => "um retorno de carro".into(),
        c => format!("o caractere \"{c}\""),
    }
}

/// Explica um nó e seus filhos, em ordem, com a profundidade para recuo.
fn explain(node: &Ast, pattern: &str, depth: usize, out: &mut Vec<Explained>) {
    match node {
        Ast::Empty(_) => {}
        Ast::Flags(f) => push(
            out,
            pattern,
            depth,
            &f.span,
            format!(
                "liga ou desliga flags daqui para frente: {}",
                &pattern[f.span.start.offset..f.span.end.offset]
            ),
        ),
        Ast::Literal(l) => push(out, pattern, depth, &l.span, char_name(l.c)),
        Ast::Dot(span) => push(
            out,
            pattern,
            depth,
            span,
            "qualquer caractere (menos \\n, a não ser com a flag s)".into(),
        ),
        Ast::Assertion(a) => {
            let text = match a.kind {
                AssertionKind::StartLine => "começo do texto (de cada linha, com a flag m)",
                AssertionKind::EndLine => "fim do texto (de cada linha, com a flag m)",
                AssertionKind::StartText => "começo do texto",
                AssertionKind::EndText => "fim do texto",
                AssertionKind::WordBoundary => "fronteira de palavra",
                AssertionKind::NotWordBoundary => "não é fronteira de palavra",
                AssertionKind::WordBoundaryStart | AssertionKind::WordBoundaryStartAngle => {
                    "começo de palavra"
                }
                AssertionKind::WordBoundaryEnd | AssertionKind::WordBoundaryEndAngle => {
                    "fim de palavra"
                }
                AssertionKind::WordBoundaryStartHalf => "meia fronteira de começo de palavra",
                AssertionKind::WordBoundaryEndHalf => "meia fronteira de fim de palavra",
            };
            push(out, pattern, depth, &a.span, text.into());
        }
        Ast::ClassPerl(c) => {
            let base = match c.kind {
                ClassPerlKind::Digit => "um dígito (Unicode: inclui outros sistemas de numeração)",
                ClassPerlKind::Space => "um espaço em branco",
                ClassPerlKind::Word => "um caractere de palavra (letra, dígito ou _)",
            };
            let text = if c.negated {
                format!("um caractere que não é {}", base.trim_start_matches("um "))
            } else {
                base.to_string()
            };
            push(out, pattern, depth, &c.span, text);
        }
        Ast::ClassUnicode(c) => {
            let name = match &c.kind {
                ClassUnicodeKind::OneLetter(l) => l.to_string(),
                ClassUnicodeKind::Named(n) => n.clone(),
                ClassUnicodeKind::NamedValue { name, value, .. } => format!("{name}={value}"),
            };
            let not = if c.negated { "não " } else { "" };
            push(
                out,
                pattern,
                depth,
                &c.span,
                format!("um caractere que {not}tem a propriedade Unicode {name}"),
            );
        }
        Ast::ClassBracketed(c) => {
            let inside = &pattern[c.span.start.offset..c.span.end.offset];
            let text = if c.negated {
                format!("um caractere que não está em {inside}")
            } else {
                format!("um caractere de {inside}")
            };
            push(out, pattern, depth, &c.span, text);
        }
        Ast::Repetition(r) => {
            let times = match &r.op.kind {
                RepetitionKind::ZeroOrOne => "0 ou 1 vez (opcional)".to_string(),
                RepetitionKind::ZeroOrMore => "0 ou mais vezes".to_string(),
                RepetitionKind::OneOrMore => "1 ou mais vezes".to_string(),
                RepetitionKind::Range(RepetitionRange::Exactly(n)) => {
                    format!("exatamente {n} vezes")
                }
                RepetitionKind::Range(RepetitionRange::AtLeast(n)) => format!("{n} ou mais vezes"),
                RepetitionKind::Range(RepetitionRange::Bounded(a, b)) => {
                    format!("de {a} a {b} vezes")
                }
            };
            let greed = if r.greedy {
                "guloso: o máximo possível"
            } else {
                "preguiçoso: o mínimo possível"
            };
            push(
                out,
                pattern,
                depth,
                &r.span,
                format!("repete o item abaixo {times} ({greed})"),
            );
            explain(&r.ast, pattern, depth + 1, out);
        }
        Ast::Group(g) => {
            let text = match &g.kind {
                GroupKind::CaptureIndex(i) => format!("grupo {i} (guarda o que casar)"),
                GroupKind::CaptureName { name, .. } => {
                    format!(
                        "grupo {} \"{}\" (guarda o que casar)",
                        name.index, name.name
                    )
                }
                GroupKind::NonCapturing(flags) if flags.items.is_empty() => {
                    "grupo sem captura (só agrupa)".to_string()
                }
                GroupKind::NonCapturing(flags) => format!(
                    "grupo sem captura, com as flags {}",
                    &pattern[flags.span.start.offset..flags.span.end.offset]
                ),
            };
            push(out, pattern, depth, &g.span, text);
            explain(&g.ast, pattern, depth + 1, out);
        }
        Ast::Alternation(a) => {
            push(
                out,
                pattern,
                depth,
                &a.span,
                format!("uma destas {} alternativas:", a.asts.len()),
            );
            for alt in &a.asts {
                explain(alt, pattern, depth + 1, out);
            }
        }
        Ast::Concat(c) => {
            // Literais seguidos viram um texto só: "abc", não a, b, c.
            let mut i = 0;
            while i < c.asts.len() {
                let mut j = i;
                let mut word = String::new();
                while let Some(Ast::Literal(l)) = c.asts.get(j) {
                    word.push(l.c);
                    j += 1;
                }
                if j - i >= 2 {
                    let span = ast::Span::new(c.asts[i].span().start, c.asts[j - 1].span().end);
                    push(out, pattern, depth, &span, format!("o texto \"{word}\""));
                    i = j;
                } else {
                    explain(&c.asts[i], pattern, depth, out);
                    i += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(pattern: &str, text: &str) -> RegexRequest {
        RegexRequest {
            pattern: pattern.into(),
            text: text.into(),
            flags: RegexFlags::default(),
            replacement: None,
        }
    }

    #[test]
    fn casa_com_grupos_e_posicoes_utf16() {
        let r = run(&req(r"(?P<ano>\d{4})-(\d{2})", "é 2026-12 e 1999-01"));
        let RegexResponse::Ok {
            groups, matches, ..
        } = r
        else {
            panic!("devia compilar")
        };
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[1].name.as_deref(), Some("ano"));
        assert_eq!(matches.len(), 2);
        // "é " tem 3 bytes, mas 2 unidades UTF-16
        assert_eq!(matches[0].start, 2);
        assert_eq!(matches[0].captures[1].as_ref().unwrap().text, "2026");
    }

    #[test]
    fn erro_com_posicao() {
        let RegexResponse::Error { start, end, .. } = run(&req("a(b", "")) else {
            panic!("devia falhar")
        };
        assert!(start.is_some() && end.is_some());
        let RegexResponse::Error { message, .. } = run(&req(r"\p{Naoexiste}", "")) else {
            panic!("devia falhar")
        };
        assert!(message.contains("Unicode"));
    }

    #[test]
    fn substituicao_e_explicacao() {
        let mut r = req(r"(\w+)@(\w+)", "ana@casa bob@rua");
        r.replacement = Some("$2:$1".into());
        let RegexResponse::Ok {
            replaced,
            explanation,
            ..
        } = run(&r)
        else {
            panic!()
        };
        assert_eq!(replaced.as_deref(), Some("casa:ana rua:bob"));
        assert!(explanation.iter().any(|e| e.text.starts_with("grupo 1")));
        assert!(
            explanation
                .iter()
                .any(|e| e.text.contains("1 ou mais vezes"))
        );
    }
}
