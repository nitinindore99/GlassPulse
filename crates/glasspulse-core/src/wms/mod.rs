use crate::db::{InventoryItem, Rack, Remnant};
use crate::error::{GlassPulseError, Result};
use qrcode::render::svg;
use qrcode::QrCode;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RackUtilization {
    pub rack_code: String,
    pub label: String,
    pub zone: String,
    pub rack_type: String,
    pub sheet_count: i64,
    pub remnant_count: i64,
    pub max_sheets: i64,
    pub fill_pct: f64,
    pub total_sqft: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LowStockAlert {
    pub item_id: i64,
    pub item_name: String,
    pub brand: String,
    pub rack_code: String,
    pub qty: i64,
    pub min_qty: i64,
    pub severity: String, // "OUT" | "LOW"
    pub suggested_reorder_qty: i64,
}

pub fn compute_rack_utilization(
    racks: &[Rack],
    inventory: &[InventoryItem],
    remnants: &[Remnant],
) -> Vec<RackUtilization> {
    racks
        .iter()
        .map(|rk| {
            let mut sheets = 0i64;
            let mut sqft = 0.0f64;
            for inv in inventory {
                if inv.rack_code.eq_ignore_ascii_case(&rk.rack_code) {
                    sheets += inv.qty.max(0);
                    sqft += inv.total_sqft;
                }
            }
            let mut rem_cnt = 0i64;
            for rem in remnants {
                if rem.status == "AVAILABLE" && rem.rack_code.eq_ignore_ascii_case(&rk.rack_code) {
                    rem_cnt += 1;
                    sqft += rem.sqft;
                }
            }
            let cap = rk.max_sheets.max(1);
            let fill_pct = (((sheets + rem_cnt) as f64 / cap as f64) * 100.0).min(100.0);
            RackUtilization {
                rack_code: rk.rack_code.clone(),
                label: rk.label.clone(),
                zone: rk.zone.clone(),
                rack_type: rk.rack_type.clone(),
                sheet_count: sheets,
                remnant_count: rem_cnt,
                max_sheets: rk.max_sheets,
                fill_pct: (fill_pct * 10.0).round() / 10.0,
                total_sqft: (sqft * 100.0).round() / 100.0,
            }
        })
        .collect()
}

pub fn compute_low_stock_alerts(inventory: &[InventoryItem]) -> Vec<LowStockAlert> {
    let mut alerts: Vec<LowStockAlert> = inventory
        .iter()
        .filter(|i| i.qty <= i.min_qty)
        .map(|i| {
            let sev = if i.qty <= 0 { "OUT" } else { "LOW" };
            let target = (i.min_qty * 3).max(10);
            LowStockAlert {
                item_id: i.id,
                item_name: i.item_name.clone(),
                brand: i.brand.clone(),
                rack_code: i.rack_code.clone(),
                qty: i.qty,
                min_qty: i.min_qty,
                severity: sev.into(),
                suggested_reorder_qty: (target - i.qty).max(5),
            }
        })
        .collect();
    alerts.sort_by(|a, b| a.qty.cmp(&b.qty));
    alerts
}

/// Generate a crisp offline SVG QR sticker for racks, job cards, or offcut remnants.
pub fn generate_qr_svg(payload: &str, size_px: u32) -> Result<String> {
    let code = QrCode::new(payload.as_bytes())
        .map_err(|e| GlassPulseError::Validation(format!("QR encode failed: {}", e)))?;
    let svg_str = code
        .render::<svg::Color>()
        .min_dimensions(size_px, size_px)
        .dark_color(svg::Color("#1C1917"))
        .light_color(svg::Color("#FFFFFF"))
        .build();
    Ok(svg_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn qr_and_low_stock_work() {
        let svg = generate_qr_svg("GP|REM|REM-260101-AB12C", 160).unwrap();
        assert!(svg.contains("<svg") && svg.contains("</svg>"));
        let inv = vec![InventoryItem {
            id: 1,
            brand: "AIS".into(),
            category: "Mirror".into(),
            item_name: "5MM GOLD MIRROR".into(),
            thickness_mm: 5.0,
            sheet_size: "2440x1830".into(),
            qty: 0,
            unit: "Sheets".into(),
            min_qty: 4,
            rate: 150.0,
            location: "Main".into(),
            rack_code: "Rack B-1".into(),
            notes: "".into(),
            total_sqft: 0.0,
            updated_at: "".into(),
        }];
        let alerts = compute_low_stock_alerts(&inv);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].severity, "OUT");
    }
}
