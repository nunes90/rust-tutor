// Caso de teste da fase 0: o enum com otimização de nicho do capítulo 6.
// Esperado no trace: `_home` com bytes ff ff ff ff ff ff ff ff 7f 00 00 01 ...
#![allow(dead_code)]

enum IpAddr {
    V4(u8, u8, u8, u8),
    V6(String),
}

fn main() {
    let _home = IpAddr::V4(127, 0, 0, 1);
    let _loopback = IpAddr::V6(String::from("::1"));
    println!("tamanho de IpAddr: {}", size_of::<IpAddr>());
}
