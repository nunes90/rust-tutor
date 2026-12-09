// Árvore de busca com botões de operação. Na aba Estruturas, escolha uma
// operação, digite um valor e clique em Aplicar: o app acrescenta a chamada
// antes da linha `rust-tutor: operacoes`, roda de novo e vai ao passo dela.
//
// rust-tutor: operacao Inserir = inserir(&mut raiz, {valor});
// rust-tutor: operacao Buscar = buscar(&raiz, {valor});
// rust-tutor: operacao Remover o menor = remover_menor(&mut raiz);
#![allow(dead_code)]

struct No {
    chave: i32,
    esq: Option<Box<No>>,
    dir: Option<Box<No>>,
}

fn inserir(no: &mut Option<Box<No>>, chave: i32) {
    match no {
        None => *no = Some(Box::new(No { chave, esq: None, dir: None })),
        Some(n) => {
            if chave < n.chave {
                inserir(&mut n.esq, chave);
            } else {
                inserir(&mut n.dir, chave);
            }
        }
    }
}

fn buscar(no: &Option<Box<No>>, chave: i32) -> bool {
    match no {
        None => false,
        Some(n) if chave == n.chave => true,
        Some(n) if chave < n.chave => buscar(&n.esq, chave),
        Some(n) => buscar(&n.dir, chave),
    }
}

fn remover_menor(no: &mut Option<Box<No>>) -> Option<i32> {
    // o menor fica na ponta esquerda; o filho direito dele sobe para o lugar
    match no {
        None => None,
        Some(n) if n.esq.is_some() => remover_menor(&mut n.esq),
        Some(_) => {
            let removido = no.take().unwrap();
            *no = removido.dir;
            Some(removido.chave)
        }
    }
}

fn main() {
    let mut raiz = None;
    for chave in [50, 30, 70, 20, 40] {
        inserir(&mut raiz, chave);
    }
    // rust-tutor: operacoes
}
