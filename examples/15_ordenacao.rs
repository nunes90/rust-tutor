// Ordenação por bolha e busca binária: veja a aba Array, com os índices i, j, lo, hi e meio
fn bolha(v: &mut [i32]) {
    let n = v.len();
    for i in 0..n {
        for j in 0..n - 1 - i {
            if v[j] > v[j + 1] {
                v.swap(j, j + 1);
            }
        }
    }
}

fn busca_binaria(v: &[i32], alvo: i32) -> Option<usize> {
    let mut lo = 0;
    let mut hi = v.len();
    while lo < hi {
        let meio = (lo + hi) / 2;
        if v[meio] == alvo {
            return Some(meio);
        } else if v[meio] < alvo {
            lo = meio + 1;
        } else {
            hi = meio;
        }
    }
    None
}

fn main() {
    let mut numeros = vec![5, 2, 8, 1, 9, 3];
    bolha(&mut numeros);
    let posicao = busca_binaria(&numeros, 8);
    println!("{numeros:?} {posicao:?}");
}
