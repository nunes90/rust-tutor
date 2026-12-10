// Pilha e fila. A pilha é um Vec: entra e sai pelo fim (o último a entrar é o
// primeiro a sair). A fila é um VecDeque, um buffer circular: entra pelo fim e
// sai pelo começo, sem mover os outros itens (na aba Memória, veja o `head`
// andando). Use os botões de operação, acima das abas, para empilhar e
// desempilhar, entrar e sair da fila.
//
// rust-tutor: operacao Empilhar = pilha.push({valor});
// rust-tutor: operacao Desempilhar = pilha.pop();
// rust-tutor: operacao Entrar na fila = fila.push_back({valor});
// rust-tutor: operacao Sair da fila = fila.pop_front();
use std::collections::VecDeque;

fn main() {
    let mut pilha = Vec::new();
    pilha.push(10);
    pilha.push(20);
    pilha.push(30);
    let topo = pilha.pop();

    let mut fila = VecDeque::with_capacity(4);
    fila.push_back(1);
    fila.push_back(2);
    fila.push_back(3);
    let primeiro = fila.pop_front();
    fila.push_back(4);
    fila.push_back(5);
    // rust-tutor: operacoes
    println!("{topo:?} {primeiro:?} {pilha:?} {fila:?}");
}
