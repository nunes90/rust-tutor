// Caso de teste da fase 2: valores com parte no heap e um move.

fn main() {
    let s = String::from("oi");
    let v = vec![10, 20, 30];
    let b = Box::new(42u64);
    let t = s; // move: os bytes de `s` continuam na stack, mas `s` não vale mais
    println!("{t} {:?} {b}", v);
}
