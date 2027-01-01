use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::sync::OnceLock;

pub const SQM_TO_SQFT: f64 = 10.763_910_4;
pub const MM2_TO_SQFT_DIV: f64 = 92_903.04;
pub const INCH_TO_MM: f64 = 25.4;
pub const FOOT_TO_MM: f64 = 304.8;

/// All 14 workflow stages preserved from Nitomation v4.0 + canonical grouping.
pub const STAGE_PENDING_CUTTING: &str = "PENDING AT CUTTING";
pub const STAGE_AT_GOVIND: &str = "AT GOVIND";
pub const STAGE_AT_SHANKAR: &str = "AT SHANKAR";
pub const STAGE_AT_GAFFAR: &str = "AT GAFFAR";
pub const STAGE_AT_SOURABH: &str = "AT SOURABH";
pub const STAGE_AT_LAVKUSH: &str = "AT LAVKUSH";
pub const STAGE_CUTTING_DONE: &str = "CUTTING DONE";
pub const STAGE_READY_DISPATCH: &str = "READY TO DISPATCH";
pub const STAGE_READY_PICKUP: &str = "READY TO PICKUP";
pub const STAGE_READY_PLANT: &str = "READY TO SEND PLANT";
pub const STAGE_DELIVERED: &str = "DELIVERED";
pub const STAGE_DISPATCHED: &str = "DISPATCHED";
pub const STAGE_SENT_PLANT: &str = "SENT TO PLANT";
pub const STAGE_REJECTED: &str = "ORDER REJECTED";

pub const PROCESSING_STAGES: &[&str] = &[
    STAGE_AT_GOVIND,
    STAGE_AT_SHANKAR,
    STAGE_AT_GAFFAR,
    STAGE_AT_SOURABH,
    STAGE_AT_LAVKUSH,
    STAGE_CUTTING_DONE,
];

pub const READY_STAGES: &[&str] = &[
    STAGE_READY_DISPATCH,
    STAGE_READY_PICKUP,
    STAGE_READY_PLANT,
];

pub const CLOSED_STAGES: &[&str] = &[
    STAGE_DELIVERED,
    STAGE_DISPATCHED,
    STAGE_SENT_PLANT,
    STAGE_REJECTED,
];

pub fn is_closed_stage(stage: &str) -> bool {
    let s = stage.trim().to_uppercase();
    CLOSED_STAGES.iter().any(|c| *c == s)
}

pub fn stage_group(stage: &str) -> &'static str {
    let s = stage.trim().to_uppercase();
    if s == STAGE_PENDING_CUTTING {
        "PENDING"
    } else if PROCESSING_STAGES.iter().any(|x| *x == s) {
        "PROCESSING"
    } else if READY_STAGES.iter().any(|x| *x == s) {
        "READY"
    } else if CLOSED_STAGES.iter().any(|x| *x == s) {
        "CLOSED"
    } else {
        "PENDING"
    }
}

/// Safe canonical stage normalization (fixes bug where unknown or "READY FOR CUTTING" mapped wrongly).
pub fn canonical_stage(raw: &str) -> Option<&'static str> {
    let u = raw.trim().to_uppercase();
    if u.is_empty() {
        return None;
    }
    let exact = [
        STAGE_PENDING_CUTTING,
        STAGE_AT_GOVIND,
        STAGE_AT_SHANKAR,
        STAGE_AT_GAFFAR,
        STAGE_AT_SOURABH,
        STAGE_AT_LAVKUSH,
        STAGE_CUTTING_DONE,
        STAGE_READY_DISPATCH,
        STAGE_READY_PICKUP,
        STAGE_READY_PLANT,
        STAGE_DELIVERED,
        STAGE_DISPATCHED,
        STAGE_SENT_PLANT,
        STAGE_REJECTED,
    ];
    for st in exact {
        if u == st {
            return Some(st);
        }
    }
    if u.contains("REJECT") || u.contains("CANCEL") {
        return Some(STAGE_REJECTED);
    }
    if u.contains("SENT TO PLANT") || u.contains("SEND PLANT DONE") {
        return Some(STAGE_SENT_PLANT);
    }
    if u.contains("READY") && u.contains("CUT") {
        return Some(STAGE_PENDING_CUTTING);
    }
    if u.contains("READY") && u.contains("PLANT") {
        return Some(STAGE_READY_PLANT);
    }
    if u.contains("READY") && u.contains("PICK") {
        return Some(STAGE_READY_PICKUP);
    }
    if u.contains("READY") && (u.contains("DISPATCH") || u.contains("DELIV")) {
        return Some(STAGE_READY_DISPATCH);
    }
    if u.contains("DISPATCH") {
        return Some(STAGE_DISPATCHED);
    }
    if u.contains("DELIVER") || u.split_whitespace().any(|w| w == "COMPLETE" || w == "COMPLETED") {
        return Some(STAGE_DELIVERED);
    }
    if u.contains("CUTTING DONE") || u == "CUT DONE" {
        return Some(STAGE_CUTTING_DONE);
    }
    if u.contains("GOVIND") {
        return Some(STAGE_AT_GOVIND);
    }
    if u.contains("SHANKAR") {
        return Some(STAGE_AT_SHANKAR);
    }
    if u.contains("GAFFAR") {
        return Some(STAGE_AT_GAFFAR);
    }
    if u.contains("SOURABH") || u.contains("SAURABH") {
        return Some(STAGE_AT_SOURABH);
    }
    if u.contains("LAVKUSH") {
        return Some(STAGE_AT_LAVKUSH);
    }
    if u.contains("PENDING") || u.contains("PR PENDING") || u.contains("NEW") {
        return Some(STAGE_PENDING_CUTTING);
    }
    None
}

