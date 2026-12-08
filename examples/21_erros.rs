// Result e o operador ?: o erro volta para quem chamou sem precisar de match em cada passo
fn ler_idade(texto: &str) -> Result<u8, String> {
    let numero: u8 = texto.trim().parse().map_err(|_| format!("'{texto}' não é um número"))?;
    if numero > 130 {
        return Err(format!("{numero} anos é demais"));
    }
    Ok(numero)
}

fn idade_em_meses(texto: &str) -> Result<u32, String> {
    let anos = ler_idade(texto)?;
    Ok(anos as u32 * 12)
}

fn main() {
    let boa = idade_em_meses("30");
    let ruim = idade_em_meses("trinta");
    match &ruim {
        Ok(meses) => println!("{meses} meses"),
        Err(motivo) => println!("erro: {motivo}"),
    }
    println!("{boa:?}");
}
