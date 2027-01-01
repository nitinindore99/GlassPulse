use crate::catalog::{
    evaluate_cut_here_glass, extract_thickness_mm, glasses_strictly_compatible, round2,
    short_glass_label, MM2_TO_SQFT_DIV, SQM_TO_SQFT,
};
use crate::db::InventoryItem;
use crate::error::{GlassPulseError, Result};
use crate::parser::{ParsedDocument, ParsedGlassSection, ParsedPiece};
use crate::security::snapshot_for_read;
use lopdf::content::Content;
use lopdf::{Document, Object};
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct PositionedWord {
    pub page: u32,
    pub x: f32,
    pub y: f32,
    pub text: String,
}

/// Extract text runs with exact `(page, x, y)` coordinates directly from PDF content streams.
/// Properly decodes EVERY `TJ` string segment separately (NEVER injecting raw `0x20` bytes into
/// multi-byte UTF-16/CID strings) and applies the PDF CTM (`cm`) so coordinates are always in
/// standard page space (top-to-bottom after normalization).
pub fn extract_pdf_positioned_words(path: &Path) -> Result<Vec<PositionedWord>> {
    if !path.exists() {
        return Err(GlassPulseError::NotFound(format!(
            "PDF not found: {}",
            path.display()
        )));
    }
    let snap = snapshot_for_read(path, ".pdf")?;
    let doc = Document::load(&snap).map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    let mut pages: Vec<(u32, lopdf::ObjectId)> = doc.get_pages().into_iter().collect();
    pages.sort_by_key(|(p, _)| *p);

    let mut words = Vec::new();
    for (page_num, page_id) in pages {
        let Ok(content_bytes) = doc.get_page_content(page_id) else {
            continue;
        };
        let Ok(content) = Content::decode(&content_bytes) else {
            continue;
        };

        let mut font_encodings: HashMap<Vec<u8>, lopdf::Encoding> = HashMap::new();
        if let Ok(fonts) = doc.get_page_fonts(page_id) {
            for (name, fdict) in fonts {
                if let Ok(enc) = fdict.get_font_encoding(&doc) {
                    font_encodings.insert(name, enc);
                }
            }
        }

        // Graphics state stack for `q`/`Q`/`cm` so inverted Crystal Reports pages become normal Y
        let mut ctm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut ctm_stack: Vec<[f32; 6]> = Vec::new();

        let mut tm: [f32; 6] = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
        let mut tlm: [f32; 6] = tm;
        let mut leading: f32 = 0.0;
        let mut font_size: f32 = 10.0;
        let mut cur_font: Vec<u8> = Vec::new();
        let mut in_text = false;

        let decode_seg = |bytes: &[u8],
                          cur_font: &[u8],
                          font_encodings: &HashMap<Vec<u8>, lopdf::Encoding>|
         -> String {
            let decoded = if let Some(enc) = font_encodings.get(cur_font) {
                Document::decode_text(enc, bytes).unwrap_or_else(|_| decode_fallback(bytes))
            } else {
                decode_fallback(bytes)
            };
            decoded.replace('\u{00A0}', " ").replace('\u{FFFD}', "")
        };

        let to_page_xy = |x: f32, y: f32, ctm: &[f32; 6]| -> (f32, f32) {
            let px = x * ctm[0] + y * ctm[2] + ctm[4];
            let py = x * ctm[1] + y * ctm[3] + ctm[5];
            (px, py)
        };

        let push_word = |text: String,
                         tx: f32,
                         ty: f32,
                         ctm: &[f32; 6],
                         words: &mut Vec<PositionedWord>| {
            let cleaned = text.trim().to_string();
            if !cleaned.is_empty() {
                let (px, py) = to_page_xy(tx, ty, ctm);
                words.push(PositionedWord {
                    page: page_num,
                    x: px,
                    y: py,
                    text: cleaned,
                });
            }
        };

        for op in &content.operations {
            match op.operator.as_str() {
                "q" => ctm_stack.push(ctm),
                "Q" => {
                    if let Some(prev) = ctm_stack.pop() {
                        ctm = prev;
                    }
                }
                "cm" if op.operands.len() == 6 => {
                    let m = [
                        obj_f32(&op.operands[0]),
                        obj_f32(&op.operands[1]),
                        obj_f32(&op.operands[2]),
                        obj_f32(&op.operands[3]),
                        obj_f32(&op.operands[4]),
                        obj_f32(&op.operands[5]),
                    ];
                    ctm = mat_mul(&m, &ctm);
                }
                "BT" => {
                    in_text = true;
                    tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                    tlm = tm;
                }
                "ET" => in_text = false,
                "Tf" if op.operands.len() >= 2 => {
                    if let Ok(name) = op.operands[0].as_name() {
                        cur_font = name.to_vec();
                    }
                    let fs = obj_f32(&op.operands[1]).abs();
                    if fs > 0.1 {
                        font_size = fs;
                    }
                }
                "TL" if !op.operands.is_empty() => leading = obj_f32(&op.operands[0]),
                "Tm" if op.operands.len() == 6 => {
                    tm = [
                        obj_f32(&op.operands[0]),
                        obj_f32(&op.operands[1]),
                        obj_f32(&op.operands[2]),
                        obj_f32(&op.operands[3]),
                        obj_f32(&op.operands[4]),
                        obj_f32(&op.operands[5]),
                    ];
                    tlm = tm;
                }
                "Td" if op.operands.len() == 2 => {
                    let tx = obj_f32(&op.operands[0]);
                    let ty = obj_f32(&op.operands[1]);
                    let nx = tx * tlm[0] + ty * tlm[2] + tlm[4];
                    let ny = tx * tlm[1] + ty * tlm[3] + tlm[5];
                    tlm[4] = nx;
                    tlm[5] = ny;
                    tm = tlm;
                }
                "TD" if op.operands.len() == 2 => {
                    let tx = obj_f32(&op.operands[0]);
                    let ty = obj_f32(&op.operands[1]);
                    leading = -ty;
                    let nx = tx * tlm[0] + ty * tlm[2] + tlm[4];
                    let ny = tx * tlm[1] + ty * tlm[3] + tlm[5];
                    tlm[4] = nx;
                    tlm[5] = ny;
                    tm = tlm;
                }
                "T*" => {
                    let nx = (-leading) * tlm[2] + tlm[4];
                    let ny = (-leading) * tlm[3] + tlm[5];
                    tlm[4] = nx;
                    tlm[5] = ny;
                    tm = tlm;
                }
                "Tj" if in_text && !op.operands.is_empty() => {
                    if let Ok(bytes) = op.operands[0].as_str() {
                        let s = decode_seg(bytes, &cur_font, &font_encodings);
                        push_word(s, tm[4], tm[5], &ctm, &mut words);
                    }
                }
                "'" if in_text && !op.operands.is_empty() => {
                    let nx = (-leading) * tlm[2] + tlm[4];
                    let ny = (-leading) * tlm[3] + tlm[5];
                    tlm[4] = nx;
                    tlm[5] = ny;
                    tm = tlm;
                    if let Ok(bytes) = op.operands[0].as_str() {
                        let s = decode_seg(bytes, &cur_font, &font_encodings);
                        push_word(s, tm[4], tm[5], &ctm, &mut words);
                    }
                }
                "TJ" if in_text && !op.operands.is_empty() => {
                    if let Ok(arr) = op.operands[0].as_array() {
                        let scale_x = tm[0].abs().max(1.0);
                        let mut cur_x = tm[4];
                        let cur_y = tm[5];
                        let mut chunk_text = String::new();
                        let mut chunk_start_x = cur_x;

                        for item in arr {
                            if let Ok(bytes) = item.as_str() {
                                let seg = decode_seg(bytes, &cur_font, &font_encodings);
                                if !seg.is_empty() {
                                    if chunk_text.is_empty() {
                                        chunk_start_x = cur_x;
                                    }
                                    chunk_text.push_str(&seg);
                                }
                                let est_chars = seg.chars().count() as f32;
                                cur_x += est_chars * font_size * 0.50 * scale_x;
                            } else {
                                let kern = obj_f32(item);
                                let dx = (-kern / 1000.0) * font_size * scale_x;
                                if kern < -600.0 {
                                    if !chunk_text.is_empty() {
                                        push_word(
                                            std::mem::take(&mut chunk_text),
                                            chunk_start_x,
                                            cur_y,
                                            &ctm,
                                            &mut words,
                                        );
                                    }
                                    cur_x += dx;
                                    chunk_start_x = cur_x;
                                } else if kern < -120.0 {
                                    if !chunk_text.is_empty() && !chunk_text.ends_with(' ') {
                                        chunk_text.push(' ');
                                    }
                                    cur_x += dx;
                                } else {
                                    cur_x += dx;
                                }
                            }
                        }
                        if !chunk_text.is_empty() {
                            push_word(chunk_text, chunk_start_x, cur_y, &ctm, &mut words);
                        }
                        tm[4] = cur_x;
                    }
                }
                _ => {}
            }
        }
    }

    // Deduplicate faux-bold double draws at nearly identical (page, x, y, text)
    let mut deduped: Vec<PositionedWord> = Vec::with_capacity(words.len());
    for w in words {
        let is_dup = deduped.iter().rev().take(16).any(|p| {
            p.page == w.page
                && (p.y - w.y).abs() < 1.8
                && (p.x - w.x).abs() < 2.2
                && p.text == w.text
        });
        if !is_dup {
            deduped.push(w);
        }
    }
    Ok(deduped)
}

