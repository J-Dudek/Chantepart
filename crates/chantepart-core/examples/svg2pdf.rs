//! Assemble des SVG en PDF : `cargo run --example svg2pdf -- sortie.pdf page1.svg …`
use chantepart_core::pdf::{Paper, export};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let output = args.next().ok_or("fichier de sortie manquant")?;
    let pages = args
        .map(std::fs::read_to_string)
        .collect::<Result<Vec<_>, _>>()?;
    std::fs::write(output, export(&pages, Paper::A4, "Essai")?)?;
    Ok(())
}
