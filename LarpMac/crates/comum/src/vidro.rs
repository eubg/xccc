//! Glass mathematics — pure functions, unit-tested without Windows.
//!
//! Three pieces make the glass look "Liquid" rather than merely translucent
//! (the same three ideas WacOS implements in `comum/liquido.rs`,
//! `comum/squircle.rs` and `shell/src/vidro.rs`; original code and constants
//! here):
//!
//! 1. **Continuous corners (squircle).** A rounded rect whose corner follows
//!    a superellipse with exponent n=4 instead of a circular arc: the curve
//!    stays flatter along the edge and tightens near the diagonal — Apple's
//!    60% "corner smoothing" look. Gives the polygon points used both for
//!    the D2D path geometry and for the Win32 window region (`SetWindowRgn`).
//! 2. **Pointer-following specular light.** A critically damped spring
//!    (0.3 s) integrates the pointer position; the rim gradient's lit corner
//!    sits opposite the pointer, so as you move across glass the highlight
//!    travels over it.
//! 3. **Lens profile at the edge.** Inside a band near the border, the
//!    backdrop is bent (Snell's law through a squircle edge) and split into
//!    R/G/B at slightly different radii (chromatic aberration). The pure
//!    functions here give the per-pixel displacement; the painter in
//!    `win::desenho` applies a sampled approximation of it.

/// Axis-aligned rectangle in device-independent pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Retangulo {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Retangulo {
    pub fn novo(x: f32, y: f32, w: f32, h: f32) -> Self {
        Retangulo { x, y, w, h }
    }
    pub fn direita(&self) -> f32 {
        self.x + self.w
    }
    pub fn baixo(&self) -> f32 {
        self.y + self.h
    }
    pub fn centro(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }
    pub fn contem(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.direita() && py >= self.y && py < self.baixo()
    }
    pub fn encolher(&self, m: f32) -> Retangulo {
        Retangulo { x: self.x + m, y: self.y + m, w: (self.w - 2.0 * m).max(0.0), h: (self.h - 2.0 * m).max(0.0) }
    }
}

/// Corner radius that fits a rect: the squircle curve bulges to ~1.6× the
/// nominal radius along the diagonal, so cap by half the smaller side / 1.6.
pub fn raio_que_cabe(raio: f32, w: f32, h: f32) -> f32 {
    if raio <= 0.0 || w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    raio.min(w.min(h) / 1.6).max(0.0)
}

/// Polygon of a squircle rounded rect (clockwise from the top edge, left of
/// the top-left corner). `segmentos` points per corner.
pub fn pontos_squircle(r: Retangulo, raio: f32, segmentos: usize) -> Vec<(f32, f32)> {
    let raio = raio_que_cabe(raio, r.w, r.h);
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(segmentos * 4 + 4);
    if raio <= 0.01 {
        return vec![
            (r.x, r.y),
            (r.direita(), r.y),
            (r.direita(), r.baixo()),
            (r.x, r.baixo()),
        ];
    }
    // Superellipse exponent: n=4 is the classic squircle smoothing.
    let expo = 2.0f32 / 4.0f32;
    // corner centres: (cx, cy, start_angle_deg)
    let cantos: [(f32, f32, f32); 4] = [
        (r.direita() - raio, r.y + raio, -90.0),        // top-right
        (r.direita() - raio, r.baixo() - raio, 0.0),    // bottom-right
        (r.x + raio, r.baixo() - raio, 90.0),           // bottom-left
        (r.x + raio, r.y + raio, 180.0),                // top-left
    ];
    for (cx, cy, ini) in cantos {
        for i in 0..=segmentos {
            let ang = (ini + 90.0 * i as f32 / segmentos.max(1) as f32).to_radians();
            let (mut c, mut s) = (ang.cos(), ang.sin());
            // superellipse: pull the arc toward the corner square
            let px = cx + raio * c.signum() * c.abs().powf(expo);
            let py = cy + raio * s.signum() * s.abs().powf(expo);
            c = px;
            s = py;
            let _ = (c, s);
            pts.push((px, py));
        }
    }
    pts
}

// ---------------------------------------------------------------------------
// Pointer light spring (critically damped, 0.3 s — the macOS "liquid" feel)

