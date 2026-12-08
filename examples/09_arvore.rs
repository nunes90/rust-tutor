// Caso de teste da fase 2: árvore de busca binária com Option<Box<No>>,
// RefCell e HashMap.
#![allow(dead_code)]
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, DefaultHasher};

struct No {
    valor: i32,
    esq: Option<Box<No>>,
    dir: Option<Box<No>>,
}

fn inserir(raiz: &mut Option<Box<No>>, valor: i32) {
    match raiz {
        None => *raiz = Some(Box::new(No { valor, esq: None, dir: None })),
        Some(no) => {
            if valor < no.valor {
                inserir(&mut no.esq, valor);
            } else {
                inserir(&mut no.dir, valor);
            }
        }
    }
}

fn main() {
    let mut raiz = None;
    for v in [5, 3, 8] {
        inserir(&mut raiz, v);
    }
    let contador = RefCell::new(vec![1, 2]);
    contador.borrow_mut().push(3);
    // Hasher com semente fixa: o HashMap padrão sorteia a semente a cada execução,
    // e a posição dos pares mudaria de uma rodada para outra (o teste não seria estável).
    let mut notas: HashMap<&str, i32, BuildHasherDefault<DefaultHasher>> = HashMap::default();
    notas.insert("ana", 9);
    println!("{}", contador.borrow().len() + notas.len());
}
