// Variáveis, tipos e sombreamento: cada let novo pode ganhar outro tipo e outro lugar na stack
fn main() {
    let x = 5;
    let x = x * 2;
    let mut contador: u8 = 250;
    contador += 3;
    let espacos = "   ";
    let espacos = espacos.len();
    let ponto: (i32, f64, char) = (-3, 2.5, 'R');
    let (a, b, c) = ponto;
    let notas = [7, 9, 10];
    let mut i = 0;
    let soma = loop {
        if i == notas.len() {
            break notas[0] + notas[1] + notas[2];
        }
        i += 1;
    };
    println!("{x} {contador} {espacos} {a} {b} {c} {soma}");
}
