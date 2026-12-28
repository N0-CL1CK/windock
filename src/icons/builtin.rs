//! Desenhos do projeto para o que quase ninguém tem na pasta `icons`. Feitos por
//! `assets/icons/desenhar.py`; valem para os dois temas.

pub fn png(name: &str) -> Option<&'static [u8]> {
    macro_rules! pick {
        ($($known:literal)*) => {
            match name {
                $($known => Some(include_bytes!(concat!("../../assets/icons/", $known, ".png"))),)*
                _ => None,
            }
        };
    }
    pick!("Pasta" "Downloads" "Documentos" "Imagens" "Músicas" "Vídeos" "Área de Trabalho" "Objetos 3D"
        "Disco" "Este Computador")
}
