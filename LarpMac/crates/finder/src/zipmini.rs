//! Minimal ZIP writer (stored entries) and reader (stored + deflate),
//! with a from-scratch RFC 1951 inflate. Enough for Finder "Comprimir" /
//! "Extrair" without external crates.

use std::io::Write;
use std::path::Path;

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for i in 0..256u32 {
        let mut c = i;
        for _ in 0..8 {
            c = if c & 1 != 0 { 0xEDB88320 ^ (c >> 1) } else { c >> 1 };
        }
        table[i as usize] = c;
    }
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc = table[((crc ^ b as u32) & 0xff) as usize] ^ (crc >> 8);
    }
    crc ^ 0xFFFF_FFFF
}

fn le16(d: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([d[o], d[o + 1]])
}
fn le32(d: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]])
}

/// Write a ZIP (stored, no compression) with [entradas] = (nome no zip, bytes).
pub fn escrever(destino: &Path, entradas: &[(String, Vec<u8>)]) -> bool {
    let Ok(mut f) = std::fs::File::create(destino) else { return false };
    let mut central: Vec<u8> = Vec::new();
    let mut offset: u32 = 0;
    for (nome, dados) in entradas {
        let nb = nome.as_bytes();
        let crc = crc32(dados);
        let mut lh = Vec::new();
        lh.extend_from_slice(&0x04034b50u32.to_le_bytes()); // local header
        lh.extend_from_slice(&20u16.to_le_bytes()); // version
        lh.extend_from_slice(&0x800u16.to_le_bytes()); // UTF-8 flag
        lh.extend_from_slice(&0u16.to_le_bytes()); // method stored
        lh.extend_from_slice(&0u16.to_le_bytes()); // time
        lh.extend_from_slice(&0u16.to_le_bytes()); // date
        lh.extend_from_slice(&crc.to_le_bytes());
        lh.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        lh.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        lh.extend_from_slice(&0u16.to_le_bytes()); // extra
        lh.extend_from_slice(nb);
        if f.write_all(&lh).is_err() || f.write_all(dados).is_err() {
            return false;
        }
        let mut ch = Vec::new();
        ch.extend_from_slice(&0x02014b50u32.to_le_bytes()); // central directory
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&20u16.to_le_bytes());
        ch.extend_from_slice(&0x800u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes());
        ch.extend_from_slice(&crc.to_le_bytes());
        ch.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        ch.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        ch.extend_from_slice(&0u16.to_le_bytes()); // extra
        ch.extend_from_slice(&0u16.to_le_bytes()); // comment
        ch.extend_from_slice(&0u16.to_le_bytes()); // disk
        ch.extend_from_slice(&0u16.to_le_bytes()); // int attr
        ch.extend_from_slice(&0u32.to_le_bytes()); // ext attr
        ch.extend_from_slice(&offset.to_le_bytes());
        ch.extend_from_slice(nb);
        central.extend_from_slice(&ch);
        offset += (lh.len() + dados.len()) as u32;
    }
    let inicio_central = offset;
    if f.write_all(&central).is_err() {
        return false;
    }
    let mut fim = Vec::new();
    fim.extend_from_slice(&0x06054b50u32.to_le_bytes()); // end of central dir
    fim.extend_from_slice(&0u16.to_le_bytes());
    fim.extend_from_slice(&0u16.to_le_bytes());
    fim.extend_from_slice(&(entradas.len() as u16).to_le_bytes());
    fim.extend_from_slice(&(entradas.len() as u16).to_le_bytes());
    fim.extend_from_slice(&(central.len() as u32).to_le_bytes());
    fim.extend_from_slice(&inicio_central.to_le_bytes());
    fim.extend_from_slice(&0u16.to_le_bytes());
    f.write_all(&fim).is_ok()
}

