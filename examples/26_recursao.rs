// Recursão: fatorial (uma chamada por nível) e Fibonacci ingênuo (duas
// chamadas por nível). Na aba Chamadas, cada chamada vira um nó da árvore,
// com o valor que devolveu.
fn fatorial(n: u64) -> u64 {
    if n == 0 {
        1
    } else {
        n * fatorial(n - 1)
    }
}

fn fib(n: u32) -> u32 {
    if n < 2 {
        return n;
    }
    fib(n - 1) + fib(n - 2)
}

fn main() {
    let f = fatorial(4);
    let x = fib(4);
    println!("4! = {f}, fib(4) = {x}");
}