fn mat_mul(a: &[f32; 6], b: &[f32; 6]) -> [f32; 6] {
    [
        a[0] * b[0] + a[1] * b[2],
        a[0] * b[1] + a[1] * b[3],
        a[2] * b[0] + a[3] * b[2],
        a[2] * b[1] + a[3] * b[3],
        a[4] * b[0] + a[5] * b[2] + b[4],
        a[4] * b[1] + a[5] * b[3] + b[5],
    ]
}

fn obj_f32(o: &Object) -> f32 {
    match o {
        Object::Real(r) => *r,
        Object::Integer(i) => *i as f32,
        _ => 0.0,
    }
}

fn decode_fallback(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        bytes.iter().map(|&b| b as char).collect()
    }
}

#[derive(Debug, Clone)]
pub struct PdfRow {
    pub page: u32,
    pub y: f32,
    pub words: Vec<PositionedWord>,
}

/// Group positioned words into top-to-bottom visual rows.
/// Automatically detects inverted Y axis (some Excel InfoTech/Crystal Reports PDFs use top-down Y!).
pub fn group_words_into_rows(words: &[PositionedWord], y_tol: f32) -> Vec<PdfRow> {
    if words.is_empty() {
        return Vec::new();
    }
    let y_inverted = {
        let mut p1: Vec<&PositionedWord> = words.iter().filter(|w| w.page == 1).collect();
        if p1.is_empty() {
            p1 = words.iter().collect();
        }
        let header_y = p1
            .iter()
            .find(|w| {
                let u = w.text.to_uppercase();
                u.contains("SALES ORDER") || u.contains("ORDER NO") || u.contains("VARIETY GLASS") || u.contains("MAYUR MIRROR")
            })
            .map(|w| w.y);
        let footer_y = p1
            .iter()
            .find(|w| w.text.to_uppercase().contains("EXCEL INFOTECH"))
            .map(|w| w.y);
        match (header_y, footer_y) {
            (Some(hy), Some(fy)) => hy < fy,
            _ => false,
        }
    };

    let mut sorted = words.to_vec();
    sorted.sort_by(|a, b| {
        a.page
            .cmp(&b.page)
            .then_with(|| {
                if y_inverted {
                    a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal)
                } else {
                    b.y.partial_cmp(&a.y).unwrap_or(std::cmp::Ordering::Equal)
                }
            })
            .then_with(|| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let mut rows: Vec<PdfRow> = Vec::new();
    for w in sorted {
        if let Some(last) = rows.last_mut() {
            if last.page == w.page && (last.y - w.y).abs() <= y_tol {
                last.words.push(w);
                continue;
            }
        }
        let page = w.page;
        let y = w.y;
        rows.push(PdfRow {
            page,
            y,
            words: vec![w],
        });
    }
    for r in &mut rows {
        r.words
            .sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal));
    }
    rows
}

