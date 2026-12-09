// Algoritmo guloso: o troco com o menor número de moedas, pegando sempre a
// maior moeda que cabe. Com moedas de 25, 10, 5 e 1 isso dá o ótimo; com 4, 3
// e 1, não: para 6 ele usa 4 + 1 + 1, quando 3 + 3 bastaria.
fn troco(moedas: &[u32], mut valor: u32) -> Vec<u32> {
    let mut usadas = Vec::new();
    for &moeda in moedas {
        while valor >= moeda {
            valor -= moeda;
            usadas.push(moeda);
        }
    }
    usadas
}

fn main() {
    let bom = troco(&[25, 10, 5, 1], 63);
    let ruim = troco(&[4, 3, 1], 6);
    println!("{bom:?} {ruim:?}");
}
