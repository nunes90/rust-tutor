// Backtracking: todos os subconjuntos de [1, 2, 3]. Cada chamada decide se o
// item i fica de fora ou entra; depois de explorar, desfaz a escolha (pop).
// A aba Chamadas mostra a árvore de decisões: cada folha é um subconjunto.
fn subconjuntos(itens: &[i32], i: usize, atual: &mut Vec<i32>) {
    if i == itens.len() {
        println!("{atual:?}");
        return;
    }
    // sem o item i
    subconjuntos(itens, i + 1, atual);
    // com o item i
    atual.push(itens[i]);
    subconjuntos(itens, i + 1, atual);
    atual.pop();
}

fn main() {
    let itens = [1, 2, 3];
    let mut atual = Vec::new();
    subconjuntos(&itens, 0, &mut atual);
}
