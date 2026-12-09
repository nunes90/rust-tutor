// Busca de um padrão num texto. A ingênua compara o padrão em cada posição e
// volta para trás a cada diferença. A KMP usa a tabela `falha` (o maior prefixo
// do padrão que também é sufixo até ali) para nunca voltar no texto.
fn ingenua(texto: &[char], padrao: &[char]) -> Option<usize> {
    for i in 0..texto.len() - padrao.len() + 1 {
        let mut j = 0;
        while j < padrao.len() && texto[i + j] == padrao[j] {
            j += 1;
        }
        if j == padrao.len() {
            return Some(i);
        }
    }
    None
}

fn tabela_falha(padrao: &[char]) -> Vec<usize> {
    let mut falha = vec![0; padrao.len()];
    let mut k = 0;
    for i in 1..padrao.len() {
        while k > 0 && padrao[i] != padrao[k] {
            k = falha[k - 1];
        }
        if padrao[i] == padrao[k] {
            k += 1;
        }
        falha[i] = k;
    }
    falha
}

fn kmp(texto: &[char], padrao: &[char]) -> Option<usize> {
    let falha = tabela_falha(padrao);
    let mut j = 0;
    for i in 0..texto.len() {
        while j > 0 && texto[i] != padrao[j] {
            j = falha[j - 1];
        }
        if texto[i] == padrao[j] {
            j += 1;
        }
        if j == padrao.len() {
            return Some(i + 1 - j);
        }
    }
    None
}

fn main() {
    let texto: Vec<char> = "ABABDABABC".chars().collect();
    let padrao: Vec<char> = "ABABC".chars().collect();
    let a = ingenua(&texto, &padrao);
    let b = kmp(&texto, &padrao);
    println!("{a:?} {b:?}");
}