fn row_text(row: &PdfRow) -> String {
    row.words
        .iter()
        .map(|w| w.text.as_str())
        .collect::<Vec<_>>()
        .join(" ")
}

fn dedup_faux_bold_text(s: &str) -> String {
    let t = s.trim();
    let len = t.len();
    if len >= 6 && len % 2 == 0 {
        let half = len / 2;
        if t[..half].eq_ignore_ascii_case(&t[half..]) {
            return t[..half].trim().to_string();
        }
    }
    let parts: Vec<&str> = t.split_whitespace().collect();
    if parts.len() >= 2 && parts.len() % 2 == 0 {
        let mid = parts.len() / 2;
        if parts[..mid] == parts[mid..] {
            return parts[..mid].join(" ");
        }
    }
    t.to_string()
}

fn parse_u32_clean(s: &str) -> Option<u32> {
    let cleaned = s.trim().replace(',', "");
    if cleaned.chars().all(|c| c.is_ascii_digit()) && !cleaned.is_empty() {
        cleaned.parse::<u32>().ok()
    } else {
        None
    }
}

fn parse_f64_clean(s: &str) -> Option<f64> {
    let cleaned = s.trim().replace(',', "");
    cleaned.parse::<f64>().ok()
}

/// Split jammed Crystal Reports numeric token like `"241913.3019"` -> `(2419, 1, 3.3019)`
/// only when a standard parser sees a single merged cell.
fn parse_mayur_mm_qty_sqm_fallback(s: &str) -> Option<(f64, u32, f64)> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"^(\d{3,4})(\d{1,2})(\d+\.\d{3,4})$").unwrap());
    let c = re.captures(s.trim())?;
    let h = c.get(1)?.as_str().parse::<f64>().ok()?;
    let q = c.get(2)?.as_str().parse::<u32>().ok()?;
    let sqm = c.get(3)?.as_str().parse::<f64>().ok()?;
    if (50.0..=5000.0).contains(&h) && (1..=500).contains(&q) && sqm > 0.0 && sqm < 100.0 {
        Some((h, q, sqm))
    } else {
        None
    }
}

/// Parse BOTH real Excel InfoTech / Crystal Reports shop PDF formats accurately with exact `(x, y)` geometry!
pub fn parse_positioned_jobcard(
    words: &[PositionedWord],
    _file_name: &str,
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_all: bool,
    inventory: &[InventoryItem],
) -> Option<ParsedDocument> {
    if words.is_empty() {
        return None;
    }
    let rows = group_words_into_rows(words, 4.5);
    let full_upper = rows
        .iter()
        .map(row_text)
        .collect::<Vec<_>>()
        .join("\n")
        .to_uppercase();

    // Format 1: Mayur Mirror / Plant Sectioned Job Card (`[Glass A]` + `Total Sqr Mtr`)
    if full_upper.contains("[GLASS") || (full_upper.contains("TOTAL SQR") && full_upper.contains("HEIGHT")) {
        return Some(parse_mayur_sectioned(
            &rows,
            always_cut_csv,
            skip_csv,
            apply_exclusions_all,
            inventory,
        ));
    }

    // Format 2: Variety Glass Emporium Tabular Job Card (`Actual (MM)` + `Actual (INCH)` + `Description`)
    let compact = full_upper.replace(' ', "");
    if full_upper.contains("ACTUAL (MM)")
        || compact.contains("ACTUAL(MM)")
        || (compact.contains("DESCRIPTION") && compact.contains("VARIETYGLASS"))
        || (compact.contains("ACTUAL(INCH)") && compact.contains("CUT"))
    {
        return Some(parse_variety_tabular(
            &rows,
            always_cut_csv,
            skip_csv,
            apply_exclusions_all,
            inventory,
        ));
    }

    None
}