/// Read a ZIP: returns (nome, bytes) for every file entry.
pub fn ler(caminho: &Path) -> Vec<(String, Vec<u8>)> {
    let Ok(d) = std::fs::read(caminho) else { return Vec::new() };
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 30 <= d.len() {
        if le32(&d, i) != 0x04034b50 {
            break;
        }
        let metodo = le16(&d, i + 8);
        let comp = le32(&d, i + 18) as usize;
        let n_nome = le16(&d, i + 26) as usize;
        let n_extra = le16(&d, i + 28) as usize;
        if i + 30 + n_nome > d.len() {
            break;
        }
        let nome = String::from_utf8_lossy(&d[i + 30..i + 30 + n_nome]).into_owned();
        let inicio = i + 30 + n_nome + n_extra;
        if inicio + comp > d.len() {
            break;
        }
        let bruto = &d[inicio..inicio + comp];
        let dados = match metodo {
            0 => bruto.to_vec(),
            8 => inflate(bruto).unwrap_or_default(),
            _ => Vec::new(),
        };
        if !nome.ends_with('/') {
            out.push((nome, dados));
        }
        i = inicio + comp;
    }
    out
}

// --------------------------------------------------------------- inflate

struct Bits<'a> {
    data: &'a [u8],
    pos: usize, // bit position
}
impl<'a> Bits<'a> {
    fn bit(&mut self) -> u32 {
        let byte = self.data.get(self.pos / 8).copied().unwrap_or(0);
        let v = (byte >> (self.pos % 8)) & 1;
        self.pos += 1;
        v as u32
    }
    fn bits(&mut self, n: u32) -> u32 {
        let mut v = 0u32;
        for i in 0..n {
            v |= self.bit() << i;
        }
        v
    }
    fn alinhar_byte(&mut self) {
        self.pos = (self.pos + 7) / 8 * 8;
    }
}

struct Huffman {
    counts: [u16; 16],
    symbols: Vec<u16>,
}
impl Huffman {
    fn novo(comprimentos: &[u8]) -> Huffman {
        let mut counts = [0u16; 16];
        for &l in comprimentos {
            counts[l as usize] += 1;
        }
        counts[0] = 0;
        let mut offsets = [0u16; 16];
        for i in 1..16 {
            offsets[i] = offsets[i - 1] + counts[i - 1];
        }
        let total: usize = counts.iter().map(|&c| c as usize).sum();
        let mut symbols = vec![0u16; total];
        for (sym, &l) in comprimentos.iter().enumerate() {
            if l != 0 {
                symbols[offsets[l as usize] as usize] = sym as u16;
                offsets[l as usize] += 1;
            }
        }
        Huffman { counts, symbols }
    }
    fn decodificar(&self, bits: &mut Bits) -> Option<u16> {
        let mut code: i32 = 0;
        let mut first: i32 = 0;
        let mut index: i32 = 0;
        for len in 1..16 {
            code |= bits.bit() as i32;
            let count = self.counts[len] as i32;
            if code - first < count {
                return self.symbols.get((index + (code - first)) as usize).copied();
            }
            index += count;
            first = (first + count) << 1;
            code <<= 1;
        }
        None
    }
}

const LEN_BASE: [u32; 29] = [3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163, 195, 227, 258];
const LEN_EXTRA: [u32; 29] = [0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0];
const DIST_BASE: [u32; 30] = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA: [u32; 30] = [0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13];

