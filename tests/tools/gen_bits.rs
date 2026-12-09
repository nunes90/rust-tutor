// Gera os casos de teste da calculadora de bits (web/src/lib/tools/bits.ts) com o
// próprio Rust, em modo debug (overflow vira pânico, como num `cargo run`).
//
//   rustc --edition 2024 -C debug-assertions=on tests/tools/gen_bits.rs -o /tmp/gen_bits
//   /tmp/gen_bits > web/src/lib/tools/bits.fixture.txt
//
// Formato, uma linha por caso, separado por tab:
//   bin  tipo op a b  plain wrapping checked saturating overflowing
//   un   tipo a  neg(plain wrapping checked saturating overflowing) not count_ones
//        leading_zeros trailing_zeros reverse_bits swap_bytes abs rotl3 rotr3
//   cast tipo a  destino resultado
// Resultados: v:N (valor), none, p:N:bool (overflowing), panic:mensagem, - (não existe).
use std::hint::black_box;
use std::panic;

fn run<T: std::fmt::Display>(f: impl FnOnce() -> T + panic::UnwindSafe) -> String {
    match panic::catch_unwind(f) {
        Ok(v) => format!("v:{v}"),
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            format!("panic:{msg}")
        }
    }
}

fn opt<T: std::fmt::Display>(f: impl FnOnce() -> Option<T> + panic::UnwindSafe) -> String {
    match panic::catch_unwind(f) {
        Ok(Some(v)) => format!("v:{v}"),
        Ok(None) => "none".into(),
        Err(_) => "panic".into(),
    }
}

fn pair<T: std::fmt::Display>(f: impl FnOnce() -> (T, bool) + panic::UnwindSafe) -> String {
    match panic::catch_unwind(f) {
        Ok((v, o)) => format!("p:{v}:{o}"),
        Err(e) => {
            let msg = e
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| e.downcast_ref::<String>().cloned())
                .unwrap_or_default();
            format!("panic:{msg}")
        }
    }
}

macro_rules! casts {
    ($name:expr, $a:expr, $($to:ty),*) => {
        $( println!("cast\t{}\t{}\t{}\tv:{}", $name, $a, stringify!($to), black_box($a) as $to); )*
    };
}

