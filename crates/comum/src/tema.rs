//! The five themes, mirroring WacOS's theme set (Sequoia, Tahoe, Golden Gate,
//! Leopard, System 1) plus the dark variants derived from the light palettes.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tema {
    Sequoia,
    Tahoe,
    GoldenGate,
    Leopard,
    System1,
}

impl Tema {
    pub fn todos() -> [Tema; 5] {
        [Tema::Sequoia, Tema::Tahoe, Tema::GoldenGate, Tema::Leopard, Tema::System1]
    }
    pub fn chave(&self) -> &'static str {
        match self {
            Tema::Sequoia => "sequoia",
            Tema::Tahoe => "tahoe",
            Tema::GoldenGate => "goldengate",
            Tema::Leopard => "leopard",
            Tema::System1 => "system1",
        }
    }
    pub fn nome(&self) -> &'static str {
        match self {
            Tema::Sequoia => "Sequoia",
            Tema::Tahoe => "Tahoe (Liquid Glass)",
            Tema::GoldenGate => "Golden Gate",
            Tema::Leopard => "Leopard (Aqua)",
            Tema::System1 => "System 1 (1984)",
        }
    }
    pub fn de_chave(s: &str) -> Tema {
        match s.trim().to_ascii_lowercase().as_str() {
            "tahoe" | "liquid" | "liquidglass" | "1" => Tema::Tahoe,
            "goldengate" | "golden" | "mac27" | "27" => Tema::GoldenGate,
            "leopard" | "aqua" | "10.5" => Tema::Leopard,
            "system1" | "system167" | "1984" => Tema::System1,
            _ => Tema::Sequoia,
        }
    }
    /// Liquid Glass family (Tahoe / Golden Gate): clear glass rim, refraction.
    pub fn liquido(&self) -> bool {
        matches!(self, Tema::Tahoe | Tema::GoldenGate)
    }
    pub fn papel_padrao(&self) -> &'static str {
        match self {
            Tema::Sequoia => "sequoia",
            Tema::Tahoe => "tahoe",
            Tema::GoldenGate => "goldengate",
            Tema::Leopard => "leopard",
            Tema::System1 => "system1",
        }
    }
    /// Palette for [light] or dark appearance of this theme.
    pub fn paleta(&self, escuro: bool) -> Paleta {
        match (self, escuro) {
            (Tema::Sequoia, false) => Paleta {
                vidro: (1.0, 1.0, 1.0, 0.58),
                vidro_forte: (1.0, 1.0, 1.0, 0.78),
                texto: (0.11, 0.11, 0.12, 1.0),
                texto_dim: (0.43, 0.43, 0.45, 1.0),
                acento: (0.04, 0.52, 1.0, 1.0),
                claro: false,
                raio_janela: 12.0,
                borda_escura: 0.10,
            },
            (Tema::Sequoia, true) => Paleta {
                vidro: (0.12, 0.12, 0.13, 0.62),
                vidro_forte: (0.12, 0.12, 0.13, 0.82),
                texto: (0.95, 0.95, 0.97, 1.0),
                texto_dim: (0.60, 0.60, 0.63, 1.0),
                acento: (0.04, 0.52, 1.0, 1.0),
                claro: false,
                raio_janela: 12.0,
                borda_escura: 0.30,
            },
            (Tema::Tahoe, _) => Paleta {
                // "clear" glass: almost no tint, bright rim everywhere.
                vidro: (0.85, 0.90, 0.98, 0.22),
                vidro_forte: (0.85, 0.90, 0.98, 0.34),
                texto: (1.0, 1.0, 1.0, 1.0),
                texto_dim: (0.82, 0.86, 0.92, 1.0),
                acento: (0.35, 0.68, 1.0, 1.0),
                claro: true,
                raio_janela: 22.0,
                borda_escura: 0.0,
            },
            (Tema::GoldenGate, _) => Paleta {
                vidro: (0.98, 0.92, 0.82, 0.26),
                vidro_forte: (0.98, 0.92, 0.82, 0.38),
                texto: (1.0, 0.99, 0.96, 1.0),
                texto_dim: (0.88, 0.84, 0.76, 1.0),
                acento: (0.95, 0.70, 0.25, 1.0),
                claro: true,
                raio_janela: 24.0,
                borda_escura: 0.0,
            },
            (Tema::Leopard, false) => Paleta {
                vidro: (0.93, 0.95, 0.97, 0.90),
                vidro_forte: (0.93, 0.95, 0.97, 0.96),
                texto: (0.07, 0.07, 0.07, 1.0),
                texto_dim: (0.33, 0.33, 0.33, 1.0),
                acento: (0.23, 0.43, 0.65, 1.0),
                claro: false,
                raio_janela: 10.0,
                borda_escura: 0.22,
            },
            (Tema::Leopard, true) => Paleta {
                vidro: (0.22, 0.25, 0.30, 0.88),
                vidro_forte: (0.22, 0.25, 0.30, 0.95),
                texto: (0.94, 0.95, 0.97, 1.0),
                texto_dim: (0.62, 0.66, 0.72, 1.0),
                acento: (0.40, 0.60, 0.85, 1.0),
                claro: false,
                raio_janela: 10.0,
                borda_escura: 0.30,
            },
            (Tema::System1, _) => Paleta {
                // 1984: no glass at all, solid black, white hairlines.
                vidro: (0.0, 0.0, 0.0, 1.0),
                vidro_forte: (0.0, 0.0, 0.0, 1.0),
                texto: (1.0, 1.0, 1.0, 1.0),
                texto_dim: (0.75, 0.75, 0.75, 1.0),
                acento: (1.0, 1.0, 1.0, 1.0),
                claro: false,
                raio_janela: 0.0,
                borda_escura: 0.0,
            },
        }
    }
}

/// Resolved colours for one appearance of a theme. Channels are linear-ish
/// 0..1 floats ready to drop into D2D1_COLOR_F.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Paleta {
    /// Glass tint fill (panels, menus).
    pub vidro: (f32, f32, f32, f32),
    /// Stronger tint (alerts, dialogs, title bars).
    pub vidro_forte: (f32, f32, f32, f32),
    pub texto: (f32, f32, f32, f32),
    pub texto_dim: (f32, f32, f32, f32),
    pub acento: (f32, f32, f32, f32),
    /// "clear" glass (Tahoe): white rim all around, no dark edge.
    pub claro: bool,
    /// Corner radius of app windows.
    pub raio_janela: f32,
    /// Opacity of the regular glass dark edge (0 = none / clear glass).
    pub borda_escura: f32,
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn chaves_roundtrip() {
        for t in Tema::todos() {
            assert_eq!(Tema::de_chave(t.chave()), t);
        }
        assert_eq!(Tema::de_chave("TAHOE"), Tema::Tahoe);
        assert_eq!(Tema::de_chave("qualquer-coisa"), Tema::Sequoia);
    }
    #[test]
    fn liquido_so_tahoe_e_goldengate() {
        assert!(Tema::Tahoe.liquido() && Tema::GoldenGate.liquido());
        assert!(!Tema::Sequoia.liquido() && !Tema::System1.liquido());
    }
}
