// Caso de teste: entrada padrão (examples/06_entrada.stdin) e console por passo.
use std::io;

fn main() {
    let mut linha = String::new();
    io::stdin().read_line(&mut linha).unwrap();
    let n: u32 = linha.trim().parse().unwrap();
    let mut soma = 0;
    for i in 1..=n {
        soma += i;
        println!("i = {i}, soma = {soma}");
    }
}
