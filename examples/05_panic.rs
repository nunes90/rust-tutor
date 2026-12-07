// Caso de teste: panic dentro de uma função. O último passo do trace mostra o
// estado da stack no momento do pânico.

fn pegar(v: &[i32], i: usize) -> i32 {
    v[i]
}

fn main() {
    let v = vec![1, 2, 3];
    println!("antes");
    let x = pegar(&v, 10);
    println!("{x}");
}