pub fn inflate(data: &[u8]) -> Option<Vec<u8>> {
    let mut bits = Bits { data, pos: 0 };
    let mut out: Vec<u8> = Vec::new();
    loop {
        let bfinal = bits.bit();
        let btype = bits.bits(2);
        match btype {
            0 => {
                bits.alinhar_byte();
                let inicio = bits.pos / 8;
                if inicio + 4 > data.len() {
                    return None;
                }
                let len = le16(data, inicio) as usize;
                let ini = inicio + 4;
                if ini + len > data.len() {
                    return None;
                }
                out.extend_from_slice(&data[ini..ini + len]);
                bits.pos = (ini + len) * 8;
            }
            1 | 2 => {
                let (lit_h, dist_h) = if btype == 1 {
                    let mut lit = [0u8; 288];
                    for (i, l) in lit.iter_mut().enumerate() {
                        *l = match i {
                            0..=143 => 8,
                            144..=255 => 9,
                            256..=279 => 7,
                            _ => 8,
                        };
                    }
                    let dist = [5u8; 32];
                    (Huffman::novo(&lit), Huffman::novo(&dist))
                } else {
                    let hlit = bits.bits(5) as usize + 257;
                    let hdist = bits.bits(5) as usize + 1;
                    let hclen = bits.bits(4) as usize + 4;
                    const ORDEM: [usize; 19] = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
                    let mut code_len = [0u8; 19];
                    for i in 0..hclen {
                        code_len[ORDEM[i]] = bits.bits(3) as u8;
                    }
                    let code_h = Huffman::novo(&code_len);
                    let total = hlit + hdist;
                    let mut lens = vec![0u8; total];
                    let mut i = 0;
                    while i < total {
                        let sym = code_h.decodificar(&mut bits)?;
                        match sym {
                            0..=15 => {
                                lens[i] = sym as u8;
                                i += 1;
                            }
                            16 => {
                                if i == 0 {
                                    return None;
                                }
                                let rep = 3 + bits.bits(2) as usize;
                                let prev = lens[i - 1];
                                for _ in 0..rep {
                                    if i >= total {
                                        return None;
                                    }
                                    lens[i] = prev;
                                    i += 1;
                                }
                            }
                            17 => {
                                let rep = 3 + bits.bits(3) as usize;
                                i += rep;
                            }
                            18 => {
                                let rep = 11 + bits.bits(7) as usize;
                                i += rep;
                            }
                            _ => return None,
                        }
                    }
                    if i > total {
                        return None;
                    }
                    (Huffman::novo(&lens[..hlit]), Huffman::novo(&lens[hlit..]))
                };
                loop {
                    let sym = lit_h.decodificar(&mut bits)?;
                    if sym < 256 {
                        out.push(sym as u8);
                    } else if sym == 256 {
                        break;
                    } else if sym <= 285 {
                        let idx = (sym - 257) as usize;
                        let len = LEN_BASE[idx] + bits.bits(LEN_EXTRA[idx]);
                        let dsym = dist_h.decodificar(&mut bits)?;
                        if dsym > 29 {
                            return None;
                        }
                        let dist = (DIST_BASE[dsym as usize] + bits.bits(DIST_EXTRA[dsym as usize])) as usize;
                        if dist == 0 || dist > out.len() {
                            return None;
                        }
                        let inicio = out.len() - dist;
                        for k in 0..len as usize {
                            let b = out[inicio + k];
                            out.push(b);
                        }
                    } else {
                        return None;
                    }
                }
            }
            _ => return None,
        }
        if bfinal == 1 {
            break;
        }
    }
    Some(out)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn inflate_vetor() {
        // zlib raw-deflate of the 316-byte pattern below (generated with Python zlib, wbits=-15)
        let comprimido: [u8; 82] = [
            243, 72, 205, 201, 201, 87, 240, 73, 44, 42, 240, 77, 76, 86, 112, 203, 204, 75, 73, 45, 82, 84, 8, 201, 200, 44, 86, 0, 162, 68, 133,
            146, 212, 226, 18, 133, 252, 52, 133, 146, 140, 84, 133, 204, 188, 180, 156, 196, 18, 32, 157, 91, 144, 147, 154, 155, 154, 87, 146, 88,
            146, 153, 159, 167, 167, 96, 104, 100, 108, 98, 106, 102, 110, 97, 105, 160, 224, 49, 146, 140, 3, 0,
        ];
        let esperado = "Hello LarpMac Finder! This is a test of the inflate implementation. 1234567890 ".repeat(4);
        let saida = inflate(&comprimido).expect("inflate falhou");
        assert_eq!(String::from_utf8_lossy(&saida).into_owned(), esperado);
    }
    #[test]
    fn crc_conhecido() {
        assert_eq!(crc32(b"123456789"), 0xCBF43926);
    }
}
