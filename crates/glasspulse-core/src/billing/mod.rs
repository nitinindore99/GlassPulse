use crate::catalog::{calculate_line_billing, BillingRule, LineBillingResult, ProcessingSpec};
use crate::db::{InventoryItem, Order};
use crate::error::{GlassPulseError, Result};
use crate::optimizer::CutPlanResult;
use crate::security::{atomic_write_bytes, sanitize_csv_cell};
use printpdf::{BuiltinFont, Mm, PdfDocument};
use rust_xlsxwriter::{Chart, ChartType, Format, Workbook};
use serde::{Deserialize, Serialize};
use std::io::BufWriter;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteLineInput {
    pub glass_name: String,
    pub height_mm: f64,
    pub width_mm: f64,
    pub qty: u32,
    pub rate_per_sqft: f64,
    pub spec: ProcessingSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComputedQuoteLine {
    pub input: QuoteLineInput,
    pub billing: LineBillingResult,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuoteSummary {
    pub lines: Vec<ComputedQuoteLine>,
    pub total_pcs: u32,
    pub total_actual_sqft: f64,
    pub total_billable_sqft: f64,
    pub total_rft: f64,
    pub glass_subtotal: f64,
    pub processing_subtotal: f64,
    pub transport_charge: f64,
    pub taxable_total: f64,
    pub cgst: f64,
    pub sgst: f64,
    pub igst: f64,
    pub grand_total: f64,
}

pub fn compute_quote(
    lines: &[QuoteLineInput],
    rule: &BillingRule,
    transport_charge: f64,
) -> QuoteSummary {
    let mut computed = Vec::new();
    let mut total_pcs = 0u32;
    let mut actual_sf = 0.0;
    let mut bill_sf = 0.0;
    let mut rft = 0.0;
    let mut glass_amt = 0.0;
    let mut proc_amt = 0.0;

    for l in lines {
        let b = calculate_line_billing(
            l.height_mm,
            l.width_mm,
            l.qty,
            l.rate_per_sqft,
            &l.spec,
            rule,
        );
        total_pcs += l.qty;
        actual_sf += b.actual_sqft;
        bill_sf += b.billable_sqft_total;
        rft += b.edgework_rft_total;
        glass_amt += b.glass_amount;
        proc_amt += b.processing_amount;
        computed.push(ComputedQuoteLine {
            input: l.clone(),
            billing: b,
        });
    }
    let taxable = ((glass_amt + proc_amt + transport_charge) * 100.0).round() / 100.0;
    let gst = (taxable * (rule.gst_pct / 100.0) * 100.0).round() / 100.0;
    let (cgst, sgst, igst) = if rule.is_interstate_igst {
        (0.0, 0.0, gst)
    } else {
        let half = ((gst / 2.0) * 100.0).round() / 100.0;
        (half, ((gst - half) * 100.0).round() / 100.0, 0.0)
    };
    let grand = ((taxable + cgst + sgst + igst) * 100.0).round() / 100.0;

    QuoteSummary {
        lines: computed,
        total_pcs,
        total_actual_sqft: (actual_sf * 100.0).round() / 100.0,
        total_billable_sqft: (bill_sf * 100.0).round() / 100.0,
        total_rft: (rft * 100.0).round() / 100.0,
        glass_subtotal: (glass_amt * 100.0).round() / 100.0,
        processing_subtotal: (proc_amt * 100.0).round() / 100.0,
        transport_charge: (transport_charge * 100.0).round() / 100.0,
        taxable_total: taxable,
        cgst,
        sgst,
        igst,
        grand_total: grand,
    }
}

/// One-click compact WhatsApp / quick-share summary (100% local, zero cloud dependency).
pub fn format_whatsapp_order_summary(order: &Order, shop_name: &str) -> String {
    let mut lines = vec![
        format!("*{}*", shop_name),
        format!("Order: #{}", order.order_no),
        format!("Party: {}", order.customer_name),
        format!("Glass: {}", order.glass_name),
        format!("Total: {} pcs | {:.2} sq.ft", order.qty, order.sqft),
        format!("Status: {}", order.stage),
    ];
    if !order.expected_delivery_date.is_empty() {
        lines.push(format!("Expected: {}", order.expected_delivery_date));
    }
    if !order.remarks.is_empty() {
        lines.push(format!("Note: {}", order.remarks));
    }
    lines.join("\n")
}

/// Safe CSV export with formula-injection sanitization and UTF-8 BOM for Excel.
pub fn export_orders_csv(orders: &[Order], dest: &Path) -> Result<()> {
    let mut wtr = csv::Writer::from_writer(Vec::new());
    wtr.write_record([
        "Order No",
        "Party Name",
        "Glass",
        "MM",
        "Qty",
        "SqFt",
        "Stage",
        "Priority",
        "Polish",
        "Order Date",
        "Cut Date",
        "Remarks",
    ])
    .map_err(|e| GlassPulseError::Excel(e.to_string()))?;

    for o in orders {
        wtr.write_record([
            sanitize_csv_cell(&o.order_no),
            sanitize_csv_cell(&o.customer_name),
            sanitize_csv_cell(&o.glass_name),
            format!("{}", o.thickness_mm),
            format!("{}", o.qty),
            format!("{:.2}", o.sqft),
            sanitize_csv_cell(&o.stage),
            sanitize_csv_cell(&o.priority),
            sanitize_csv_cell(&o.polish),
            sanitize_csv_cell(&o.order_date),
            sanitize_csv_cell(&o.cut_date),
            sanitize_csv_cell(&o.remarks),
        ])
        .map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    }
    let mut bytes = vec![0xEF, 0xBB, 0xBF]; // UTF-8 BOM for Excel compatibility
    bytes.extend_from_slice(&wtr.into_inner().map_err(|e| GlassPulseError::Excel(e.to_string()))?);
    atomic_write_bytes(dest, &bytes)
}

/// Export orders + native Excel chart sheet to `.xlsx` using `rust_xlsxwriter`.
pub fn export_orders_xlsx(orders: &[Order], dest: &Path) -> Result<()> {
    let mut wb = Workbook::new();
    let hdr_fmt = Format::new()
        .set_bold()
        .set_background_color(0x1F7A54)
        .set_font_color(0xFFFFFF);

    let ws = wb.add_worksheet();
    ws.set_name("Orders").map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    let headers = [
        "Order No", "Party Name", "Glass", "MM", "Qty", "SqFt", "Stage", "Priority", "Order Date", "Remarks",
    ];
    for (ci, h) in headers.iter().enumerate() {
        ws.write_string_with_format(0, ci as u16, *h, &hdr_fmt)
            .map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    }
    for (ri, o) in orders.iter().enumerate() {
        let r = (ri + 1) as u32;
        ws.write_string(r, 0, &o.order_no).ok();
        ws.write_string(r, 1, &o.customer_name).ok();
        ws.write_string(r, 2, &o.glass_name).ok();
        ws.write_number(r, 3, o.thickness_mm).ok();
        ws.write_number(r, 4, o.qty as f64).ok();
        ws.write_number(r, 5, o.sqft).ok();
        ws.write_string(r, 6, &o.stage).ok();
        ws.write_string(r, 7, &o.priority).ok();
        ws.write_string(r, 8, &o.order_date).ok();
        ws.write_string(r, 9, &o.remarks).ok();
    }

    // Native Summary Chart Sheet
    let mut stage_totals: std::collections::BTreeMap<String, f64> = std::collections::BTreeMap::new();
    for o in orders {
        *stage_totals.entry(o.stage.clone()).or_insert(0.0) += o.sqft;
    }
    if !stage_totals.is_empty() {
        let cs = wb.add_worksheet();
        cs.set_name("Visual Chart").map_err(|e| GlassPulseError::Excel(e.to_string()))?;
        cs.write_string_with_format(0, 0, "Stage", &hdr_fmt).ok();
        cs.write_string_with_format(0, 1, "SqFt", &hdr_fmt).ok();
        for (i, (st, sf)) in stage_totals.iter().enumerate() {
            cs.write_string((i + 1) as u32, 0, st).ok();
            cs.write_number((i + 1) as u32, 1, (*sf * 100.0).round() / 100.0).ok();
        }
        let mut chart = Chart::new(ChartType::Column);
        chart.title().set_name("Order Volume by Stage (SqFt)");
        let last_row = stage_totals.len() as u32;
        chart
            .add_series()
            .set_categories(("Visual Chart", 1, 0, last_row, 0))
            .set_values(("Visual Chart", 1, 1, last_row, 1));
        cs.insert_chart(1, 3, &chart).ok();
    }

    let buf = wb.save_to_buffer().map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    atomic_write_bytes(dest, &buf)
}

/// Export inventory stock ledger to `.xlsx`.
pub fn export_inventory_xlsx(items: &[InventoryItem], dest: &Path) -> Result<()> {
    let mut wb = Workbook::new();
    let hdr_fmt = Format::new()
        .set_bold()
        .set_background_color(0x1F7A54)
        .set_font_color(0xFFFFFF);
    let ws = wb.add_worksheet();
    ws.set_name("Inventory Stock").map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    for (ci, h) in ["Brand", "Item", "MM", "Sheet Size", "Qty", "Min Qty", "Total SqFt", "Rate", "Rack"].iter().enumerate() {
        ws.write_string_with_format(0, ci as u16, *h, &hdr_fmt).ok();
    }
    for (ri, it) in items.iter().enumerate() {
        let r = (ri + 1) as u32;
        ws.write_string(r, 0, &it.brand).ok();
        ws.write_string(r, 1, &it.item_name).ok();
        ws.write_number(r, 2, it.thickness_mm).ok();
        ws.write_string(r, 3, &it.sheet_size).ok();
        ws.write_number(r, 4, it.qty as f64).ok();
        ws.write_number(r, 5, it.min_qty as f64).ok();
        ws.write_number(r, 6, it.total_sqft).ok();
        ws.write_number(r, 7, it.rate).ok();
        ws.write_string(r, 8, &it.rack_code).ok();
    }
    let buf = wb.save_to_buffer().map_err(|e| GlassPulseError::Excel(e.to_string()))?;
    atomic_write_bytes(dest, &buf)
}

/// Export high-contrast monochrome-friendly A4 Landscape 2D Cutting Plan PDF.
pub fn export_cut_plan_pdf(plan: &CutPlanResult, dest: &Path) -> Result<()> {
    let (doc, page1, layer1) = PdfDocument::new(
        &format!("GlassPulse Cut Plan {}", plan.plan_code),
        Mm(297.0),
        Mm(210.0),
        "Layer 1",
    );
    let font = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    let font_b = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(|e| GlassPulseError::Pdf(e.to_string()))?;

    for (idx, sh) in plan.sheets.iter().enumerate() {
        let (p_id, l_id) = if idx == 0 {
            (page1, layer1)
        } else {
            doc.add_page(Mm(297.0), Mm(210.0), "Layer 1")
        };
        let layer = doc.get_page(p_id).get_layer(l_id);

        layer.use_text(
            format!(
                "GLASSPULSE 2D CUT PLAN {}  |  {} ({}mm)  |  Sheet #{}/{} [{}]",
                plan.plan_code,
                plan.glass_name,
                plan.thickness_mm,
                sh.sheet_index,
                plan.sheets.len(),
                sh.source_code
            ),
            12.0,
            Mm(14.0),
            Mm(196.0),
            &font_b,
        );
        layer.use_text(
            format!(
                "Size: {}x{}mm  |  Rack: {}  |  Yield: {:.1}%  |  Waste: {:.1}%  |  Offcuts: {} ({:.2} sf)  |  Mode: {}",
                sh.sheet_width_mm,
                sh.sheet_height_mm,
                sh.rack_code,
                sh.yield_pct,
                sh.waste_pct,
                sh.offcuts.len(),
                sh.offcut_sqft,
                plan.stage_mode
            ),
            9.0,
            Mm(14.0),
            Mm(189.0),
            &font,
        );

        // Compute scale to fit inside drawing box (269mm × 162mm)
        let box_w = 269.0;
        let box_h = 160.0;
        let ox = 14.0;
        let oy = 20.0;
        let scale = (box_w / sh.sheet_width_mm.max(1.0)).min(box_h / sh.sheet_height_mm.max(1.0));

        // Outer sheet rectangle
        let sw = sh.sheet_width_mm * scale;
        let sh_h = sh.sheet_height_mm * scale;
        draw_rect(&layer, ox, oy, sw, sh_h);

        // Placed pieces
        for pc in &sh.placed {
            let px = ox + pc.x_mm * scale;
            let py = oy + pc.y_mm * scale;
            let pw = pc.width_mm * scale;
            let ph = pc.height_mm * scale;
            draw_rect(&layer, px, py, pw, ph);
            if pw > 14.0 && ph > 8.0 {
                let lbl = format!("{}x{}{}", pc.width_mm.round(), pc.height_mm.round(), if pc.rotated { " R" } else { "" });
                layer.use_text(lbl, 6.5, Mm((px + 1.2) as f32), Mm((py + ph / 2.0) as f32), &font_b);
                if ph > 13.0 {
                    layer.use_text(
                        format!("#{} {}", pc.order_no, pc.sr),
                        5.5,
                        Mm((px + 1.2) as f32),
                        Mm((py + ph / 2.0 - 3.0) as f32),
                        &font,
                    );
                }
            }
        }
    }

    let mut out = Vec::new();
    {
        let mut bw = BufWriter::new(&mut out);
        doc.save(&mut bw).map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    }
    atomic_write_bytes(dest, &out)
}

fn draw_rect(layer: &printpdf::PdfLayerReference, x: f64, y: f64, w: f64, h: f64) {
    use printpdf::{Line, Point};
    let pts = vec![
        (Point::new(Mm(x as f32), Mm(y as f32)), false),
        (Point::new(Mm((x + w) as f32), Mm(y as f32)), false),
        (Point::new(Mm((x + w) as f32), Mm((y + h) as f32)), false),
        (Point::new(Mm(x as f32), Mm((y + h) as f32)), false),
    ];
    let line = Line {
        points: pts,
        is_closed: true,
    };
    layer.add_line(line);
}

fn ascii_safe(s: &str) -> String {
    s.chars()
        .map(|c| {
            if c.is_ascii() && !c.is_control() {
                c
            } else if c == '×' {
                'x'
            } else if c == '–' || c == '—' {
                '-'
            } else {
                ' '
            }
        })
        .collect::<String>()
}

/// Export Modern Dispatch Work Order A4 Portrait PDF (paginated, clean table, serial # + vehicle + driver).
pub fn export_work_order_pdf(
    doc_no: &str,
    wo_date: &str,
    vehicle: &str,
    driver: &str,
    orders: &[Order],
    dest: &Path,
) -> Result<()> {
    let (doc, page1, layer1) = PdfDocument::new(
        &format!("Modern Dispatch W O #{}", doc_no),
        Mm(210.0),
        Mm(297.0),
        "Layer 1",
    );
    let font = doc
        .add_builtin_font(BuiltinFont::Helvetica)
        .map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    let font_b = doc
        .add_builtin_font(BuiltinFont::HelveticaBold)
        .map_err(|e| GlassPulseError::Pdf(e.to_string()))?;

    let total_pcs: i64 = orders.iter().map(|o| o.qty).sum();
    let total_sqft: f64 = orders.iter().map(|o| o.sqft).sum();
    let per_page = 28usize;
    let chunks: Vec<&[Order]> = if orders.is_empty() {
        vec![&[]]
    } else {
        orders.chunks(per_page).collect()
    };

    for (pi, chunk) in chunks.iter().enumerate() {
        let (pid, lid) = if pi == 0 {
            (page1, layer1)
        } else {
            doc.add_page(Mm(210.0), Mm(297.0), "Layer 1")
        };
        let layer = doc.get_page(pid).get_layer(lid);

        layer.use_text(
            format!("MODERN DISPATCH WORK ORDER  #{}", ascii_safe(doc_no)),
            14.0,
            Mm(14.0),
            Mm(282.0),
            &font_b,
        );
        layer.use_text(
            format!(
                "Date: {}   |   Vehicle: {}   |   Driver: {}   |   Page {}/{}",
                ascii_safe(wo_date),
                ascii_safe(vehicle),
                ascii_safe(driver),
                pi + 1,
                chunks.len()
            ),
            9.5,
            Mm(14.0),
            Mm(274.0),
            &font,
        );
        layer.use_text(
            format!(
                "Total Orders: {}   |   Going Pcs: {}   |   Total Sq.Ft: {:.2}",
                orders.len(),
                total_pcs,
                total_sqft
            ),
            9.5,
            Mm(14.0),
            Mm(267.0),
            &font_b,
        );

        draw_rect(&layer, 14.0, 256.0, 182.0, 8.0);
        layer.use_text("SR", 8.5, Mm(16.0), Mm(258.8), &font_b);
        layer.use_text("ORDER #", 8.5, Mm(26.0), Mm(258.8), &font_b);
        layer.use_text("PARTY", 8.5, Mm(50.0), Mm(258.8), &font_b);
        layer.use_text("GLASS", 8.5, Mm(104.0), Mm(258.8), &font_b);
        layer.use_text("QTY", 8.5, Mm(152.0), Mm(258.8), &font_b);
        layer.use_text("SQFT", 8.5, Mm(167.0), Mm(258.8), &font_b);
        layer.use_text("POLISH", 8.5, Mm(182.0), Mm(258.8), &font_b);

        let mut y = 249.0;
        for (idx, ord) in chunk.iter().enumerate() {
            let sr = pi * per_page + idx + 1;
            let party = ascii_safe(&ord.customer_name);
            let glass = ascii_safe(&ord.glass_name);
            let p_short: String = party.chars().take(26).collect();
            let g_short: String = glass.chars().take(24).collect();
            layer.use_text(format!("{}", sr), 8.0, Mm(16.0), Mm(y as f32), &font);
            layer.use_text(ascii_safe(&ord.order_no), 8.0, Mm(26.0), Mm(y as f32), &font_b);
            layer.use_text(p_short, 8.0, Mm(50.0), Mm(y as f32), &font);
            layer.use_text(g_short, 8.0, Mm(104.0), Mm(y as f32), &font);
            layer.use_text(format!("{}", ord.qty), 8.0, Mm(152.0), Mm(y as f32), &font);
            layer.use_text(format!("{:.2}", ord.sqft), 8.0, Mm(167.0), Mm(y as f32), &font);
            layer.use_text(ascii_safe(&ord.polish), 8.0, Mm(182.0), Mm(y as f32), &font);
            y -= 7.8;
        }

        layer.use_text(
            "Prepared by GlassPulse v2.0.6  |  Checked By: _______________   Driver Sign: _______________",
            8.0,
            Mm(14.0),
            Mm(14.0),
            &font,
        );
    }

    let mut out = Vec::new();
    {
        let mut bw = BufWriter::new(&mut out);
        doc.save(&mut bw).map_err(|e| GlassPulseError::Pdf(e.to_string()))?;
    }
    atomic_write_bytes(dest, &out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::optimizer::{optimize_cut_plan, CutPieceRequest, OptimizerSettings, StockSheetOption};

    #[test]
    fn quote_pdf_and_exports_work() {
        let dir = tempfile::tempdir().unwrap();
        let q = compute_quote(
            &[QuoteLineInput {
                glass_name: "6MM CLEAR".into(),
                height_mm: 600.0,
                width_mm: 900.0,
                qty: 2,
                rate_per_sqft: 75.0,
                spec: ProcessingSpec {
                    cutting: true,
                    polish_cep: true,
                    ..Default::default()
                },
            }],
            &BillingRule::default(),
            200.0,
        );
        assert!(q.grand_total > q.glass_subtotal);

        let sheets = vec![StockSheetOption {
            source_kind: "SHEET".into(),
            source_id: Some(1),
            code: "S1".into(),
            glass_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            batch_code: "".into(),
            width_mm: 2440.0,
            height_mm: 1830.0,
            qty_available: 2,
            rack_code: "Rack A-1".into(),
            defect_zones: Vec::new(),
        }];
        let plan = optimize_cut_plan(
            "6MM CLEAR",
            6.0,
            &[CutPieceRequest {
                id: "1".into(),
                order_no: "ORD-1".into(),
                customer_name: "Demo".into(),
                sr: "1".into(),
                glass_name: "6MM CLEAR".into(),
                width_mm: 600.0,
                height_mm: 900.0,
                qty: 2,
                polish: "CEP".into(),
                allow_rotate: true,
                has_edgework: true,
                has_bevel: false,
                holes: 0,
                cutouts: 0,
                batch_code: "".into(),
            }],
            &sheets,
            &[],
            &OptimizerSettings::default(),
        )
        .unwrap();
        let pdf_path = dir.path().join("plan.pdf");
        export_cut_plan_pdf(&plan, &pdf_path).unwrap();
        assert!(std::fs::metadata(&pdf_path).unwrap().len() > 500);
    }
}