/// Default Glass Master Catalog entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlassCatalogEntry {
    pub code: String,
    pub family: String,
    pub display_name: String,
    pub thickness_mm: f64,
    pub is_directional: bool,
    pub default_rate_sqft: f64,
    pub standard_sheet_size: String,
}

pub fn default_glass_catalog() -> Vec<GlassCatalogEntry> {
    let entries: &[(&str, &str, &str, f64, bool, f64, &str)] = &[
        ("CLR-4", "Clear Float", "4MM CLEAR", 4.0, false, 48.0, "2440x1830"),
        ("CLR-5", "Clear Float", "5MM CLEAR", 5.0, false, 58.0, "2440x1830"),
        ("CLR-6", "Clear Float", "6MM CLEAR", 6.0, false, 70.0, "2440x1830"),
        ("CLR-8", "Clear Float", "8MM CLEAR", 8.0, false, 98.0, "2440x1830"),
        ("CLR-10", "Clear Float", "10MM CLEAR", 10.0, false, 125.0, "2440x1830"),
        ("CLR-12", "Clear Float", "12MM CLEAR", 12.0, false, 155.0, "2440x1830"),
        ("EC-5", "Extra Clear", "5MM EXTRA CLEAR", 5.0, false, 90.0, "2440x1830"),
        ("EC-8", "Extra Clear", "8MM EXTRA CLEAR", 8.0, false, 145.0, "2440x1830"),
        ("EC-12", "Extra Clear", "12MM EXTRA CLEAR", 12.0, false, 220.0, "2440x1830"),
        ("MIR-4", "Mirror", "4MM MIRROR", 4.0, false, 78.0, "2440x1830"),
        ("MIR-5", "Mirror", "5MM MIRROR", 5.0, false, 92.0, "2440x1830"),
        ("MIR-5-GLD", "Mirror", "5MM GOLD MIRROR", 5.0, false, 155.0, "2440x1830"),
        ("MIR-5-BRZ", "Mirror", "5MM BRONZE MIRROR", 5.0, false, 140.0, "2440x1830"),
        ("MIR-5-GRY", "Mirror", "5MM GREY MIRROR", 5.0, false, 140.0, "2440x1830"),
        ("TF-8", "Toughened", "8MM CLEAR TF", 8.0, false, 145.0, "2440x1830"),
        ("TF-10", "Toughened", "10MM CLEAR TF", 10.0, false, 178.0, "2440x1830"),
        ("TF-12", "Toughened", "12MM CLEAR TF", 12.0, false, 215.0, "2440x1830"),
        ("LAM-10", "Laminated", "10.76MM LAMINATED", 10.76, false, 280.0, "2440x1830"),
        ("TNT-5-BRZ", "Tinted", "5MM BRONZE TINTED", 5.0, false, 78.0, "2440x1830"),
        ("TNT-5-GRY", "Tinted", "5MM GREY TINTED", 5.0, false, 78.0, "2440x1830"),
        ("FRS-5", "Frosted / Acid-Etched", "5MM FROSTED", 5.0, false, 95.0, "2440x1830"),
        ("FLU-5", "Fluted / Moru", "5MM MORU FLUTED", 5.0, true, 165.0, "2440x1830"),
        ("KAS-5", "Kosumi", "5MM KASUMI", 5.0, true, 175.0, "2440x1830"),
        ("LN3-5", "Patterned", "5MM 3 LINE", 5.0, true, 130.0, "2440x1830"),
        ("LN4-5", "Patterned", "5MM 4 LINE", 5.0, true, 130.0, "2440x1830"),
        ("DGU-24", "DGU", "24MM DGU", 24.0, false, 360.0, "2440x1830"),
    ];
    entries
        .iter()
        .map(|(code, fam, name, mm, dir, rate, sz)| GlassCatalogEntry {
            code: (*code).into(),
            family: (*fam).into(),
            display_name: (*name).into(),
            thickness_mm: *mm,
            is_directional: *dir,
            default_rate_sqft: *rate,
            standard_sheet_size: (*sz).into(),
        })
        .collect()
}

/// Processing operation spec attached to a piece or order line item.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProcessingSpec {
    pub cutting: bool,
    pub grinding_rg: bool,
    pub polish_cep: bool,
    pub bevel_width_mm: f64,
    pub holes_count: u32,
    pub cutouts_count: u32,
    pub frosting: bool,
    pub toughening: bool,
    pub notes: String,
}

/// Billing rule parameters (configurable Indian glass shop slabs).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BillingRule {
    pub slab_inch: f64,            // e.g. 0.0 (exact), 3.0, or 6.0 inch slab rounding
    pub min_billable_sqft: f64,    // e.g. 0.0 or 1.0 or 2.0 sqft min per piece
    pub edgework_rate_per_rft: f64,
    pub bevel_rate_per_rft: f64,
    pub hole_rate: f64,
    pub cutout_rate: f64,
    pub gst_pct: f64,              // e.g. 18.0
    pub is_interstate_igst: bool,
}