fn parse_mayur_sectioned(
    rows: &[PdfRow],
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_all: bool,
    inventory: &[InventoryItem],
) -> ParsedDocument {
    let mut order_no = String::new();
    let mut customer_name = String::new();
    let mut order_date = String::new();
    let firm = "MAYUR".to_string();

    static RE_DATE: OnceLock<Regex> = OnceLock::new();
    let re_date = RE_DATE.get_or_init(|| Regex::new(r"\b(\d{2}/\d{2}/\d{4}|\d{2}-\d{2}-\d{4})\b").unwrap());
    static RE_ORD: OnceLock<Regex> = OnceLock::new();
    let re_ord = RE_ORD.get_or_init(|| Regex::new(r"(?i)order\s+no\.?\s*[:\-]?\s*(\d{3,10}|[A-Z0-9/\-]{3,16})").unwrap());
    static RE_CUST: OnceLock<Regex> = OnceLock::new();
    let re_cust = RE_CUST.get_or_init(|| Regex::new(r"(?i)customer\s*[:\-]\s*(.+)$").unwrap());

    let mut col_sr = 47.0f32;
    let mut col_h = 78.0f32;
    let mut col_w = 126.0f32;
    let mut col_h_in = 171.0f32;
    let mut col_w_in = 219.0f32;
    let mut col_qty = 264.0f32;
    let mut col_sqm = 293.0f32;
    let mut col_hole = 360.0f32;
    let mut col_co = 465.0f32;
    let mut col_cep = 634.0f32;
    let mut col_rem = 680.0f32;
    let mut header_seen = false;
    let mut in_table = false;

    let mut sections: Vec<ParsedGlassSection> = Vec::new();
    let mut cur_glass: Option<String> = None;
    let mut cur_pieces: Vec<ParsedPiece> = Vec::new();
    let mut cur_cep_note = String::new();

    let flush = |cur_glass: &mut Option<String>,
                 cur_pieces: &mut Vec<ParsedPiece>,
                 cur_cep_note: &mut String,
                 sections: &mut Vec<ParsedGlassSection>| {
        if let Some(gl) = cur_glass.take() {
            if !cur_pieces.is_empty() {
                let thickness_mm = extract_thickness_mm(&gl);
                let norm = short_glass_label(&gl);
                let total_qty: u32 = cur_pieces.iter().map(|p| p.qty).sum();
                let total_sqft = round2(cur_pieces.iter().map(|p| p.sqft).sum());
                let (cut_ok, reason) = evaluate_cut_here_glass(
                    &gl,
                    &firm,
                    always_cut_csv,
                    skip_csv,
                    apply_exclusions_all,
                );
                let stock_matched_qty: i64 = inventory
                    .iter()
                    .filter(|inv| {
                        glasses_strictly_compatible(&gl, thickness_mm, &inv.item_name, inv.thickness_mm).0
                    })
                    .map(|inv| inv.qty.max(0))
                    .sum();
                let pol = if !cur_cep_note.is_empty() {
                    format!("CEP ({})", cur_cep_note.trim())
                } else {
                    "CEP".into()
                };
                sections.push(ParsedGlassSection {
                    glass_name: gl,
                    normalized_label: norm,
                    thickness_mm,
                    polish: pol,
                    total_qty,
                    total_sqft,
                    farma_alert: String::new(),
                    cut_here_default: cut_ok,
                    cut_here_reason: reason,
                    stock_matched_qty,
                    pieces: std::mem::take(cur_pieces),
                });
                cur_cep_note.clear();
            }
        }
    };

    for row in rows {
        let rt = row_text(row);
        let ru = rt.to_uppercase();

        if order_no.is_empty() {
            if let Some(c) = re_ord.captures(&rt) {
                order_no = c.get(1).unwrap().as_str().trim().to_string();
            }
        }
        if customer_name.is_empty() {
            if let Some(c) = re_cust.captures(&rt) {
                let raw = c.get(1).unwrap().as_str().trim();
                let cut = ["DATE", "PI NO", "DELIVERY"]
                    .iter()
                    .filter_map(|k| raw.to_uppercase().find(k))
                    .min()
                    .unwrap_or(raw.len());
                customer_name = dedup_faux_bold_text(raw[..cut].trim());
            }
        }
        if order_date.is_empty() && ru.contains("DATE") && !ru.contains("DELIVERY") {
            if let Some(c) = re_date.captures(&rt) {
                order_date = c.get(1).unwrap().as_str().to_string();
            }
        }

        // Section heading: `[Glass A] Heat Strengthened IMP 8 MM MORU`
        if ru.contains("[GLASS") {
            flush(&mut cur_glass, &mut cur_pieces, &mut cur_cep_note, &mut sections);
            let title = if let Some(idx) = rt.find(']') {
                rt[idx + 1..].trim().to_string()
            } else {
                rt.trim().to_string()
            };
            if !title.is_empty() {
                cur_glass = Some(title);
            }
            in_table = false;
            continue;
        }

        if ru.contains("EXCEL INFOTECH")
            || ru.contains("MAYUR MIRROR")
            || ru.contains("SANWER ROAD")
            || ru.contains("SALES ORDER")
            || ru.contains("GRAND TOTAL")
            || ru.contains("CHECKED BY")
            || ru.contains("ALL GLASSES ARE CHECKED")
            || ru.contains("PI NO.")
            || ru.contains("ORDER AT")
            || ru.contains("CUSTOMER :")
            || ru.contains("ORDER NO.")
        {
            continue;
        }

        // Header row -> dynamically update column X centers
        if ru.contains("HEIGHT") && ru.contains("WIDTH") && ru.contains("QTY") {
            let mut h_xs = Vec::new();
            let mut w_xs = Vec::new();
            for wd in &row.words {
                let u = wd.text.trim().to_uppercase();
                if u.starts_with("SR") || u == "S" {
                    col_sr = wd.x;
                } else if u == "HEIGHT" {
                    h_xs.push(wd.x);
                } else if u == "WIDTH" {
                    w_xs.push(wd.x);
                } else if u == "QTY" {
                    col_qty = wd.x;
                } else if u.contains("SQR") || u.contains("MTR") {
                    col_sqm = wd.x;
                } else if u.contains("HOLE") {
                    col_hole = wd.x;
                } else if u == "CO" {
                    col_co = wd.x;
                } else if u == "CEP" {
                    col_cep = wd.x;
                } else if u.contains("REMARK") {
                    col_rem = wd.x;
                }
            }
            h_xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            w_xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(&hx) = h_xs.first() { col_h = hx; }
            if h_xs.len() >= 2 { col_h_in = h_xs[1]; }
            if let Some(&wx) = w_xs.first() { col_w = wx; }
            if w_xs.len() >= 2 { col_w_in = w_xs[1]; }
            header_seen = true;
            in_table = true;
            continue;
        }

        if ru.contains("INCH") && ru.contains("NO.") {
            continue;
        }

        if ru.starts_with("TOTAL") || ru.contains("TOTAL :") {
            flush(&mut cur_glass, &mut cur_pieces, &mut cur_cep_note, &mut sections);
            in_table = false;
            continue;
        }

        if header_seen && cur_glass.is_some() && (in_table || row.page > 1) {
            let mut sr = String::new();
            let mut h_mm = 0.0f64;
            let mut w_mm = 0.0f64;
            let mut qty = 0u32;
            let mut sqm = 0.0f64;
            let mut holes = 0u32;
            let mut cutouts = 0u32;
            let mut rem_parts = Vec::new();
            let mut cep_parts = Vec::new();

            for wd in &row.words {
                let x = wd.x;
                let tx = wd.text.trim();
                let candidates = [
                    ((x - col_sr).abs(), "SR"),
                    ((x - col_h).abs(), "H"),
                    ((x - col_w).abs(), "W"),
                    ((x - col_h_in).abs(), "HIN"),
                    ((x - col_w_in).abs(), "WIN"),
                    ((x - col_qty).abs(), "QTY"),
                    ((x - col_sqm).abs(), "SQM"),
                    ((x - col_hole).abs(), "HOLE"),
                    ((x - col_co).abs(), "CO"),
                    ((x - col_cep).abs(), "CEP"),
                    ((x - col_rem).abs(), "REM"),
                ];
                let col = if x >= col_rem - 15.0 {
                    "REM"
                } else {
                    candidates
                        .iter()
                        .min_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                        .map(|c| c.1)
                        .unwrap_or("REM")
                };

                match col {
                    "SR" => if sr.is_empty() && parse_u32_clean(tx).is_some() { sr = tx.to_string(); },
                    "H" => {
                        if let Some((hh, qq, ss)) = parse_mayur_mm_qty_sqm_fallback(tx) {
                            h_mm = hh;
                            if qty == 0 { qty = qq; }
                            if sqm == 0.0 { sqm = ss; }
                        } else if let Some(v) = parse_f64_clean(tx) {
                            h_mm = v;
                        }
                    }
                    "W" => if let Some(v) = parse_f64_clean(tx) { w_mm = v; },
                    "QTY" => if let Some(v) = parse_u32_clean(tx) { qty = v; },
                    "SQM" => if let Some(v) = parse_f64_clean(tx) { sqm = v; },
                    "HOLE" => if let Some(v) = parse_u32_clean(tx) { holes += v; },
                    "CO" => if let Some(v) = parse_u32_clean(tx) { cutouts += v; },
                    "CEP" => if !tx.is_empty() { cep_parts.push(tx.to_string()); },
                    "REM" => if !tx.is_empty() { rem_parts.push(tx.to_string()); },
                    _ => {}
                }
            }

            if !sr.is_empty() && (50.0..=5000.0).contains(&h_mm) && (50.0..=5000.0).contains(&w_mm) && qty > 0 {
                if !cep_parts.is_empty() && cur_cep_note.is_empty() {
                    cur_cep_note = cep_parts.join(" ");
                }
                let sqft = if sqm > 0.0 {
                    round2(sqm * SQM_TO_SQFT)
                } else {
                    round2(((h_mm * w_mm) / MM2_TO_SQFT_DIV) * qty as f64)
                };
                cur_pieces.push(ParsedPiece {
                    sr,
                    height_mm: h_mm,
                    width_mm: w_mm,
                    qty,
                    sqft,
                    polish: if cep_parts.is_empty() { "CEP".into() } else { format!("CEP {}", cep_parts.join(" ")) },
                    holes,
                    cutouts,
                    remarks: rem_parts.join(" "),
                });
            }
        }
    }
    flush(&mut cur_glass, &mut cur_pieces, &mut cur_cep_note, &mut sections);

    let total_qty: u32 = sections.iter().map(|s| s.total_qty).sum();
    let total_sqft = round2(sections.iter().map(|s| s.total_sqft).sum());
    let glass_summary = sections
        .iter()
        .map(|s| format!("{} ({} pcs)", s.normalized_label, s.total_qty))
        .collect::<Vec<_>>()
        .join(", ");

    ParsedDocument {
        doc_type: "JOB_CARD_SECTIONED".into(),
        blocked_reason: String::new(),
        order_no,
        customer_name,
        order_date,
        firm,
        glass_summary,
        total_qty,
        total_sqft,
        sections,
    }
}

