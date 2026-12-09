// Ordenação por seleção e por inserção. Na aba Array, os índices i, j e menor
// andam sobre o vetor, e as trocas e escritas ficam contadas.
fn selecao(v: &mut [i32]) {
    let n = v.len();
    for i in 0..n {
        // acha o menor de v[i..] e o traz para a posição i
        let mut menor = i;
        for j in i + 1..n {
            if v[j] < v[menor] {
                menor = j;
            }
        }
        v.swap(i, menor);
    }
}

fn insercao(v: &mut [i32]) {
    for i in 1..v.len() {
        // empurra v[i] para trás até achar o lugar dele
        let chave = v[i];
        let mut j = i;
        while j > 0 && v[j - 1] > chave {
            v[j] = v[j - 1];
            j -= 1;
        }
        v[j] = chave;
    }
}

fn main() {
    let mut a = vec![29, 10, 14, 37, 13];
    selecao(&mut a);
    let mut b = vec![29, 10, 14, 37, 13];
    insercao(&mut b);
    println!("{a:?} {b:?}");
}