impl Default for BillingRule {
    fn default() -> Self {
        Self {
            slab_inch: 0.0,
            min_billable_sqft: 0.0,
            edgework_rate_per_rft: 0.0,
            bevel_rate_per_rft: 0.0,
            hole_rate: 0.0,
            cutout_rate: 0.0,
            gst_pct: 18.0,
            is_interstate_igst: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LineBillingResult {
    pub actual_sqft: f64,
    pub actual_sqm: f64,
    pub billable_h_inch: f64,
    pub billable_w_inch: f64,
    pub billable_sqft_per_pc: f64,
    pub billable_sqft_total: f64,
    pub edgework_rft_total: f64,
    pub glass_amount: f64,
    pub processing_amount: f64,
    pub taxable_subtotal: f64,
    pub cgst: f64,
    pub sgst: f64,
    pub igst: f64,
    pub grand_total: f64,
}

pub fn round_up_slab_inch(inches: f64, slab_inch: f64) -> f64 {
    if slab_inch <= 0.0 || inches <= 0.0 {
        return inches;
    }
    ((inches / slab_inch) - 1e-9).ceil() * slab_inch
}

pub fn calculate_line_billing(
    height_mm: f64,
    width_mm: f64,
    qty: u32,
    rate_per_sqft: f64,
    spec: &ProcessingSpec,
    rule: &BillingRule,
) -> LineBillingResult {
    let q = qty as f64;
    let actual_sqft_pc = (height_mm * width_mm) / MM2_TO_SQFT_DIV;
    let actual_sqft = round2(actual_sqft_pc * q);
    let actual_sqm = round2(actual_sqft / SQM_TO_SQFT);

    let h_in = round_up_slab_inch(height_mm / INCH_TO_MM, rule.slab_inch);
    let w_in = round_up_slab_inch(width_mm / INCH_TO_MM, rule.slab_inch);
    let raw_bill_pc = (h_in * w_in) / 144.0;
    let bill_pc = if rule.min_billable_sqft > 0.0 && raw_bill_pc < rule.min_billable_sqft {
        rule.min_billable_sqft
    } else {
        raw_bill_pc
    };
    let billable_sqft_total = round2(bill_pc * q);

    // Running feet (perimeter) based on billed dimensions
    let perimeter_rft_pc = (2.0 * (h_in + w_in)) / 12.0;
    let edgework_rft_total = round2(perimeter_rft_pc * q);

    let glass_amount = round2(billable_sqft_total * rate_per_sqft);
    let mut proc_amt = 0.0;
    if spec.polish_cep || spec.grinding_rg {
        proc_amt += edgework_rft_total * rule.edgework_rate_per_rft;
    }
    if spec.bevel_width_mm > 0.0 {
        proc_amt += edgework_rft_total * rule.bevel_rate_per_rft;
    }
    proc_amt += (spec.holes_count as f64) * q * rule.hole_rate;
    proc_amt += (spec.cutouts_count as f64) * q * rule.cutout_rate;
    let processing_amount = round2(proc_amt);

    let taxable_subtotal = round2(glass_amount + processing_amount);
    let total_gst = round2(taxable_subtotal * (rule.gst_pct / 100.0));
    let (cgst, sgst, igst) = if rule.is_interstate_igst {
        (0.0, 0.0, total_gst)
    } else {
        let half = round2(total_gst / 2.0);
        (half, round2(total_gst - half), 0.0)
    };
    let grand_total = round2(taxable_subtotal + cgst + sgst + igst);

    LineBillingResult {
        actual_sqft,
        actual_sqm,
        billable_h_inch: round2(h_in),
        billable_w_inch: round2(w_in),
        billable_sqft_per_pc: round2(bill_pc),
        billable_sqft_total,
        edgework_rft_total,
        glass_amount,
        processing_amount,
        taxable_subtotal,
        cgst,
        sgst,
        igst,
        grand_total,
    }
}

pub fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// Convert millimeters to Indian shop inch-suth string (e.g., `24-4"` = 24.5 inches).
pub fn mm_to_inch_sut(mm: f64) -> String {
    if mm <= 0.0 {
        return "0".into();
    }
    let total_eighths = ((mm / INCH_TO_MM) * 8.0).round() as i64;
    let inches = total_eighths / 8;
    let sut = total_eighths % 8;
    if sut == 0 {
        format!("{inches}\"")
    } else {
        format!("{inches}-{sut}\"")
    }
}

/// Parse inches, decimal inches, feet, or Indian suth notation into millimeters.
/// FIXES Audit Bug #4: `24.5` is ALWAYS 24.5 inches (622.3 mm), NOT 24-5 suth (625.475 mm)!
/// Suth notation requires explicit `-`, `s`, `suth`, space-fraction, or `"` followed by 1..7.
pub fn parse_measurement_to_mm(raw: &str, default_unit: &str) -> Option<f64> {
    let s = raw.trim().to_lowercase();
    if s.is_empty() {
        return None;
    }

    static RE_SUTH: OnceLock<Regex> = OnceLock::new();
    let re_suth = RE_SUTH.get_or_init(|| {
        Regex::new(r#"^(\d+(?:\.\d+)?)\s*(?:-|\"|\s+|in\s+)([1-7])\s*(?:sut|suth|s|/8)?\"?$"#)
            .unwrap()
    });
    if let Some(c) = re_suth.captures(&s) {
        let whole: f64 = c.get(1)?.as_str().parse().ok()?;
        let sut: f64 = c.get(2)?.as_str().parse().ok()?;
        return Some((whole + sut / 8.0) * INCH_TO_MM);
    }

    static RE_FT_IN: OnceLock<Regex> = OnceLock::new();
    let re_ft_in = RE_FT_IN.get_or_init(|| {
        Regex::new(r#"^(\d+(?:\.\d+)?)\s*(?:ft|')\s*(\d+(?:\.\d+)?)?\s*(?:in|\")?$"#).unwrap()
    });
    if let Some(c) = re_ft_in.captures(&s) {
        let ft: f64 = c.get(1)?.as_str().parse().ok()?;
        let inch: f64 = c
            .get(2)
            .and_then(|m| m.as_str().parse().ok())
            .unwrap_or(0.0);
        return Some(ft * FOOT_TO_MM + inch * INCH_TO_MM);
    }

    static RE_NUM_UNIT: OnceLock<Regex> = OnceLock::new();
    let re_num = RE_NUM_UNIT
        .get_or_init(|| Regex::new(r#"^(\d+(?:\.\d+)?)\s*(mm|cm|m|in|inch|inches|\"|ft|feet|')?$"#).unwrap());
    if let Some(c) = re_num.captures(&s) {
        let val: f64 = c.get(1)?.as_str().parse().ok()?;
        let unit = c.get(2).map(|m| m.as_str()).unwrap_or(default_unit);
        return match unit {
            "mm" => Some(val),
            "cm" => Some(val * 10.0),
            "m" => Some(val * 1000.0),
            "in" | "inch" | "inches" | "\"" => Some(val * INCH_TO_MM),
            "ft" | "feet" | "'" => Some(val * FOOT_TO_MM),
            _ => Some(val),
        };
    }

    None
}

/// Parse a sheet size string like `"2440x1830"`, `"96x72 in"`, `"8x6 ft"` into `(width_mm, height_mm)`.
/// FIXES Audit Bug #39: Checks unit per dimension instead of blindly multiplying both by 304.8.
pub fn parse_sheet_size_mm(raw: &str) -> Option<(f64, f64)> {
    let cleaned = raw
        .trim()
        .replace('×', "x")
        .replace('X', "x")
        .replace('*', "x");
    let parts: Vec<&str> = cleaned.split('x').collect();
    if parts.len() != 2 {
        return None;
    }
    let trailing_unit = if parts[1].to_lowercase().contains("ft") || parts[1].contains('\'') {
        "ft"
    } else if parts[1].to_lowercase().contains("in") || parts[1].contains('"') {
        "in"
    } else {
        "mm"
    };
    let mut w = parse_measurement_to_mm(parts[0], trailing_unit)?;
    let mut h = parse_measurement_to_mm(parts[1], trailing_unit)?;
    // If both numbers look like bare inches (<=150) with no unit written, convert to mm
    if trailing_unit == "mm"
        && !raw.to_lowercase().contains("mm")
        && w <= 150.0
        && h <= 150.0
        && w >= 12.0
        && h >= 12.0
    {
        w *= INCH_TO_MM;
        h *= INCH_TO_MM;
    }
    if w < 100.0 || h < 100.0 {
        return None;
    }
    Some((w.round(), h.round()))
}

/// Extract glass thickness in mm from description strings (e.g. "5 MM GOLD MIRROR" -> 5.0).
pub fn extract_thickness_mm(text: &str) -> f64 {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"(?i)\b(\d{1,2}(?:\.\d{1,2})?)\s*MM\b").unwrap());
    re.captures(text)
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f64>().ok())
        .unwrap_or(0.0)
}

/// Normalized strict glass signature used identically across parser, optimizer, WMS & remnants.
/// FIXES Audit Bugs #1 (`GOLD` brand vs color collision), #2 (`3 LINE` vs `4 LINE`),
/// #3 (`EXTRA CLEAR` vs `CLEAR`), and #7 (missing `ACID`/`ETCH`/`SATIN`/`LAM`/`DGU`/`ANTIQUE`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GlassSignature {
    pub thickness_mm: f64,
    pub is_extra_clear: bool,
    pub colors: BTreeSet<String>,
    pub categories: BTreeSet<String>,
    pub variant_tokens: BTreeSet<String>, // e.g. "3LINE", "4LINE", "ST167", "TF", "BEND"
    pub descriptive_tokens: BTreeSet<String>,
}

const COLOR_TOKENS: &[&str] = &[
    "GOLD", "GOLDEN", "BRONZE", "BRWN", "BROWN", "GREY", "GRAY", "GRY", "BLUE", "GREEN",
    "BLACK", "BLK", "WHITE", "WHT", "ROSE", "PINK", "AMBER", "COPPER", "PURPLE", "SILVER",
    "SLVR", "CHAMPAGNE", "TEAK", "EURO",
];

const CATEGORY_TOKENS: &[&str] = &[
    "MIRROR", "MIR", "TINTED", "TINT", "REFLECTIVE", "REFLECT", "REFL", "REFELECT", "SOLAR",
    "FROSTED", "FROST", "FRST", "ACID", "ETCH", "ETCHED", "SATIN", "MORU", "FLUTED", "FLUTE",
    "FLUITE", "FLUT", "RIBBED", "REEDED", "KOSUMI", "KASUMI", "OPTIMAX", "LACQUER", "LACQ",
    "BACKPAINT", "BACKPAINTED", "BP", "LAMINATED", "LAM", "DGU", "ANTIQUE", "CURVE", "CURVED",
    "LINE", "LINED", "LOWE", "STRIPED", "PATTERN", "TEXTURED", "WIRED",
];

const BRAND_WORDS: &[&str] = &[
    "MODI", "MODIGUARD", "ASAHI", "AIS", "SAINT", "GOBAIN", "SG", "SISECAM", "SISICEM",
    "SIS", "GOLDPLUS", "PLUS", "GP", "IMP", "IMPORTED", "FLOAT", "FLAT", "GLASS", "SHEET",
    "SHEETS", "MM", "ANNEALED", "ANNLEAD", "PLAIN", "NORMAL", "STD", "STANDARD",
];

fn normalize_color(tok: &str) -> Option<&'static str> {
    match tok {
        "GOLD" | "GOLDEN" => Some("GOLD"),
        "BRONZE" | "BRWN" | "BROWN" => Some("BRONZE"),
        "GREY" | "GRAY" | "GRY" => Some("GREY"),
        "BLUE" => Some("BLUE"),
        "GREEN" => Some("GREEN"),
        "BLACK" | "BLK" => Some("BLACK"),
        "WHITE" | "WHT" => Some("WHITE"),
        "ROSE" => Some("ROSE"),
        "PINK" => Some("PINK"),
        "AMBER" => Some("AMBER"),
        "COPPER" => Some("COPPER"),
        "PURPLE" => Some("PURPLE"),
        "SILVER" | "SLVR" => Some("SILVER"),
        "CHAMPAGNE" => Some("CHAMPAGNE"),
        "TEAK" => Some("TEAK"),
        "EURO" => Some("EURO"),
        _ => None,
    }
}

fn normalize_category(tok: &str) -> Option<&'static str> {
    match tok {
        "MIRROR" | "MIR" => Some("MIRROR"),
        "TINTED" | "TINT" => Some("TINTED"),
        "REFLECTIVE" | "REFLECT" | "REFL" | "REFELECT" | "SOLAR" => Some("REFLECTIVE"),
        "FROSTED" | "FROST" | "FRST" | "ACID" | "ETCH" | "ETCHED" | "SATIN" => Some("FROSTED"),
        "MORU" | "FLUTED" | "FLUTE" | "FLUITE" | "FLUT" | "RIBBED" | "REEDED" => Some("FLUTED"),
        "KOSUMI" | "KASUMI" => Some("KASUMI"),
        "OPTIMAX" => Some("OPTIMAX"),
        "LACQUER" | "LACQ" | "BACKPAINT" | "BACKPAINTED" | "BP" => Some("BACKPAINT"),
        "LAMINATED" | "LAM" => Some("LAMINATED"),
        "DGU" => Some("DGU"),
        "ANTIQUE" => Some("ANTIQUE"),
        "CURVE" | "CURVED" => Some("CURVED"),
        "LINE" | "LINED" => Some("LINE"),
        "LOWE" => Some("LOWE"),
        "STRIPED" => Some("STRIPED"),
        "PATTERN" | "TEXTURED" => Some("PATTERN"),
        "WIRED" => Some("WIRED"),
        _ => None,
    }
}

pub fn glass_signature(name: &str, explicit_thickness_mm: f64) -> GlassSignature {
    let upper = name.to_uppercase().replace("S.G.", "SG").replace("LOW-E", "LOWE");
    let detected_mm = extract_thickness_mm(&upper);
    let thickness_mm = if explicit_thickness_mm > 0.0 {
        explicit_thickness_mm
    } else {
        detected_mm
    };

    // Replace punctuation with spaces for clean tokenization
    let clean: String = upper
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let raw_tokens: Vec<&str> = clean.split_whitespace().collect();

    let mut is_extra_clear = false;
    let mut colors = BTreeSet::new();
    let mut categories = BTreeSet::new();
    let mut variant_tokens = BTreeSet::new();
    let mut descriptive_tokens = BTreeSet::new();

    // Detect multi-token patterns BEFORE stripping brands
    for win in raw_tokens.windows(2) {
        if (win[0] == "EXTRA" || win[0] == "EX" || win[0] == "ULTRA")
            && (win[1] == "CLEAR" || win[1] == "CLR")
        {
            is_extra_clear = true;
            categories.insert("EXTRA_CLEAR".to_string());
        }
        if win[0] == "GOLD" && win[1] == "PLUS" {
            // Brand "GOLD PLUS" — do NOT treat GOLD as color only when directly followed by PLUS
            continue;
        }
        if win[0] == "ST" && win[1] == "167" {
            variant_tokens.insert("ST167".to_string());
        }
        if (win[0] == "3" || win[0] == "4" || win[0] == "5" || win[0] == "6")
            && (win[1] == "LINE" || win[1] == "LINED")
        {
            variant_tokens.insert(format!("{}LINE", win[0]));
            categories.insert("LINE".to_string());
        }
        if win[0] == "HEAT" && (win[1] == "STRENGTH" || win[1] == "STRENGTHENED") {
            variant_tokens.insert("HS".to_string());
        }
    }
    if raw_tokens.contains(&"EC") {
        is_extra_clear = true;
        categories.insert("EXTRA_CLEAR".to_string());
    }
    if raw_tokens.contains(&"ST167") {
        variant_tokens.insert("ST167".to_string());
    }
    if raw_tokens.iter().any(|t| *t == "TOUGHENED" || *t == "TF" || *t == "TEMPERED") {
        variant_tokens.insert("TF".to_string());
    }
    if raw_tokens.iter().any(|t| *t == "BEND" || *t == "BENDING") {
        variant_tokens.insert("BEND".to_string());
    }

    // Track exact "GOLD PLUS" indices so "GOLD" in brand name is skipped while "GOLD MIRROR" keeps GOLD color!
    let mut skip_gold_plus_idx = BTreeSet::new();
    for i in 0..raw_tokens.len().saturating_sub(1) {
        if raw_tokens[i] == "GOLD" && raw_tokens[i + 1] == "PLUS" {
            skip_gold_plus_idx.insert(i);
            skip_gold_plus_idx.insert(i + 1);
        }
    }

    for (idx, tok) in raw_tokens.iter().enumerate() {
        if skip_gold_plus_idx.contains(&idx) {
            continue;
        }
        // Skip bare thickness number adjacent to MM
        if *tok == "MM" {
            continue;
        }
        if tok.ends_with("MM") && tok[..tok.len() - 2].parse::<f64>().is_ok() {
            continue;
        }
        if raw_tokens.get(idx + 1) == Some(&"MM") && tok.parse::<f64>().is_ok() {
            continue;
        }

        // Color extraction runs BEFORE brand stripping (fixes GOLD MIRROR bug!)
        if COLOR_TOKENS.contains(tok) {
            if let Some(c) = normalize_color(tok) {
                colors.insert(c.to_string());
                descriptive_tokens.insert(c.to_string());
            }
            continue;
        }

        if CATEGORY_TOKENS.contains(tok) {
            if let Some(cat) = normalize_category(tok) {
                categories.insert(cat.to_string());
                descriptive_tokens.insert(cat.to_string());
            }
            continue;
        }

        if BRAND_WORDS.contains(tok) {
            continue;
        }

        if *tok == "CLEAR" || *tok == "CLR" {
            if !is_extra_clear {
                descriptive_tokens.insert("CLEAR".to_string());
            }
            continue;
        }

        if tok.len() >= 2 && !matches!(*tok, "EXTRA" | "EX" | "ULTRA" | "PLUS" | "HEAT") {
            descriptive_tokens.insert((*tok).to_string());
        }
    }

    GlassSignature {
        thickness_mm,
        is_extra_clear,
        colors,
        categories,
        variant_tokens,
        descriptive_tokens,
    }
}

/// Zero-mismatch strict stock compatibility check shared by Parser, Optimizer & Remnants.
pub fn glasses_strictly_compatible(
    order_glass: &str,
    order_mm: f64,
    stock_glass: &str,
    stock_mm: f64,
) -> (bool, u32) {
    let a = glass_signature(order_glass, order_mm);
    let b = glass_signature(stock_glass, stock_mm);

    if a.thickness_mm <= 0.0 || b.thickness_mm <= 0.0 {
        return (false, 0);
    }
    if (a.thickness_mm - b.thickness_mm).abs() > 0.15 {
        return (false, 0);
    }
    // Reject explicit Extra Clear vs plain Clear mismatch
    if a.is_extra_clear != b.is_extra_clear {
        return (false, 0);
    }
    // Exact equality required on color tokens (GOLD MIRROR != MIRROR, BRONZE != GREY)
    if a.colors != b.colors {
        return (false, 0);
    }
    // Exact equality required on categories (MIRROR, FLUTED, FROSTED, LINE, DGU, etc.)
    if a.categories != b.categories {
        return (false, 0);
    }
    // Exact equality required on numeric/process variants (3LINE != 4LINE, ST167, TF, BEND)
    if a.variant_tokens != b.variant_tokens {
        return (false, 0);
    }

    // Score similarity for ranking multiple matching stock sheets
    let mut score = 80u32;
    let common = a.descriptive_tokens.intersection(&b.descriptive_tokens).count();
    let total = a.descriptive_tokens.union(&b.descriptive_tokens).count();
    if total > 0 && common == 0 && a.categories.is_empty() && a.colors.is_empty() {
        return (false, 0);
    }
    if total > 0 {
        score += ((common as f64 / total as f64) * 20.0).round() as u32;
    }
    (true, score.min(100))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MasterGlassMatch {
    /// Strict safe match (`confidence >= 80`) suitable for 1-click Auto-Correct.
    pub matched_name: Option<String>,
    /// Match score `0..=100`.
    pub confidence: u8,
    /// Top candidate Master Excel / Inventory / Catalog names for editing dropdown.
    pub suggestions: Vec<String>,
}

/// Match an imported/typed glass name against Master Excel (`inventory_items` + `glass_catalog`).
/// Strictly refuses unsafe auto-corrections (e.g., GOLD MIRROR -> plain MIRROR or 6MM EXTRA CLEAR -> 6MM CLEAR).
pub fn match_glass_to_master(
    raw_name: &str,
    thickness_mm: f64,
    master_names: &[String],
) -> MasterGlassMatch {
    let raw_trim = raw_name.trim();
    if raw_trim.is_empty() || master_names.is_empty() {
        return MasterGlassMatch {
            matched_name: None,
            confidence: 0,
            suggestions: Vec::new(),
        };
    }
    let raw_u = raw_trim.to_uppercase();
    let eff_mm = if thickness_mm > 0.0 {
        thickness_mm
    } else {
        extract_thickness_mm(&raw_u)
    };
    let raw_sig = glass_signature(&raw_u, eff_mm);

    let mut seen = BTreeSet::new();
    let mut ranked: Vec<(u8, String)> = Vec::new();

    for cand in master_names {
        let c_trim = cand.trim();
        if c_trim.is_empty() {
            continue;
        }
        let c_u = c_trim.to_uppercase();
        if !seen.insert(c_u.clone()) {
            continue;
        }
        if c_u == raw_u {
            ranked.push((100, c_trim.to_string()));
            continue;
        }
        let c_mm = extract_thickness_mm(&c_u);
        let (strict_ok, strict_score) = glasses_strictly_compatible(&raw_u, eff_mm, &c_u, c_mm);
        if strict_ok {
            ranked.push((strict_score.clamp(80, 99) as u8, c_trim.to_string()));
            continue;
        }

        // Soft ranking ONLY for human dropdown suggestions (never auto-corrects!)
        let c_sig = glass_signature(&c_u, c_mm);
        if eff_mm > 0.0 && c_mm > 0.0 && (eff_mm - c_mm).abs() <= 0.2 {
            let mut soft = 35u8;
            let common_cat = raw_sig.categories.intersection(&c_sig.categories).count();
            let common_col = raw_sig.colors.intersection(&c_sig.colors).count();
            let common_desc = raw_sig
                .descriptive_tokens
                .intersection(&c_sig.descriptive_tokens)
                .count();
            if common_cat > 0 {
                soft = soft.saturating_add(18);
            }
            if common_col > 0 {
                soft = soft.saturating_add(12);
            }
            if common_desc > 0 {
                soft = soft.saturating_add((common_desc as u8).saturating_mul(6).min(15));
            }
            if soft >= 47 {
                ranked.push((soft.min(75), c_trim.to_string()));
            }
        }
    }

    ranked.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let (best_score, best_name) = ranked
        .first()
        .map(|(s, n)| (*s, Some(n.clone())))
        .unwrap_or((0, None));
    let matched_name = if best_score >= 80 { best_name } else { None };
    let suggestions = ranked.into_iter().take(6).map(|(_, n)| n).collect();

    MasterGlassMatch {
        matched_name,
        confidence: best_score,
        suggestions,
    }
}

/// Detect directional/patterned glass that MUST NOT rotate 90° during cutting.
pub fn is_directional_glass(glass_name: &str, keywords_csv: &str) -> bool {
    let u = glass_name.to_uppercase();
    for kw in keywords_csv.split(',') {
        let k = kw.trim().to_uppercase();
        if !k.is_empty() && u.contains(&k) {
            return true;
        }
    }
    false
}

/// Build a concise normalized glass label (keeps BOTH `TF` and `BEND` — fixes Bug #36!).
pub fn short_glass_label(raw: &str) -> String {
    let upper = raw.trim().to_uppercase();
    let mm = extract_thickness_mm(&upper);
    let sig = glass_signature(&upper, mm);
    let mut parts: Vec<String> = Vec::new();
    if mm > 0.0 {
        if (mm - mm.round()).abs() < 0.01 {
            parts.push(format!("{}MM", mm.round() as i64));
        } else {
            parts.push(format!("{:.2}MM", mm));
        }
    }
    if sig.is_extra_clear {
        parts.push("EXTRA CLEAR".into());
    }
    for c in &sig.colors {
        parts.push(c.clone());
    }
    for cat in &sig.categories {
        if cat != "EXTRA_CLEAR" && cat != "LINE" {
            parts.push(cat.clone());
        }
    }
    for v in &sig.variant_tokens {
        if v == "3LINE" {
            parts.push("3 LINE".into());
        } else if v == "4LINE" {
            parts.push("4 LINE".into());
        } else if v == "5LINE" {
            parts.push("5 LINE".into());
        } else {
            parts.push(v.clone());
        }
    }
    if parts.len() <= 1 && !sig.is_extra_clear {
        parts.push("CLEAR".into());
    }
    parts.join(" ")
}

/// Evaluate whether a glass heading should be ticked for local cutting by default.
pub fn evaluate_cut_here_glass(
    glass_name: &str,
    firm: &str,
    always_cut_csv: &str,
    skip_csv: &str,
    apply_exclusions_to_all_firms: bool,
) -> (bool, String) {
    let u = glass_name.to_uppercase();
    let firm_u = firm.to_uppercase();

    for kw in always_cut_csv.split(',') {
        let k = kw.trim().to_uppercase();
        if !k.is_empty() && u.contains(&k) {
            return (true, format!("Always cut here ({})", k));
        }
    }
    if u.split_whitespace().any(|t| t == "EC" || t == "BP") {
        return (true, "Always cut here (EC/BP)".into());
    }

    let is_plant_firm = firm_u.contains("MAYUR")
        || firm_u.contains("MODERN")
        || firm_u.contains("TUFF")
        || u.contains("TOUGHENED")
        || u.contains(" TF");

    if is_plant_firm || apply_exclusions_to_all_firms {
        let sig = glass_signature(&u, 0.0);
        for kw in skip_csv.split(',') {
            let k = kw.trim().to_uppercase();
            if k.is_empty() {
                continue;
            }
            if k == "CLEAR" {
                if !sig.is_extra_clear
                    && sig.colors.is_empty()
                    && sig.categories.is_empty()
                    && u.contains("CLEAR")
                {
                    return (false, "Skipped by default (CLEAR plant glass)".into());
                }
            } else if u.contains(&k) {
                return (false, format!("Skipped by default ({})", k));
            }
        }
    }

    (true, "Selected by default".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixes_gold_mirror_and_line_cross_match_bugs() {
        let (ok, _) = glasses_strictly_compatible("5 MM GOLD MIRROR", 5.0, "5 MM MIRROR", 5.0);
        assert!(!ok, "GOLD MIRROR must NEVER match plain MIRROR");

        let (ok, _) = glasses_strictly_compatible("5 MM GOLD MIRROR", 5.0, "5MM GOLD MIRROR", 5.0);
        assert!(ok);

        // GOLD PLUS brand should match plain clear
        let (ok, _) = glasses_strictly_compatible("5MM GOLD PLUS CLEAR", 5.0, "5MM CLEAR FLOAT", 5.0);
        assert!(ok);

        // 4 LINE must NEVER match 3 LINE
        let (ok, _) = glasses_strictly_compatible("5 MM 4 LINE", 5.0, "5 MM 3 LINE", 5.0);
        assert!(!ok, "4 LINE must NEVER match 3 LINE");

        // EXTRA CLEAR must NEVER match CLEAR
        let (ok, _) = glasses_strictly_compatible("8 MM EXTRA CLEAR", 8.0, "8 MM CLEAR", 8.0);
        assert!(!ok, "EXTRA CLEAR must NEVER match CLEAR");

        // Thickness mismatch rejected
        let (ok, _) = glasses_strictly_compatible("6 MM CLEAR", 6.0, "5 MM CLEAR", 5.0);
        assert!(!ok);
    }

    #[test]
    fn fixes_decimal_inch_vs_suth_bug() {
        let mm_dec = parse_measurement_to_mm("24.5", "in").unwrap();
        assert!((mm_dec - 622.3).abs() < 0.05, "24.5 in must be 622.3mm, got {mm_dec}");

        let mm_sut = parse_measurement_to_mm("24-5", "in").unwrap();
        assert!((mm_sut - 625.475).abs() < 0.05, "24-5 suth must be 625.475mm, got {mm_sut}");

        assert_eq!(mm_to_inch_sut(622.3), "24-4\"");
        assert_eq!(parse_sheet_size_mm("2440x1830"), Some((2440.0, 1830.0)));
        assert_eq!(parse_sheet_size_mm("8x6 ft"), Some((2438.0, 1829.0)));
    }

    #[test]
    fn keeps_both_tf_and_bend_labels() {
        let lbl = short_glass_label("10MM EXTRA CLEAR TOUGHENED BENDING GLASS");
        assert!(lbl.contains("TF") && lbl.contains("BEND"), "label was: {lbl}");
    }

    #[test]
    fn billing_slab_and_gst_math() {
        let rule = BillingRule {
            slab_inch: 6.0,
            min_billable_sqft: 2.0,
            edgework_rate_per_rft: 10.0,
            bevel_rate_per_rft: 20.0,
            hole_rate: 50.0,
            cutout_rate: 100.0,
            gst_pct: 18.0,
            is_interstate_igst: false,
        };
        let spec = ProcessingSpec {
            cutting: true,
            polish_cep: true,
            bevel_width_mm: 12.0,
            holes_count: 2,
            cutouts_count: 1,
            ..Default::default()
        };
        // 254mm = 10in -> rounds up to 12in (1ft); 508mm = 20in -> rounds up to 24in (2ft) => 2 sqft
        let res = calculate_line_billing(254.0, 508.0, 2, 100.0, &spec, &rule);
        assert_eq!(res.billable_h_inch, 12.0);
        assert_eq!(res.billable_w_inch, 24.0);
        assert_eq!(res.billable_sqft_total, 4.0);
        assert_eq!(res.edgework_rft_total, 12.0);
        assert_eq!(res.glass_amount, 400.0);
        assert_eq!(res.processing_amount, 12.0 * 10.0 + 12.0 * 20.0 + 4.0 * 50.0 + 2.0 * 100.0);
        assert_eq!(res.cgst, res.sgst);
        assert_eq!(res.igst, 0.0);
    }

    #[test]
    fn canonical_stage_safety() {
        assert_eq!(canonical_stage("READY FOR CUTTING TODAY"), Some(STAGE_PENDING_CUTTING));
        assert_eq!(canonical_stage("SENT TO PLANT"), Some(STAGE_SENT_PLANT));
        assert!(is_closed_stage(STAGE_SENT_PLANT));
        assert_eq!(canonical_stage("COMPLETELY UNKNOWN X99"), None);
    }

    #[test]
    fn master_glass_matcher_safe_and_strict() {
        let master = vec![
            "5MM CLEAR".to_string(),
            "6MM CLEAR".to_string(),
            "6MM EXTRA CLEAR".to_string(),
            "5MM GOLD MIRROR".to_string(),
            "5MM MIRROR".to_string(),
            "8MM GREY FLUTED TF".to_string(),
        ];
        let m1 = match_glass_to_master("5MM CLR", 5.0, &master);
        assert_eq!(m1.matched_name.as_deref(), Some("5MM CLEAR"));
        assert!(m1.confidence >= 80);

        let m2 = match_glass_to_master("5MM GOLD MIR", 5.0, &master);
        assert_eq!(m2.matched_name.as_deref(), Some("5MM GOLD MIRROR"));

        let m3 = match_glass_to_master("6MM EC", 6.0, &master);
        assert_eq!(m3.matched_name.as_deref(), Some("6MM EXTRA CLEAR"));

        let m4 = match_glass_to_master("10MM FROSTED", 10.0, &master);
        assert!(m4.matched_name.is_none());
    }
}
