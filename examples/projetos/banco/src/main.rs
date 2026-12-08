// Projeto com vários arquivos: módulos, structs e um Vec de contas
mod conta;

use conta::Conta;

fn main() {
    let mut contas = Vec::new();
    contas.push(Conta::nova("Ana"));
    contas.push(Conta::nova("Bruno"));
    contas[0].depositar(50);
    let total = conta::total(&contas);
    let primeira = contas.remove(0);
    let nome = primeira.encerrar();
    println!("{nome} saiu; total era {total}");
}