fn parse_variety_tabular(
    rows: &[PdfRow],
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_all: bool,
    inventory: &[InventoryItem],
) -> ParsedDocument {
    let mut order_no = String::new();
    let mut customer_name = String::new();
    let mut order_date = String::new();
    let firm = "VARIETY".to_string();

    static RE_DATE: OnceLock<Regex> = OnceLock::new();
    let re_date = RE_DATE.get_or_init(|| Regex::new(r"\b(\d{2}/\d{2}/\d{4}|\d{2}-\d{2}-\d{4})\b").unwrap());
    static RE_INV: OnceLock<Regex> = OnceLock::new();
    let re_inv = RE_INV.get_or_init(|| Regex::new(r"(?i)in[vy]\.?\s*no\.?\s*[:\-]?\s*([A-Z0-9/\-]{3,20})").unwrap());

    let mut col_sn_x = 31.0f32;
    let mut col_desc_x = 67.0f32;
    let mut col_rem_x = 147.0f32;
    let mut col_mm_w = 204.0f32;
    let mut col_mm_h = 233.0f32;
    let mut col_qty = 341.0f32;
    let mut col_hole = 366.0f32;
    let mut col_co = 417.0f32;
    let mut in_table = false;
    let mut mm_zone_left = 182.0f32;
    let mut mm_zone_right = 266.0f32;

    let mut cur_glass = String::new();
    let mut section_map: Vec<(String, Vec<ParsedPiece>)> = Vec::new();

    for row in rows {
        let rt = row_text(row);
        let ru = rt.to_uppercase();

        if order_no.is_empty() {
            if let Some(c) = re_inv.captures(&rt) {
                let raw_ord = c.get(1).unwrap().as_str().trim().to_uppercase();
                order_no = raw_ord.trim_start_matches("SPI").to_string();
                if order_no.is_empty() { order_no = raw_ord; }
            }
        }
        if customer_name.is_empty() && (ru.contains("M/S") || ru.starts_with("M/S")) {
            let party_words: Vec<&str> = row
                .words
                .iter()
                .filter(|w| w.x >= 45.0 && w.x < 390.0)
                .map(|w| w.text.as_str())
                .filter(|t| !t.eq_ignore_ascii_case("M/s") && !t.eq_ignore_ascii_case("M/s :") && *t != ":")
                .collect();
            let raw_p = party_words.join(" ");
            let cut = ["INV", "DATE", "MOB"]
                .iter()
                .filter_map(|k| raw_p.to_uppercase().find(k))
                .min()
                .unwrap_or(raw_p.len());
            customer_name = dedup_faux_bold_text(raw_p[..cut].trim().trim_start_matches(':').trim());
        }
        if order_date.is_empty() && ru.contains("DATE") {
            if let Some(c) = re_date.captures(&rt) {
                order_date = c.get(1).unwrap().as_str().to_string();
            }
        }

        if ru.contains("EXCEL INFOTECH")
            || ru.contains("VARIETY GLASS")
            || ru.contains("KANCHAN BAGH")
            || ru.contains("SALES ORDER")
            || ru.starts_with("FOR ")
        {
            if ru.starts_with("FOR ") {
                in_table = false;
            }
            continue;
        }

        if ru.contains("ACTUAL (MM)") || ru.contains("ACTUAL(MM)") {
            for wd in &row.words {
                let u = wd.text.to_uppercase();
                if u.contains("ACTUAL") && u.contains("MM") {
                    mm_zone_left = wd.x - 24.0;
                    mm_zone_right = wd.x + 60.0;
                }
            }
            in_table = true;
            continue;
        }

        if in_table && (ru.contains("DESCRIPTION") || ru.contains("QTY")) {
            for wd in &row.words {
                let u = wd.text.to_uppercase();
                if u == "S N" || u == "SN" || u == "SR" {
                    col_sn_x = wd.x;
                } else if u.contains("DESCRIPTION") {
                    col_desc_x = wd.x;
                } else if u.contains("REMARK") {
                    col_rem_x = wd.x;
                } else if u == "QTY" {
                    col_qty = wd.x;
                } else if u == "HOLE" {
                    col_hole = wd.x;
                }
            }
            continue;
        }

        if in_table && ru.contains("WIDTH") && ru.contains("HEIGHT") {
            let mut ws = Vec::new();
            let mut hs = Vec::new();
            for wd in &row.words {
                let u = wd.text.to_uppercase();
                if u == "WIDTH" { ws.push(wd.x); }
                if u == "HEIGHT" { hs.push(wd.x); }
                if u == "OUT" { col_co = wd.x; }
            }
            ws.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            hs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            if let Some(&x) = ws.first() { col_mm_w = x; mm_zone_left = x - 24.0; }
            if let Some(&x) = hs.first() { col_mm_h = x; mm_zone_right = x + 32.0; }
            continue;
        }

        if in_table && ru.starts_with("TOTAL") {
            in_table = false;
            continue;
        }

        if in_table {
            let mut sr = String::new();
            let mut desc_parts = Vec::new();
            let mut rem_parts = Vec::new();
            let mut w_mm = 0.0f64;
            let mut h_mm = 0.0f64;
            let mut qty = 0u32;
            let mut holes = 0u32;
            let mut cutouts = 0u32;

            let desc_left = (col_sn_x + 12.0).min(col_desc_x - 4.0);
            for wd in &row.words {
                let x = wd.x;
                let tx = wd.text.trim();
                if x < desc_left {
                    if sr.is_empty() && parse_u32_clean(tx).is_some() {
                        sr = tx.to_string();
                    }
                } else if x < col_rem_x - 8.0 {
                    desc_parts.push(tx.to_string());
                } else if x < mm_zone_left {
                    rem_parts.push(tx.to_string());
                } else if x <= mm_zone_right {
                    let d_w = (x - col_mm_w).abs();
                    let d_h = (x - col_mm_h).abs();
                    if let Some(v) = parse_f64_clean(tx) {
                        if d_w <= d_h && w_mm == 0.0 {
                            w_mm = v;
                        } else {
                            h_mm = v;
                        }
                    }
                } else if (x - col_qty).abs() < 26.0 {
                    if let Some(v) = parse_u32_clean(tx) { qty = v; }
                } else if (x - col_hole).abs() < 18.0 {
                    if let Some(v) = parse_u32_clean(tx) { holes += v; }
                } else if (x - col_co).abs() < 18.0 {
                    if let Some(v) = parse_u32_clean(tx) { cutouts += v; }
                }
            }

            let desc_line = desc_parts.join(" ").trim().to_string();
            if !desc_line.is_empty() && extract_thickness_mm(&desc_line) > 0.0 {
                cur_glass = desc_line.clone();
            }

            if !sr.is_empty() && (50.0..=5000.0).contains(&w_mm) && (50.0..=5000.0).contains(&h_mm) && qty > 0 {
                let gl = if !cur_glass.is_empty() {
                    cur_glass.clone()
                } else {
                    "UNKNOWN GLASS".into()
                };
                let sqft = round2(((w_mm * h_mm) / MM2_TO_SQFT_DIV) * qty as f64);
                let piece = ParsedPiece {
                    sr,
                    height_mm: h_mm,
                    width_mm: w_mm,
                    qty,
                    sqft,
                    polish: if extract_thickness_mm(&gl) > 5.0 { "CEP".into() } else { "RG".into() },
                    holes,
                    cutouts,
                    remarks: rem_parts.join(" "),
                };
                if let Some(entry) = section_map.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(&gl)) {
                    entry.1.push(piece);
                } else {
                    section_map.push((gl, vec![piece]));
                }
            }
        }
    }

    let sections: Vec<ParsedGlassSection> = section_map
        .into_iter()
        .map(|(gl, pieces)| {
            let thickness_mm = extract_thickness_mm(&gl);
            let norm = short_glass_label(&gl);
            let total_qty: u32 = pieces.iter().map(|p| p.qty).sum();
            let total_sqft = round2(pieces.iter().map(|p| p.sqft).sum());
            let (cut_ok, reason) = evaluate_cut_here_glass(
                &gl,
                &firm,
                always_cut_csv,
                skip_csv,
                apply_exclusions_all,
            );
            let stock_matched_qty: i64 = inventory
                .iter()
                .filter(|inv| {
                    glasses_strictly_compatible(&gl, thickness_mm, &inv.item_name, inv.thickness_mm).0
                })
                .map(|inv| inv.qty.max(0))
                .sum();
            ParsedGlassSection {
                glass_name: gl,
                normalized_label: norm,
                thickness_mm,
                polish: if thickness_mm > 5.0 { "CEP".into() } else { "RG".into() },
                total_qty,
                total_sqft,
                farma_alert: String::new(),
                cut_here_default: cut_ok,
                cut_here_reason: reason,
                stock_matched_qty,
                pieces,
            }
        })
        .collect();

    let total_qty: u32 = sections.iter().map(|s| s.total_qty).sum();
    let total_sqft = round2(sections.iter().map(|s| s.total_sqft).sum());
    let glass_summary = sections
        .iter()
        .map(|s| format!("{} ({} pcs)", s.normalized_label, s.total_qty))
        .collect::<Vec<_>>()
        .join(", ");

    ParsedDocument {
        doc_type: "JOB_CARD_TABULAR".into(),
        blocked_reason: String::new(),
        order_no,
        customer_name,
        order_date,
        firm,
        glass_summary,
        total_qty,
        total_sqft,
        sections,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_dedup_and_split_crystal_tokens() {
        assert_eq!(dedup_faux_bold_text("ELASA GLASS ELASA GLASS"), "ELASA GLASS");
        assert_eq!(dedup_faux_bold_text("SHARMA"), "SHARMA");
        assert_eq!(
            parse_mayur_mm_qty_sqm_fallback("241913.3019"),
            Some((2419.0, 1, 3.3019))
        );
        assert_eq!(parse_mayur_mm_qty_sqm_fallback("800"), None);
    }

    #[test]
    fn synthetic_mayur_and_variety_positioned_jobcards_parse() {
        let w = |page: u32, x: f32, y: f32, text: &str| PositionedWord {
            page,
            x,
            y,
            text: text.to_string(),
        };

        // Synthetic Mayur sectioned job card
        let mayur_words = vec![
            w(1, 50.0, 780.0, "Order No. : 005896"),
            w(1, 50.0, 760.0, "Customer : ELASA GLASS TECHNOLOGY"),
            w(1, 400.0, 760.0, "Date : 31/12/2026"),
            w(1, 40.0, 730.0, "[Glass A]"),
            w(1, 100.0, 730.0, "Flat Toughened IMP 8 MM MORU"),
            w(1, 47.0, 710.0, "Sr"),
            w(1, 78.0, 710.0, "Height"),
            w(1, 126.0, 710.0, "Width"),
            w(1, 171.0, 710.0, "Height"),
            w(1, 219.0, 710.0, "Width"),
            w(1, 264.0, 710.0, "Qty"),
            w(1, 293.0, 710.0, "Sqr Mtr"),
            w(1, 360.0, 710.0, "Hole"),
            w(1, 465.0, 710.0, "CO"),
            w(1, 634.0, 710.0, "CEP"),
            w(1, 680.0, 710.0, "Remark"),
            w(1, 47.0, 690.0, "1"),
            w(1, 78.0, 690.0, "1200"),
            w(1, 126.0, 690.0, "800"),
            w(1, 264.0, 690.0, "2"),
            w(1, 293.0, 690.0, "1.9200"),
            w(1, 360.0, 690.0, "4"),
            w(1, 465.0, 690.0, "1"),
            w(1, 680.0, 690.0, "BLOCK"),
            w(1, 47.0, 670.0, "Total :"),
        ];
        let mdoc = parse_positioned_jobcard(&mayur_words, "m.pdf", "MORU", "", false, &[]).unwrap();
        assert_eq!(mdoc.doc_type, "JOB_CARD_SECTIONED");
        assert_eq!(mdoc.order_no, "005896");
        assert_eq!(mdoc.firm, "MAYUR");
        assert_eq!(mdoc.total_qty, 2);
        assert_eq!(mdoc.sections[0].pieces[0].holes, 4);
        assert_eq!(mdoc.sections[0].pieces[0].cutouts, 1);

        // Synthetic Variety tabular job card
        let variety_words = vec![
            w(1, 40.0, 790.0, "VARIETY GLASS EMPORIUM"),
            w(1, 30.0, 765.0, "M/s"),
            w(1, 60.0, 765.0, "MADHUSUDAN SHARMA"),
            w(1, 410.0, 765.0, "Inv. No. : SPI248842"),
            w(1, 410.0, 750.0, "Date : 21/11/2026"),
            w(1, 204.0, 725.0, "Actual (MM)"),
            w(1, 31.0, 710.0, "SN"),
            w(1, 67.0, 710.0, "Description"),
            w(1, 147.0, 710.0, "Remark"),
            w(1, 341.0, 710.0, "Qty"),
            w(1, 366.0, 710.0, "Hole"),
            w(1, 204.0, 696.0, "Width"),
            w(1, 233.0, 696.0, "Height"),
            w(1, 417.0, 696.0, "Out"),
            w(1, 31.0, 678.0, "1"),
            w(1, 67.0, 678.0, "5MM CLR"),
            w(1, 204.0, 678.0, "838"),
            w(1, 233.0, 678.0, "1676"),
            w(1, 341.0, 678.0, "2"),
            w(1, 31.0, 658.0, "Total"),
        ];
        let vdoc = parse_positioned_jobcard(&variety_words, "v.pdf", "", "", false, &[]).unwrap();
        assert_eq!(vdoc.doc_type, "JOB_CARD_TABULAR");
        assert_eq!(vdoc.order_no, "248842");
        assert_eq!(vdoc.firm, "VARIETY");
        assert_eq!(vdoc.customer_name, "MADHUSUDAN SHARMA");
        assert_eq!(vdoc.total_qty, 2);
        assert_eq!(vdoc.sections[0].pieces[0].width_mm, 838.0);
        assert_eq!(vdoc.sections[0].pieces[0].height_mm, 1676.0);
    }
}
