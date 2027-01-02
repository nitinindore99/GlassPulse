pub mod layout;

use crate::catalog::{
    evaluate_cut_here_glass, extract_thickness_mm, glasses_strictly_compatible, round2,
    short_glass_label, MM2_TO_SQFT_DIV,
};
use crate::db::InventoryItem;
use crate::error::{GlassPulseError, Result};
use crate::security::{is_excel_lock_present, snapshot_for_read};
use calamine::{open_workbook_auto, Data, Reader};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedPiece {
    pub sr: String,
    pub height_mm: f64,
    pub width_mm: f64,
    pub qty: u32,
    pub sqft: f64,
    pub polish: String,
    pub holes: u32,
    pub cutouts: u32,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedGlassSection {
    pub glass_name: String,
    pub normalized_label: String,
    pub thickness_mm: f64,
    pub polish: String,
    pub total_qty: u32,
    pub total_sqft: f64,
    pub farma_alert: String,
    pub cut_here_default: bool,
    pub cut_here_reason: String,
    pub stock_matched_qty: i64,
    pub pieces: Vec<ParsedPiece>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedDocument {
    pub doc_type: String, // JOB_CARD_SECTIONED | JOB_CARD_TABULAR | WORK_ORDER_GENERIC | BLOCKED_PI | IMAGE_PDF | APP_GENERATED
    pub blocked_reason: String,
    pub order_no: String,
    pub customer_name: String,
    pub order_date: String,
    pub firm: String,
    pub glass_summary: String,
    pub total_qty: u32,
    pub total_sqft: f64,
    pub sections: Vec<ParsedGlassSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelOrderRow {
    pub section: String, // TODAY | PREV | PEND | HISTORY
    pub order_no: String,
    pub customer_name: String,
    pub glass_name: String,
    pub qty: i64,
    pub sqft: f64,
    pub status: String,
    pub order_date: String,
    pub remarks: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelStockRow {
    pub brand: String,
    pub thickness_mm: f64,
    pub item_name: String,
    pub sheet_size: String,
    pub qty: i64,
    pub rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExcelSheetUsedRow {
    pub glass_desc: String,
    pub sheet_size: String,
    pub qty: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParsedExcelWorkbook {
    pub file_name: String,
    pub orders: Vec<ExcelOrderRow>,
    pub stock: Vec<ExcelStockRow>,
    pub sheets_used: Vec<ExcelSheetUsedRow>,
    pub warnings: Vec<String>,
}

const FARMA_KEYWORDS: &[&str] = &[
    "FARMA", "FERMA", "PHARMA", "फरमा", "फर्मा", "RENCH", "WRENCH", "RANCH", "रेंच", "TEMPLATE",
    "ARCH", "ROUND", "CIRCLE", "OVAL", "GOLE", "GOL", "CURVE CUT",
];

const GLASS_VARIETY_WORDS: &[&str] = &[
    "CLEAR", "CLR", "EXTRA", "MIRROR", "MIR", "TINT", "TINTED", "REFLECT", "REFL", "SOLAR",
    "FROST", "ACID", "ETCH", "SATIN", "MORU", "FLUTE", "FLUITE", "FLUTED", "RIBBED", "REEDED",
    "KOSUMI", "KASUMI", "OPTIMAX", "LACQ", "BACKPAINT", "LAM", "DGU", "ANTIQUE", "LINE", "FLOAT",
    "LOW-E", "LOWE", "BRONZE", "BROWN", "GREY", "GRAY", "BLUE", "GREEN", "GOLD", "GOLDEN",
    "COPPER", "WHITE", "BLACK", "PINK", "PURPLE", "ROSE", "AMBER", "TOUGHENED", "GLASS", "PLAIN",
    "ST 167", "ST167",
];

const NON_GLASS_MM_WORDS: &[&str] = &[
    "HOLE", "CUTOUT", "BEVEL", "GAP", "THK TAPE", "SPACER", "SCREW", "HINGE", "CHANNEL", "HANDLE",
    "PIPE", "ROD", "CLIP", "FRAME",
];

/// Convert Excel 1900-system serial date (e.g. `46385`) to ISO `YYYY-MM-DD` (`2026-12-29`).
pub fn excel_serial_to_iso(serial: f64) -> Option<String> {
    if !(20_000.0..=80_000.0).contains(&serial) {
        return None;
    }
    let days = serial.floor() as i64;
    let epoch = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)?;
    let dt = epoch.checked_add_signed(chrono::Duration::days(days))?;
    Some(dt.format("%Y-%m-%d").to_string())
}

fn cell_to_string(d: &Data) -> String {
    match d {
        Data::Empty => String::new(),
        Data::String(s) => s.trim().to_string(),
        Data::Float(f) => {
            if (*f - f.round()).abs() < 1e-6 {
                format!("{}", f.round() as i64)
            } else {
                format!("{:.2}", f)
            }
        }
        Data::Int(i) => i.to_string(),
        Data::Bool(b) => b.to_string(),
        Data::DateTime(dt) => excel_serial_to_iso(dt.as_f64()).unwrap_or_else(|| dt.to_string()),
        Data::DateTimeIso(s) | Data::DurationIso(s) => s.trim().to_string(),
        Data::Error(_) => String::new(),
    }
}

fn cell_to_date_string(d: &Data) -> String {
    match d {
        Data::Float(f) => excel_serial_to_iso(*f).unwrap_or_else(|| cell_to_string(d)),
        Data::Int(i) => excel_serial_to_iso(*i as f64).unwrap_or_else(|| i.to_string()),
        Data::DateTime(dt) => excel_serial_to_iso(dt.as_f64()).unwrap_or_else(|| dt.to_string()),
        _ => {
            let s = cell_to_string(d);
            if let Ok(n) = s.parse::<f64>() {
                excel_serial_to_iso(n).unwrap_or(s)
            } else {
                s
            }
        }
    }
}

fn cell_to_f64(d: &Data) -> f64 {
    match d {
        Data::Float(f) => *f,
        Data::Int(i) => *i as f64,
        Data::String(s) => s.replace(',', "").trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Non-locking Excel reader: snapshots the workbook to a temp file first so users NEVER
/// get "file in use / read-only" errors even while Excel is open on Windows!
pub fn parse_excel_non_locking(path: &Path) -> Result<ParsedExcelWorkbook> {
    if !path.exists() {
        return Err(GlassPulseError::NotFound(format!(
            "Excel file not found: {}",
            path.display()
        )));
    }
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| format!(".{}", s.to_lowercase()))
        .unwrap_or_else(|| ".xlsx".into());

    let mut warnings = Vec::new();
    if is_excel_lock_present(path) {
        warnings.push("Excel lock file (~$) detected — read safely via non-locking snapshot.".into());
    }

    let snap = snapshot_for_read(path, &ext)?;
    let mut wb =
        open_workbook_auto(&snap).map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    let sheet_names = wb.sheet_names().to_vec();

    let mut orders = Vec::new();
    let mut stock = Vec::new();
    let mut sheets_used = Vec::new();

    for name in &sheet_names {
        let upper = name.trim().to_uppercase();
        let Ok(range) = wb.worksheet_range(name) else {
            continue;
        };

        if upper == "CUTTING" {
            let mut cur_sec = "PEND";
            let mut in_sheet_used = false;
            let mut col_map: HashMap<&'static str, usize> = HashMap::new();
            col_map.insert("ord", 1);
            col_map.insert("cust", 2);
            col_map.insert("gl", 3);
            col_map.insert("qty", 4);
            col_map.insert("sqft", 5);
            col_map.insert("st", 6);
            col_map.insert("dt", 7);
            col_map.insert("rem", 8);

            for row in range.rows() {
                let col_a = row.first().map(cell_to_string).unwrap_or_default().to_uppercase();
                let col_b = row.get(1).map(cell_to_string).unwrap_or_default();
                let col_c = row.get(2).map(cell_to_string).unwrap_or_default();
                let col_d = row.get(3).map(cell_to_string).unwrap_or_default();

                // Detect section banners (fixes Audit Bug #15: supports PRPENDING too!)
                if !col_a.is_empty() && col_c.is_empty() && col_d.is_empty() {
                    if col_a.contains("TODAY CUTTING") {
                        cur_sec = "TODAY";
                        in_sheet_used = false;
                        continue;
                    } else if col_a.contains("PROGRESS OF PREVIOUS")
                        || col_a.contains("PROGRESS AFTER")
                        || col_a.contains("PREVIOUS CUTTING")
                    {
                        cur_sec = "PREV";
                        in_sheet_used = false;
                        continue;
                    } else if col_a.contains("PENDING AT CUTTING")
                        || col_a.contains("PR PENDING")
                        || col_a.contains("PRPENDING")
                    {
                        cur_sec = "PEND";
                        in_sheet_used = false;
                        continue;
                    } else if col_a.contains("SHEET USED") || col_a.contains("SHEETS USED") {
                        in_sheet_used = true;
                        continue;
                    }
                }

                // Header row detection
                let row_upper: Vec<String> = row.iter().map(|c| cell_to_string(c).to_uppercase()).collect();
                if row_upper.iter().any(|h| h.contains("ORDER") || h == "SPI")
                    && row_upper.iter().any(|h| h.contains("PARTY") || h.contains("CUSTOMER"))
                {
                    for (ci, h) in row_upper.iter().enumerate() {
                        if h.contains("DATE") || h.contains("SINCE") {
                            col_map.insert("dt", ci);
                        } else if (h.contains("ORDER") && !h.contains("STATUS") && !h.contains("STAGE"))
                            || h == "SPI"
                            || h.contains("ORD NO")
                            || h.contains("ORD#")
                        {
                            col_map.insert("ord", ci);
                        } else if h.contains("PARTY") || h.contains("CUSTOMER") {
                            col_map.insert("cust", ci);
                        } else if h.contains("GLASS") || h.contains("ITEM") {
                            col_map.insert("gl", ci);
                        } else if h == "QTY" || h.contains("PCS") {
                            col_map.insert("qty", ci);
                        } else if h.contains("SQFT") || h.contains("SQ") {
                            col_map.insert("sqft", ci);
                        } else if h.contains("STATUS") || h.contains("STAGE") {
                            col_map.insert("st", ci);
                        } else if h.contains("NOTE") || h.contains("REMARK") {
                            col_map.insert("rem", ci);
                        }
                    }
                    continue;
                }

                if in_sheet_used {
                    let mm_s = col_b.trim();
                    let it_s = col_c.trim();
                    let sz_s = col_d.trim();
                    let q = row.get(4).map(cell_to_f64).unwrap_or(0.0).round() as i64;
                    if mm_s.eq_ignore_ascii_case("MM") || it_s.eq_ignore_ascii_case("ITEM") {
                        continue;
                    }
                    if !it_s.is_empty() && q > 0 {
                        // Fixes Audit Bug #25: avoid dangling "MM CLEAR" when mm_s is blank!
                        let desc = if mm_s.is_empty() {
                            it_s.to_string()
                        } else {
                            format!("{} MM {}", mm_s, it_s)
                        };
                        sheets_used.push(ExcelSheetUsedRow {
                            glass_desc: desc,
                            sheet_size: sz_s.to_string(),
                            qty: q,
                        });
                    }
                    continue;
                }

                let ord = row.get(*col_map.get("ord").unwrap_or(&1)).map(cell_to_string).unwrap_or_default();
                let cust = row.get(*col_map.get("cust").unwrap_or(&2)).map(cell_to_string).unwrap_or_default();
                let gl = row.get(*col_map.get("gl").unwrap_or(&3)).map(cell_to_string).unwrap_or_default();
                if ord.to_uppercase().contains("TOTAL") || cust.to_uppercase().contains("TOTAL") {
                    continue;
                }
                if (ord.is_empty() && cust.is_empty()) || gl.is_empty() {
                    continue;
                }
                let qty = row.get(*col_map.get("qty").unwrap_or(&4)).map(cell_to_f64).unwrap_or(0.0).round() as i64;
                let sqft = round2(row.get(*col_map.get("sqft").unwrap_or(&5)).map(cell_to_f64).unwrap_or(0.0));
                let status = row.get(*col_map.get("st").unwrap_or(&6)).map(cell_to_string).unwrap_or_default();
                let dt = row.get(*col_map.get("dt").unwrap_or(&7)).map(cell_to_date_string).unwrap_or_default();
                let rem = row.get(*col_map.get("rem").unwrap_or(&8)).map(cell_to_string).unwrap_or_default();

                orders.push(ExcelOrderRow {
                    section: cur_sec.to_string(),
                    order_no: ord, // Preserve leading zeros! (Fixes Bug #26)
                    customer_name: cust,
                    glass_name: gl,
                    qty,
                    sqft,
                    status,
                    order_date: dt,
                    remarks: rem,
                });
            }
        } else if !matches!(upper.as_str(), "SATISFACTION" | "W O" | "WO") {
            // Detect Brand Stock sheets (requires MM, ITEM/GLASS/DESC, QTY/STOCK/PCS)
            if range.height() < 3 || range.width() < 4 {
                continue;
            }
            let mut hdr_row_idx = None;
            let mut c_mm = None;
            let mut c_item = None;
            let mut c_qty = None;
            let mut c_size = None;
            let mut c_rate = None;

            for r_idx in 0..range.height().min(6) {
                let mut found_mm = None;
                let mut found_item = None;
                let mut found_qty = None;
                let mut found_size = None;
                let mut found_rate = None;
                for c_idx in 0..range.width() {
                    let h = range
                        .get((r_idx, c_idx))
                        .map(cell_to_string)
                        .unwrap_or_default()
                        .to_uppercase();
                    if h == "MM" || h.contains("THICK") {
                        found_mm = Some(c_idx);
                    } else if h.contains("ITEM") || h.contains("GLASS") || h.contains("DESC") {
                        found_item = Some(c_idx);
                    } else if h == "QTY" || h.contains("STOCK") || h.contains("PCS") {
                        found_qty = Some(c_idx);
                    } else if h.contains("SIZE") || h.contains("DIM") {
                        found_size = Some(c_idx);
                    } else if h.contains("RATE") || h.contains("PRICE") {
                        found_rate = Some(c_idx);
                    }
                }
                if found_mm.is_some() && found_item.is_some() && found_qty.is_some() {
                    hdr_row_idx = Some(r_idx);
                    c_mm = found_mm;
                    c_item = found_item;
                    c_qty = found_qty;
                    c_size = found_size;
                    c_rate = found_rate;
                    break;
                }
            }

            if let (Some(hi), Some(cm), Some(ci), Some(cq)) = (hdr_row_idx, c_mm, c_item, c_qty) {
                for r_idx in (hi + 1)..range.height() {
                    let item_name = range.get((r_idx, ci)).map(cell_to_string).unwrap_or_default();
                    if item_name.is_empty() || item_name.to_uppercase().contains("TOTAL") {
                        continue;
                    }
                    let mm = range.get((r_idx, cm)).map(cell_to_f64).unwrap_or(0.0);
                    let qty = range.get((r_idx, cq)).map(cell_to_f64).unwrap_or(0.0).round() as i64;
                    let size = c_size
                        .and_then(|c| range.get((r_idx, c)))
                        .map(cell_to_string)
                        .unwrap_or_default();
                    let rate = c_rate
                        .and_then(|c| range.get((r_idx, c)))
                        .map(cell_to_f64)
                        .unwrap_or(0.0);
                    stock.push(ExcelStockRow {
                        brand: upper.clone(),
                        thickness_mm: if mm > 0.0 { mm } else { extract_thickness_mm(&item_name) },
                        item_name,
                        sheet_size: size,
                        qty,
                        rate,
                    });
                }
            }
        }
    }

    Ok(ParsedExcelWorkbook {
        file_name: path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string(),
        orders,
        stock,
        sheets_used,
        warnings,
    })
}

/// Extract plain text from a PDF file using pure-Rust `lopdf` (non-locking snapshot read).
pub fn extract_pdf_text(path: &Path) -> Result<String> {
    if !path.exists() {
        return Err(GlassPulseError::NotFound(format!(
            "PDF not found: {}",
            path.display()
        )));
    }
    let snap = snapshot_for_read(path, ".pdf")?;
    let doc = lopdf::Document::load(&snap).map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    let page_nums: Vec<u32> = doc.get_pages().keys().copied().collect();
    let mut out = String::new();
    for p in page_nums {
        if let Ok(txt) = doc.extract_text(&[p]) {
            out.push_str(&txt);
            out.push('\n');
        }
    }
    Ok(out)
}

/// Smart non-locking PDF order parser:
/// 1. Extracts `(page, x, y)` positioned words directly from PDF content streams.
/// 2. Checks app-generated / commercial-PI guardrails (unless `manual_mode` or explicit Job Card).
/// 3. Uses coordinate-aware parser (`layout::parse_positioned_jobcard`) for Mayur sectioned
///    and Variety tabular Crystal Reports PDFs.
/// 4. Falls back to flat-text `parse_order_text` for generic work orders or other layouts.
pub fn parse_pdf_file_smart(
    path: &Path,
    manual_mode: bool,
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_all: bool,
    inventory: &[InventoryItem],
) -> Result<ParsedDocument> {
    if !path.exists() {
        return Err(GlassPulseError::NotFound(format!(
            "PDF not found: {}",
            path.display()
        )));
    }
    let fname = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
    let words = layout::extract_pdf_positioned_words(path).unwrap_or_default();

    if !words.is_empty() {
        let rows = layout::group_words_into_rows(&words, 4.5);
        let pos_text = rows
            .iter()
            .map(|r| {
                r.words
                    .iter()
                    .map(|w| w.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join("\n");
        let pos_upper = pos_text.to_uppercase();
        let pos_compact = pos_upper.replace(' ', "");
        let fname_u = fname.to_uppercase();

        for marker in [
            "CUTTING TEAM SLIP",
            "MODERN DISPATCH WORK ORDER",
            "2D CUTTING PLAN",
            "GLASSPULSE AUTO-CAPTURE TEST",
            "NITOMATION AUTO-CAPTURE TEST",
            "NIT CORE AUTO-CAPTURE TEST",
        ] {
            if pos_upper.contains(marker) {
                return Ok(ParsedDocument {
                    doc_type: "APP_GENERATED".into(),
                    blocked_reason: format!("App-generated document ({})", marker),
                    order_no: String::new(),
                    customer_name: String::new(),
                    order_date: String::new(),
                    firm: String::new(),
                    glass_summary: String::new(),
                    total_qty: 0,
                    total_sqft: 0.0,
                    sections: Vec::new(),
                });
            }
        }

        let is_explicit_jobcard = pos_upper.contains("[GLASS")
            || pos_upper.contains("ACTUAL (MM)")
            || pos_compact.contains("ACTUAL(MM)")
            || pos_upper.contains("ACTUAL (INCH)")
            || pos_compact.contains("ACTUAL(INCH)")
            || pos_upper.contains("JOB CARD")
            || pos_upper.contains("JOB WORK ORDER");

        if !manual_mode && !is_explicit_jobcard {
            for kw in [
                "PROFORMA INVOICE",
                "PERFORMA INVOICE",
                "QUOTATION",
                "ESTIMATE",
                "TAX INVOICE",
                "SALES APPROVAL",
                "S APPROVAL",
                "APPROVAL SHEET",
                "APPROVAL SLIP",
                "APPROVAL COPY",
            ] {
                if pos_upper.contains(kw) || fname_u.contains(kw) {
                    return Ok(ParsedDocument {
                        doc_type: "BLOCKED_PI".into(),
                        blocked_reason: format!("Filtered out commercial document ({})", kw),
                        order_no: String::new(),
                        customer_name: String::new(),
                        order_date: String::new(),
                        firm: String::new(),
                        glass_summary: String::new(),
                        total_qty: 0,
                        total_sqft: 0.0,
                        sections: Vec::new(),
                    });
                }
            }
        }

        if let Some(doc) = layout::parse_positioned_jobcard(
            &words,
            fname,
            always_cut_csv,
            skip_csv,
            apply_exclusions_all,
            inventory,
        ) {
            if !doc.sections.is_empty() {
                return Ok(doc);
            }
        }

        // Fall back to flat text extraction if layout parser didn't find sections
        let flat_txt = extract_pdf_text(path).unwrap_or_default();
        let chosen_txt = if flat_txt.trim().is_empty() {
            pos_text
        } else {
            flat_txt
        };
        return Ok(parse_order_text(
            &chosen_txt,
            fname,
            manual_mode,
            always_cut_csv,
            skip_csv,
            apply_exclusions_all,
            inventory,
        ));
    }

    let txt = extract_pdf_text(path)?;
    Ok(parse_order_text(
        &txt,
        fname,
        manual_mode,
        always_cut_csv,
        skip_csv,
        apply_exclusions_all,
        inventory,
    ))
}

/// Classify & parse extracted order/job card text (fixes Audit Bugs #3, #5, #6, #7, #8!).
pub fn parse_order_text(
    text: &str,
    file_name: &str,
    manual_mode: bool,
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_all: bool,
    inventory: &[InventoryItem],
) -> ParsedDocument {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return ParsedDocument {
            doc_type: "IMAGE_PDF".into(),
            blocked_reason: "No selectable text found (scanned/image PDF)".into(),
            order_no: String::new(),
            customer_name: String::new(),
            order_date: String::new(),
            firm: String::new(),
            glass_summary: String::new(),
            total_qty: 0,
            total_sqft: 0.0,
            sections: Vec::new(),
        };
    }

    let upper = trimmed.to_uppercase();
    let fname_u = file_name.to_uppercase();

    for marker in [
        "CUTTING TEAM SLIP",
        "MODERN DISPATCH WORK ORDER",
        "2D CUTTING PLAN",
        "GLASSPULSE AUTO-CAPTURE TEST",
        "NITOMATION AUTO-CAPTURE TEST",
        "NIT CORE AUTO-CAPTURE TEST",
    ] {
        if upper.contains(marker) {
            return ParsedDocument {
                doc_type: "APP_GENERATED".into(),
                blocked_reason: format!("App-generated document ({})", marker),
                order_no: String::new(),
                customer_name: String::new(),
                order_date: String::new(),
                firm: String::new(),
                glass_summary: String::new(),
                total_qty: 0,
                total_sqft: 0.0,
                sections: Vec::new(),
            };
        }
    }

    let is_explicit_jobcard = upper.contains("[GLASS")
        || (upper.contains("ACTUAL (MM)") && upper.contains("ACTUAL (INCH)"))
        || upper.contains("JOB CARD")
        || upper.contains("JOB WORK ORDER");

    if !manual_mode && !is_explicit_jobcard {
        for kw in [
            "PROFORMA INVOICE",
            "PERFORMA INVOICE",
            "QUOTATION",
            "ESTIMATE",
            "TAX INVOICE",
            "SALES APPROVAL",
            "S APPROVAL",
            "APPROVAL SHEET",
            "APPROVAL SLIP",
            "APPROVAL COPY",
        ] {
            if upper.contains(kw) || fname_u.contains(kw) {
                return ParsedDocument {
                    doc_type: "BLOCKED_PI".into(),
                    blocked_reason: format!("Filtered out commercial document ({})", kw),
                    order_no: String::new(),
                    customer_name: String::new(),
                    order_date: String::new(),
                    firm: String::new(),
                    glass_summary: String::new(),
                    total_qty: 0,
                    total_sqft: 0.0,
                    sections: Vec::new(),
                };
            }
        }
    }

    let doc_type = if upper.contains("[GLASS") || (upper.contains("ORDER NO") && upper.contains("TOTAL SQR")) {
        "JOB_CARD_SECTIONED"
    } else if upper.contains("ACTUAL (MM)") && upper.contains("ACTUAL (INCH)") {
        "JOB_CARD_TABULAR"
    } else {
        "WORK_ORDER_GENERIC"
    };

    let firm = if upper.contains("MAYUR") {
        "MAYUR".into()
    } else if upper.contains("MODERN") {
        "MODERN".into()
    } else if upper.contains("VARIETY") {
        "VARIETY".into()
    } else {
        String::new()
    };

    static RE_ORD: OnceLock<Regex> = OnceLock::new();
    let re_ord = RE_ORD.get_or_init(|| {
        Regex::new(r"(?i)(?:customer\s+order\s+no|order\s+no|order\s+id|w\.?o\.?\s*no|job\s+card\s+no|ref\.?\s*no|in[vy]\.?\s*no)\.?\s*[:\-]?\s*([A-Z0-9/\-]{2,24})").unwrap()
    });
    let order_no = re_ord
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().trim().to_uppercase())
        .unwrap_or_default();

    static RE_PARTY: OnceLock<Regex> = OnceLock::new();
    let re_party = RE_PARTY.get_or_init(|| {
        Regex::new(r"(?im)^(?:customer\s+name|party\s+name|client\s+name|buyer\s+name|bill\s+to|m/s\.?|party)\s*[:\-]?\s*([^\n]{2,80})").unwrap()
    });
    let customer_name = re_party
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| {
            let s = m.as_str().trim();
            // Strip trailing metadata labels on same line
            let cut = ["INV.", "ORDER", "DATE", "MOB", "PHONE", "GSTIN", "ADDRESS"]
                .iter()
                .filter_map(|k| s.to_uppercase().find(k))
                .min()
                .unwrap_or(s.len());
            s[..cut].trim().trim_end_matches(&['-', ':', ','][..]).to_string()
        })
        .unwrap_or_default();

    static RE_DATE: OnceLock<Regex> = OnceLock::new();
    let re_date = RE_DATE.get_or_init(|| {
        Regex::new(r"\b(\d{2}[-/]\d{2}[-/]\d{2,4}|\d{4}-\d{2}-\d{2})\b").unwrap()
    });
    let order_date = re_date
        .captures(trimmed)
        .and_then(|c| c.get(1))
        .map(|m| m.as_str().to_string())
        .unwrap_or_default();

    // Parse glass sections & piece lines (FIXES Bug #5: lookahead prevents stealing "8MM" as qty, supports 2-4 digits!)
    static RE_HDR: OnceLock<Regex> = OnceLock::new();
    let re_hdr = RE_HDR.get_or_init(|| {
        Regex::new(r"(?i)(?:\[GLASS[^\]]*\]\s*)?(\d{1,2}(?:\.\d{1,2})?\s*MM(?:\s+[A-Z0-9./\-]+){1,5})").unwrap()
    });
    static RE_PIECE: OnceLock<Regex> = OnceLock::new();
    let re_piece = RE_PIECE.get_or_init(|| {
        Regex::new(r"(?i)(\d{2,4}(?:\.\d+)?)\s*[xX×\*]\s*(\d{2,4}(?:\.\d+)?)(?:\s*(?:=|QTY|:|-|\s)\s*(\d{1,3}))?(?:\s*([A-Z]+))?").unwrap()
    });

    let mut sections: Vec<ParsedGlassSection> = Vec::new();
    let mut cur_glass: Option<String> = None;
    let mut cur_pieces: Vec<ParsedPiece> = Vec::new();
    let mut cur_farma = String::new();
    let mut cur_polish = String::new();

    let flush = |cur_glass: &mut Option<String>,
                 cur_pieces: &mut Vec<ParsedPiece>,
                 cur_farma: &mut String,
                 cur_polish: &mut String,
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
                // FIXES Bug #3: STRICT shared glass matcher for stock check!
                let stock_matched_qty: i64 = inventory
                    .iter()
                    .filter(|inv| {
                        glasses_strictly_compatible(&gl, thickness_mm, &inv.item_name, inv.thickness_mm).0
                    })
                    .map(|inv| inv.qty.max(0))
                    .sum();
                let pol = if !cur_polish.is_empty() {
                    cur_polish.clone()
                } else if thickness_mm > 5.0 {
                    "ADDED".into()
                } else {
                    "RG".into()
                };
                sections.push(ParsedGlassSection {
                    glass_name: gl,
                    normalized_label: norm,
                    thickness_mm,
                    polish: pol,
                    total_qty,
                    total_sqft,
                    farma_alert: cur_farma.clone(),
                    cut_here_default: cut_ok,
                    cut_here_reason: reason,
                    stock_matched_qty,
                    pieces: std::mem::take(cur_pieces),
                });
            }
            cur_farma.clear();
            cur_polish.clear();
        }
    };

    for line in trimmed.lines() {
        let lu = line.trim().to_uppercase();
        if lu.is_empty() {
            continue;
        }
        // Check Farma/Rench cue (strip FARMA AMT: 0 false positive!)
        let sanitized_farma = lu.replace("FARMA AMT: 0", "").replace("FARMA AMT:0", "");
        for fk in FARMA_KEYWORDS {
            if sanitized_farma.contains(fk) {
                cur_farma = format!("Farma/Template detected ({})", fk);
                break;
            }
        }
        if lu.contains("ALL CEP") || lu.contains("CEP") || lu.contains("चपट") {
            cur_polish = "CEP".into();
        } else if lu.contains("HALF ROUND") {
            cur_polish = "Half Round".into();
        } else if lu.contains("BEVEL") || lu.contains("पहलू") {
            cur_polish = "Bevel".into();
        }

        // Check glass heading (filter non-glass hardware mm lines!)
        if let Some(cap) = re_hdr.captures(&lu) {
            let cand = cap.get(1).unwrap().as_str().trim();
            let is_non_glass = NON_GLASS_MM_WORDS.iter().any(|w| lu.contains(w))
                && !GLASS_VARIETY_WORDS.iter().any(|w| cand.contains(w));
            let has_glass_word = GLASS_VARIETY_WORDS.iter().any(|w| cand.contains(w));
            if has_glass_word && !is_non_glass {
                // Avoid false laminated merge when previous header had 0 pieces
                if let Some(prev) = cur_glass.as_ref() {
                    if cur_pieces.is_empty() && lu.contains("[GLASS") {
                        cur_glass = Some(format!("{} + {}", prev, cand));
                        continue;
                    }
                }
                flush(&mut cur_glass, &mut cur_pieces, &mut cur_farma, &mut cur_polish, &mut sections);
                cur_glass = Some(cand.to_string());
                continue;
            }
        }

        // Check piece dimensions line
        if cur_glass.is_some() {
            if let Some(cap) = re_piece.captures(&lu) {
                let d1: f64 = cap.get(1).and_then(|m| m.as_str().parse().ok()).unwrap_or(0.0);
                let d2: f64 = cap.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(0.0);
                let trail_unit = cap.get(4).map(|m| m.as_str()).unwrap_or("");
                // FIXES Bug #5: Do NOT steal thickness digit followed by MM as qty!
                let qty_raw: u32 = if trail_unit == "MM" {
                    1
                } else {
                    cap.get(3)
                        .and_then(|m| m.as_str().parse().ok())
                        .unwrap_or(1)
                        .clamp(1, 500)
                };
                if (60.0..=4200.0).contains(&d1) && (60.0..=4200.0).contains(&d2) {
                    let sr = (cur_pieces.len() + 1).to_string();
                    let sqft = round2(((d1 * d2) / MM2_TO_SQFT_DIV) * qty_raw as f64);
                    cur_pieces.push(ParsedPiece {
                        sr,
                        height_mm: d1,
                        width_mm: d2,
                        qty: qty_raw,
                        sqft,
                        polish: cur_polish.clone(),
                        holes: 0,
                        cutouts: 0,
                        remarks: String::new(),
                    });
                }
            }
        }
    }
    flush(&mut cur_glass, &mut cur_pieces, &mut cur_farma, &mut cur_polish, &mut sections);

    let total_qty: u32 = sections.iter().map(|s| s.total_qty).sum();
    let total_sqft = round2(sections.iter().map(|s| s.total_sqft).sum());
    let glass_summary = sections
        .iter()
        .map(|s| format!("{} ({} pcs)", s.normalized_label, s.total_qty))
        .collect::<Vec<_>>()
        .join(", ");

    ParsedDocument {
        doc_type: doc_type.into(),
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
    fn parser_blocks_proforma_and_fixes_qty_mm_bug() {
        let pi = "PROFORMA INVOICE\nOrder No: 123\n6MM CLEAR\n1200 x 600 8MM";
        let doc = parse_order_text(pi, "pi.pdf", false, "MIRROR", "CLEAR", false, &[]);
        assert_eq!(doc.doc_type, "BLOCKED_PI");

        let jc = "JOB CARD\nOrder No: JC-456\nParty Name: Verma Glass\n[GLASS 1] 6MM EXTRA CLEAR\n1200 x 600 8MM\n80 x 1200 3\n";
        let inv = vec![InventoryItem {
            id: 1,
            brand: "AIS".into(),
            category: "Float".into(),
            item_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            sheet_size: "2440x1830".into(),
            qty: 10,
            unit: "Sheets".into(),
            min_qty: 2,
            rate: 70.0,
            location: "Main".into(),
            rack_code: "Rack A-1".into(),
            notes: "".into(),
            total_sqft: 0.0,
            updated_at: "".into(),
        }];
        let doc = parse_order_text(jc, "jc.pdf", false, "EXTRA CLEAR,MIRROR", "CLEAR", false, &inv);
        assert_eq!(doc.order_no, "JC-456");
        assert_eq!(doc.sections.len(), 1);
        assert_eq!(doc.sections[0].pieces.len(), 2);
        assert_eq!(doc.sections[0].pieces[0].qty, 1, "Must NOT steal 8MM as qty=8!");
        assert_eq!(doc.sections[0].pieces[1].qty, 3, "Must parse 2-digit size 80x1200 qty=3!");
        // Strict stock match: 6MM EXTRA CLEAR must NOT match plain 6MM CLEAR!
        assert_eq!(doc.sections[0].stock_matched_qty, 0);
        assert!(doc.sections[0].cut_here_default);
    }

    #[test]
    fn excel_serial_converts_to_iso_date() {
        assert_eq!(excel_serial_to_iso(46385.0).as_deref(), Some("2026-12-29"));
        assert_eq!(excel_serial_to_iso(46023.0).as_deref(), Some("2026-01-01"));
        assert_eq!(excel_serial_to_iso(123.0), None);
    }
}
