// Caso de teste da fase 6: move, move para função, drop explícito, cópia,
// reatribuição num laço e move parcial.

fn consome(s: String) -> usize {
    s.len()
}

fn main() {
    let s = String::from("oi");
    let t = s; // s é movido para t
    let n = consome(t); // t é movido para consome()
    let v = vec![1, 2];
    drop(v); // v é movido para drop()
    let x = 5;
    let y = x; // i32 é Copy: x continua valendo
    let mut acc = String::from("a");
    for i in 0..2 {
        let tmp = acc; // acc é movido...
        acc = format!("{tmp}{i}"); // ...e volta a valer
    }
    let par = (String::from("x"), 1);
    let primeiro = par.0; // só o campo 0 de par é movido
    println!("{n} {y} {acc} {primeiro} {}", par.1);
}