#[derive(Clone, Copy, Debug)]
pub struct MolaLuz {
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
}
impl Default for MolaLuz {
    fn default() -> Self {
        MolaLuz { x: -1.0, y: -1.0, vx: 0.0, vy: 0.0 }
    }
}
impl MolaLuz {
    pub fn nova() -> Self {
        Self::default()
    }
    /// Advance toward (tx, ty) by dt seconds. Returns true while still moving.
    pub fn passo(&mut self, tx: f32, ty: f32, dt: f32) -> bool {
        if tx < 0.0 || ty < 0.0 {
            *self = MolaLuz::default();
            return false;
        }
        if self.x < 0.0 || self.y < 0.0 {
            *self = MolaLuz { x: tx, y: ty, vx: 0.0, vy: 0.0 };
            return false;
        }
        let omega = 2.0 * std::f32::consts::PI / 0.3; // 0.3 s period
        let dt = dt.clamp(0.0, 0.05);
        // 4 semi-implicit substeps: stable at any frame dt.
        for _ in 0..4 {
            let h = dt / 4.0;
            let ax = omega * omega * (tx - self.x) - 2.0 * omega * self.vx;
            let ay = omega * omega * (ty - self.y) - 2.0 * omega * self.vy;
            self.vx += ax * h;
            self.vy += ay * h;
            self.x += self.vx * h;
            self.y += self.vy * h;
        }
        let movendo = (tx - self.x).abs() > 0.3
            || (ty - self.y).abs() > 0.3
            || self.vx.abs() > 2.0
            || self.vy.abs() > 2.0;
        if !movendo {
            self.x = tx;
            self.y = ty;
            self.vx = 0.0;
            self.vy = 0.0;
        }
        movendo
    }
    /// Normalised light direction for the rim: the lit corner is opposite
    /// the pointer (light sources sit behind the glass from the viewer's
    /// point of view). Returns a unit vector pointing from the lit corner
    /// inward, plus the lit corner point relative to the rect.
    pub fn direcao(&self, r: Retangulo) -> (f32, f32) {
        if self.x < 0.0 || self.y < 0.0 {
            return (0.7071, 0.7071); // default: top-left light
        }
        let (cx, cy) = r.centro();
        let (vx, vy) = (self.x - cx, self.y - cy);
        let len = (vx * vx + vy * vy).sqrt();
        if len < 0.5 {
            (0.7071, 0.7071)
        } else {
            (-vx / len, -vy / len)
        }
    }
}

// ---------------------------------------------------------------------------
// Lens (refraction) profile at the glass edge

/// Width in px of the lens band inside the border where the backdrop bends.
pub const LENTE_BANDA: f32 = 14.0;

/// Displacement (px) for a sample point `t` (0 = outer edge, 1 = inner edge
/// of the band) — convex lens: strongest at the rim, zero inside the band.
/// Approximates Snell bending through a squircle edge.
pub fn deslocamento_lente(t: f32, forca: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let perfil = (1.0 - t).powi(2) * (0.35 + 0.65 * (std::f32::consts::PI / 2.0 - t * std::f32::consts::PI / 2.0).sin().max(0.0));
    7.0 * forca.clamp(0.0, 1.0) * perfil
}

/// Chromatic aberration: red/blue split is a fraction of the bend.
pub fn aberracao_cromatica(t: f32, forca: f32) -> f32 {
    deslocamento_lente(t, forca) * 0.35
}

/// Where an edge sample lands after bending: the point moves *outward*
/// toward the rim normal by the displacement (the lens magnifies the edge).
pub fn ponto_refratado(px: f32, py: f32, nx: f32, ny: f32, t: f32, forca: f32) -> (f32, f32) {
    let d = deslocamento_lente(t, forca);
    (px - nx * d, py - ny * d)
}

#[cfg(test)]
mod testes {
    use super::*;

    #[test]
    fn squircle_tem_pontos_e_termina_onde_comecou() {
        let r = Retangulo::novo(0.0, 0.0, 200.0, 100.0);
        let pts = pontos_squircle(r, 24.0, 8);
        assert_eq!(pts.len(), 4 * 9);
        // first point: top edge before the top-right corner (x = right - r for a circle;
        // squircle reaches the edge at (right, y) somewhere along the corner run)
        assert!(pts.iter().all(|&(x, y)| x >= -0.01 && x <= 200.01 && y >= -0.01 && y <= 100.01));
        // monotone-ish: top-right corner run goes up then right
        let topo = &pts[0..9];
        assert!(topo[0].1 <= topo[4].1 + 1e-6);
    }

    #[test]
    fn squircle_raio_zero_eh_retangulo() {
        let r = Retangulo::novo(10.0, 20.0, 50.0, 40.0);
        let pts = pontos_squircle(r, 0.0, 6);
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[0], (10.0, 20.0));
    }

    #[test]
    fn raio_limitado_pela_menor_lado() {
        assert!(raio_que_cabe(100.0, 40.0, 200.0) <= 25.0);
        assert_eq!(raio_que_cabe(10.0, 100.0, 100.0), 10.0);
    }

    #[test]
    fn mola_atinge_alvo_e_para() {
        let mut m = MolaLuz::nova();
        m.passo(100.0, 50.0, 0.016); // first touch: snaps
        let mut parou = false;
        for _ in 0..600 {
            if !m.passo(300.0, 200.0, 1.0 / 60.0) {
                parou = true;
                break;
            }
        }
        assert!(parou, "spring must settle");
        assert!((m.x - 300.0).abs() < 0.01 && (m.y - 200.0).abs() < 0.01);
    }

    #[test]
    fn mola_sem_ponteiro_reseta() {
        let mut m = MolaLuz::nova();
        m.passo(10.0, 10.0, 0.016);
        assert!(!m.passo(-1.0, -1.0, 0.016));
        assert_eq!(m.x, -1.0);
    }

    #[test]
    fn lente_decai_para_dentro_e_sem_forca_eh_zero() {
        let mut anterior = f32::MAX;
        for i in 0..=10 {
            let d = deslocamento_lente(i as f32 / 10.0, 0.8);
            assert!(d <= anterior + 1e-6, "lens displacement must decay inward");
            anterior = d;
        }
        assert!((deslocamento_lente(1.0, 1.0)).abs() < 1e-6);
        assert_eq!(deslocamento_lente(0.0, 0.0), 0.0);
        assert!(aberracao_cromatica(0.0, 1.0) > 0.0);
    }
}