macro_rules! cases {
    ($t:ty, $signed:expr) => {{
        let name = stringify!($t);
        let bits = <$t>::BITS;
        let mut values: Vec<$t> = vec![<$t>::MIN, <$t>::MIN + 1, 0, 1, 2, 7, <$t>::MAX - 1, <$t>::MAX];
        if $signed {
            values.push((0 as $t).wrapping_sub(1));
            values.push((0 as $t).wrapping_sub(7));
        }
        values.push(<$t>::MAX / 3);
        let rhs_small: Vec<u32> = vec![0, 1, 3, bits - 1, bits, bits + 1, 100];
        for &a in &values {
            for &b in &values {
                let (a, b) = (black_box(a), black_box(b));
                println!("bin\t{name}\tadd\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a + b), run(move || a.wrapping_add(b)), opt(move || a.checked_add(b)), run(move || a.saturating_add(b)), pair(move || a.overflowing_add(b)));
                println!("bin\t{name}\tsub\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a - b), run(move || a.wrapping_sub(b)), opt(move || a.checked_sub(b)), run(move || a.saturating_sub(b)), pair(move || a.overflowing_sub(b)));
                println!("bin\t{name}\tmul\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a * b), run(move || a.wrapping_mul(b)), opt(move || a.checked_mul(b)), run(move || a.saturating_mul(b)), pair(move || a.overflowing_mul(b)));
                println!("bin\t{name}\tdiv\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a / b), run(move || a.wrapping_div(b)), opt(move || a.checked_div(b)), run(move || a.saturating_div(b)), pair(move || a.overflowing_div(b)));
                println!("bin\t{name}\trem\t{a}\t{b}\t{}\t{}\t{}\t-\t{}", run(move || a % b), run(move || a.wrapping_rem(b)), opt(move || a.checked_rem(b)), pair(move || a.overflowing_rem(b)));
                println!("bin\t{name}\tand\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a & b);
                println!("bin\t{name}\tor\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a | b);
                println!("bin\t{name}\txor\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a ^ b);
            }
            for &r in &rhs_small {
                let (a, r) = (black_box(a), black_box(r));
                println!("bin\t{name}\tshl\t{a}\t{r}\t{}\t{}\t{}\t-\t{}", run(move || a << r), run(move || a.wrapping_shl(r)), opt(move || a.checked_shl(r)), pair(move || a.overflowing_shl(r)));
                println!("bin\t{name}\tshr\t{a}\t{r}\t{}\t{}\t{}\t-\t{}", run(move || a >> r), run(move || a.wrapping_shr(r)), opt(move || a.checked_shr(r)), pair(move || a.overflowing_shr(r)));
            }
            for &r in &[0u32, 1, 2, 3, 7, 64, 200, 4_000_000_000] {
                let (a, r) = (black_box(a), black_box(r));
                println!("bin\t{name}\tpow\t{a}\t{r}\t{}\t{}\t{}\t{}\t{}", run(move || a.pow(r)), run(move || a.wrapping_pow(r)), opt(move || a.checked_pow(r)), run(move || a.saturating_pow(r)), pair(move || a.overflowing_pow(r)));
            }
            let neg = if $signed {
                neg_variants_signed!(a, $t)
            } else {
                format!("-\t{}\t{}\t-\t{}", run(move || a.wrapping_neg()), opt(move || a.checked_neg()), pair(move || a.overflowing_neg()))
            };
            let abs = if $signed { abs_of!(a, $t) } else { "-".to_string() };
            println!(
                "un\t{name}\t{a}\t{neg}\tv:{}\t{}\t{}\t{}\tv:{}\tv:{}\t{abs}\tv:{}\tv:{}",
                !a, a.count_ones(), a.leading_zeros(), a.trailing_zeros(), a.reverse_bits(), a.swap_bytes(), a.rotate_left(3), a.rotate_right(3)
            );
            casts!(name, a, u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
        }
    }};
}

macro_rules! neg_variants_signed {
    ($a:expr, $t:ty) => {{
        let a = $a;
        format!("{}\t{}\t{}\t{}\t{}", signed_neg!(a), run(move || a.wrapping_neg()), opt(move || a.checked_neg()), run(move || a.saturating_neg()), pair(move || a.overflowing_neg()))
    }};
}
macro_rules! signed_neg {
    ($a:expr) => {{
        let a = $a;
        run(move || -black_box(a))
    }};
}
macro_rules! abs_of {
    ($a:expr, $t:ty) => {{
        let a = $a;
        run(move || black_box(a).abs())
    }};
}

// abs e neg só existem nos com sinal: os macros acima só são expandidos para eles,
// mas o compilador expande os dois ramos do if; por isso cada tipo usa a sua macro.
macro_rules! unsigned { ($($t:ty),*) => { $( cases_u!($t); )* }; }
macro_rules! signed { ($($t:ty),*) => { $( cases!($t, true); )* }; }
macro_rules! cases_u {
    ($t:ty) => {{
        let name = stringify!($t);
        let bits = <$t>::BITS;
        let values: Vec<$t> = vec![<$t>::MIN, 0, 1, 2, 7, <$t>::MAX - 1, <$t>::MAX, <$t>::MAX / 3];
        let rhs_small: Vec<u32> = vec![0, 1, 3, bits - 1, bits, bits + 1, 100];
        for &a in &values {
            for &b in &values {
                let (a, b) = (black_box(a), black_box(b));
                println!("bin\t{name}\tadd\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a + b), run(move || a.wrapping_add(b)), opt(move || a.checked_add(b)), run(move || a.saturating_add(b)), pair(move || a.overflowing_add(b)));
                println!("bin\t{name}\tsub\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a - b), run(move || a.wrapping_sub(b)), opt(move || a.checked_sub(b)), run(move || a.saturating_sub(b)), pair(move || a.overflowing_sub(b)));
                println!("bin\t{name}\tmul\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a * b), run(move || a.wrapping_mul(b)), opt(move || a.checked_mul(b)), run(move || a.saturating_mul(b)), pair(move || a.overflowing_mul(b)));
                println!("bin\t{name}\tdiv\t{a}\t{b}\t{}\t{}\t{}\t{}\t{}", run(move || a / b), run(move || a.wrapping_div(b)), opt(move || a.checked_div(b)), run(move || a.saturating_div(b)), pair(move || a.overflowing_div(b)));
                println!("bin\t{name}\trem\t{a}\t{b}\t{}\t{}\t{}\t-\t{}", run(move || a % b), run(move || a.wrapping_rem(b)), opt(move || a.checked_rem(b)), pair(move || a.overflowing_rem(b)));
                println!("bin\t{name}\tand\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a & b);
                println!("bin\t{name}\tor\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a | b);
                println!("bin\t{name}\txor\t{a}\t{b}\tv:{}\t-\t-\t-\t-", a ^ b);
            }
            for &r in &rhs_small {
                let (a, r) = (black_box(a), black_box(r));
                println!("bin\t{name}\tshl\t{a}\t{r}\t{}\t{}\t{}\t-\t{}", run(move || a << r), run(move || a.wrapping_shl(r)), opt(move || a.checked_shl(r)), pair(move || a.overflowing_shl(r)));
                println!("bin\t{name}\tshr\t{a}\t{r}\t{}\t{}\t{}\t-\t{}", run(move || a >> r), run(move || a.wrapping_shr(r)), opt(move || a.checked_shr(r)), pair(move || a.overflowing_shr(r)));
            }
            for &r in &[0u32, 1, 2, 3, 7, 64, 200, 4_000_000_000] {
                let (a, r) = (black_box(a), black_box(r));
                println!("bin\t{name}\tpow\t{a}\t{r}\t{}\t{}\t{}\t{}\t{}", run(move || a.pow(r)), run(move || a.wrapping_pow(r)), opt(move || a.checked_pow(r)), run(move || a.saturating_pow(r)), pair(move || a.overflowing_pow(r)));
            }
            let neg = format!("-\t{}\t{}\t-\t{}", run(move || a.wrapping_neg()), opt(move || a.checked_neg()), pair(move || a.overflowing_neg()));
            println!(
                "un\t{name}\t{a}\t{neg}\tv:{}\t{}\t{}\t{}\tv:{}\tv:{}\t-\tv:{}\tv:{}",
                !a, a.count_ones(), a.leading_zeros(), a.trailing_zeros(), a.reverse_bits(), a.swap_bytes(), a.rotate_left(3), a.rotate_right(3)
            );
            casts!(name, a, u8, u16, u32, u64, u128, usize, i8, i16, i32, i64, i128, isize);
        }
    }};
}

fn main() {
    panic::set_hook(Box::new(|_| {})); // pânicos esperados: sem mensagem no stderr
    unsigned!(u8, u16, u32, u64, u128, usize);
    signed!(i8, i16, i32, i64, i128, isize);
}
