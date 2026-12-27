#![windows_subsystem = "windows"]
//! Calculadora — with a real expression parser (recursive descent).

use larpmac_comum::vidro::Retangulo;
use larpmac_comum::win::desenho::Alinhar;
use larpmac_comum::win::janela::{rodar, Desenho, ManejadorApp};

struct App {
    abre: bool,
    expr: String,
    resultado: String,
    erro: bool,
    botoes: Vec<(Retangulo, String)>,
}

struct Parser<'a> {
    s: &'a [u8],
    pos: usize,
}
impl<'a> Parser<'a> {
    fn peek(&self) -> u8 {
        self.s.get(self.pos).copied().unwrap_or(b' ')
    }
    fn next(&mut self) -> u8 {
        let c = self.peek();
        self.pos += 1;
        c
    }
    fn expr(&mut self) -> Option<f64> {
        let mut v = self.termo()?;
        loop {
            match self.peek() {
                b'+' => {
                    self.next();
                    v += self.termo()?;
                }
                b'-' => {
                    self.next();
                    v -= self.termo()?;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn termo(&mut self) -> Option<f64> {
        let mut v = self.fator()?;
        loop {
            match self.peek() {
                b'*' | b'x' => {
                    self.next();
                    v *= self.fator()?;
                }
                b'/' => {
                    self.next();
                    let d = self.fator()?;
                    if d == 0.0 {
                        return None;
                    }
                    v /= d;
                }
                b'%' => {
                    self.next();
                    v /= 100.0;
                }
                _ => break,
            }
        }
        Some(v)
    }
    fn fator(&mut self) -> Option<f64> {
        if self.peek() == b'-' {
            self.next();
            return self.fator().map(|v| -v);
        }
        if self.peek() == b'(' {
            self.next();
            let v = self.expr()?;
            if self.next() != b')' {
                return None;
            }
            return Some(v);
        }
        let inicio = self.pos;
        while self.peek().is_ascii_digit() || self.peek() == b'.' {
            self.next();
        }
        if inicio == self.pos {
            return None;
        }
        std::str::from_utf8(&self.s[inicio..self.pos]).ok()?.parse().ok()
    }
}

fn avaliar(expr: &str) -> Option<f64> {
    let limpo: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    let mut p = Parser { s: limpo.as_bytes(), pos: 0 };
    let v = p.expr()?;
    if p.pos != limpo.len() {
        return None;
    }
    Some(v)
}

fn formatar(v: f64) -> String {
    if v == v.trunc() && v.abs() < 1e15 {
        format!("{}", v as i64)
    } else {
        let s = format!("{:.10}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

impl App {
    fn apertar(&mut self, t: &str) {
        match t {
            "C" => {
                self.expr.clear();
                self.resultado.clear();
                self.erro = false;
            }
            "=" => {
                if self.expr.is_empty() {
                    return;
                }
                match avaliar(&self.expr) {
                    Some(v) => {
                        self.resultado = formatar(v);
                        self.erro = false;
                    }
                    None => self.erro = true,
                }
            }
            "±" => {
                if self.expr.starts_with('-') {
                    self.expr.remove(0);
                } else if !self.expr.is_empty() {
                    self.expr = format!("-{self}", self = self.expr);
                }
            }
            "⌫" => {
                self.expr.pop();
            }
            "()" => {
                let abre = self.expr.matches('(').count() > self.expr.matches(')').count();
                self.expr.push(if abre { ')' } else { '(' });
            }
            _ => self.expr.push_str(t),
        }
    }
}

impl ManejadorApp for App {
    fn desenhar(&mut self, d: &mut Desenho) {
        self.botoes.clear();
        let w = d.largura;
        // display
        let disp = Retangulo::novo(16.0, 10.0, w - 32.0, 72.0);
        d.vidro_fundo(disp, 16.0, None);
        let mostrar = if self.erro { "Erro".to_string() } else if !self.resultado.is_empty() { self.resultado.clone() } else if self.expr.is_empty() { "0".into() } else { self.expr.clone() };
        d.texto_linha(&mostrar, disp.x + 16.0, disp.y + 34.0, disp.w - 32.0, 30.0, false, d.paleta.texto, Alinhar::Direita);
        if self.erro || !self.resultado.is_empty() {
            d.texto_linha(&self.expr, disp.x + 16.0, disp.y + 60.0, disp.w - 32.0, 13.0, false, d.paleta.texto_dim, Alinhar::Direita);
        }
        let teclas: [&str; 20] = ["C", "()", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "±", "0", ".", "="];
        let cols = 4.0;
        let gap = 8.0;
        let bw = (w - 32.0 - gap * (cols - 1.0)) / cols;
        let bh = 54.0;
        let y0 = 96.0;
        for (i, t) in teclas.iter().enumerate() {
            let col = (i % 4) as f32;
            let row = (i / 4) as f32;
            let r = Retangulo::novo(16.0 + col * (bw + gap), y0 + row * (bh + gap), bw, bh);
            let op = matches!(*t, "÷" | "×" | "−" | "+" | "=");
            if *t == "=" {
                d.retangulo(r, 14.0, d.paleta.acento);
                d.texto_linha(t, r.x, r.y + r.h / 2.0, r.w, 22.0, true, (1.0, 1.0, 1.0, 1.0), Alinhar::Centro);
            } else if op {
                d.vidro(r, 14.0);
                d.texto_linha(t, r.x, r.y + r.h / 2.0, r.w, 22.0, true, d.paleta.acento, Alinhar::Centro);
            } else {
                d.vidro(r, 14.0);
                d.texto_linha(t, r.x, r.y + r.h / 2.0, r.w, 20.0, false, d.paleta.texto, Alinhar::Centro);
            }
            self.botoes.push((r, t.to_string()));
        }
    }
    fn clique(&mut self, x: f32, y: f32) {
        for (r, t) in self.botoes.clone() {
            if r.contem(x, y) {
                let t = t.clone();
                self.apertar(&t);
                // after "=", typing a digit starts fresh
                if !self.resultado.is_empty() && matches!(t.as_str(), "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9") {
                    self.expr = t.clone();
                    self.resultado.clear();
                }
                return;
            }
        }
    }
    fn caractere(&mut self, c: char) {
        match c {
            '0'..='9' | '.' | '+' | '-' | '*' | '/' | '(' | ')' | '%' => {
                if !self.resultado.is_empty() {
                    self.expr.clear();
                    self.resultado.clear();
                    self.erro = false;
                }
                let t = match c {
                    '*' => "×",
                    '/' => "÷",
                    '-' => "−",
                    _ => "",
                };
                if t.is_empty() {
                    self.expr.push(c);
                } else {
                    self.expr.push_str(t);
                }
            }
            '=' | '\r' | '\n' => self.apertar("="),
            _ => {}
        }
    }
    fn tecla(&mut self, vk: u32) {
        match vk {
            0x08 => self.apertar("⌫"),
            0x1B => self.apertar("C"),
            0x0D => self.apertar("="),
            _ => {}
        }
    }
}

fn main() {
    let app = App { abre: false, expr: String::new(), resultado: String::new(), erro: false, botoes: Vec::new() };
    let _ = app.abre;
    std::process::exit(rodar("Calculadora", "LarpMacCalculator", 320.0, 430.0, app));
}
