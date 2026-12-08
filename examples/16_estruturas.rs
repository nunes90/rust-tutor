// Estruturas de dados: lista ligada e árvore de busca com Option<Box<No>> (veja a aba Estruturas)
struct No {
    valor: i32,
    prox: Option<Box<No>>,
}

struct Arvore {
    chave: i32,
    esq: Option<Box<Arvore>>,
    dir: Option<Box<Arvore>>,
}

fn empilhar(topo: Option<Box<No>>, valor: i32) -> Option<Box<No>> {
    Some(Box::new(No { valor, prox: topo }))
}

fn inserir(no: &mut Option<Box<Arvore>>, chave: i32) {
    match no {
        None => *no = Some(Box::new(Arvore { chave, esq: None, dir: None })),
        Some(n) => {
            if chave < n.chave {
                inserir(&mut n.esq, chave);
            } else {
                inserir(&mut n.dir, chave);
            }
        }
    }
}

fn main() {
    let mut lista = None;
    for v in [3, 2, 1] {
        lista = empilhar(lista, v);
    }
    let mut raiz = None;
    for chave in [50, 30, 70, 20, 40, 60] {
        inserir(&mut raiz, chave);
    }
    let soma = lista.as_ref().map(|n| n.valor).unwrap_or(0);
    println!("{soma}");
}
