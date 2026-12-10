// HashMap, HashSet e BinaryHeap (capítulo 8 e além). Na aba Coleções, o
// HashMap aparece como a tabela de verdade: cada par cai numa posição decidida
// pelo hash da chave, sobram posições vazias, e a tabela dobra quando enche. O
// HashSet é a mesma tabela, só com as chaves. O BinaryHeap aparece como árvore:
// o maior fica no topo, e cada pai é maior ou igual aos filhos.
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::hash::{BuildHasherDefault, DefaultHasher};

// O HashMap padrão sorteia a semente do hash a cada execução (contra quem tenta
// forçar colisões). Aqui ela é fixa, para o passo a passo sair igual toda vez.
type Fixo = BuildHasherDefault<DefaultHasher>;

fn main() {
    let texto = "o rato roeu a roupa do rei de roma o rato";
    let mut contagem: HashMap<&str, u32, Fixo> = HashMap::default();
    for palavra in texto.split_whitespace() {
        *contagem.entry(palavra).or_insert(0) += 1;
    }

    let mut letras: HashSet<char, Fixo> = HashSet::default();
    for c in "arara azul".chars() {
        letras.insert(c);
    }

    let mut heap = BinaryHeap::new();
    for n in [5, 1, 8, 3, 9, 2] {
        heap.push(n);
    }
    let maior = heap.pop();
    println!("{} {} {:?}", contagem["rato"], letras.len(), maior);
}
