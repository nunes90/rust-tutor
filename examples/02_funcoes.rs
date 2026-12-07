// Caso de teste: call stack com mais de um frame e um bloco interno.

fn quadrado(x: i32) -> i32 {
    let r = x * x;
    r
}

fn main() {
    let a = 3;
    let b = quadrado(a);
    {
        let c = a + b;
        println!("{c}");
    }
    let a = a * 10; // sombreamento: o `a` antigo some da visão
    println!("{a} {b}");
}
