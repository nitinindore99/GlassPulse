use crate::catalog::{glasses_strictly_compatible, is_directional_glass, round2, MM2_TO_SQFT_DIV};
use crate::db::{GlassPulseDb, Remnant};
use crate::error::{GlassPulseError, Result};
use chrono::Local;
use rusqlite::{params, TransactionBehavior};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefectZone {
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutPieceRequest {
    pub id: String,
    pub order_no: String,
    pub customer_name: String,
    pub sr: String,
    pub glass_name: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qty: u32,
    pub polish: String,
    pub allow_rotate: bool,
    pub has_edgework: bool,
    pub has_bevel: bool,
    pub holes: u32,
    pub cutouts: u32,
    pub batch_code: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockSheetOption {
    pub source_kind: String, // "SHEET" | "REMNANT"
    pub source_id: Option<i64>,
    pub code: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub batch_code: String,
    pub width_mm: f64,
    pub height_mm: f64,
    pub qty_available: u32,
    pub rack_code: String,
    pub defect_zones: Vec<DefectZone>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OptimizerSettings {
    pub kerf_mm: f64,
    pub trim_mm: f64,
    pub polish_margin_mm: f64,
    pub margin_both_sides: bool,
    pub min_offcut_mm: f64,
    pub stage_mode: String,     // "2_stage" | "3_stage"
    pub effort_mode: String,    // "fast" | "balanced" | "max_yield"
    pub remnant_first: bool,
    pub directional_keywords: String,
}

impl Default for OptimizerSettings {
    fn default() -> Self {
        Self {
            kerf_mm: 2.0,
            trim_mm: 10.0,
            polish_margin_mm: 0.0,
            margin_both_sides: true,
            min_offcut_mm: 150.0,
            stage_mode: "3_stage".into(),
            effort_mode: "balanced".into(),
            remnant_first: true,
            directional_keywords: "MORU,FLUTE,FLUTED,RIBBED,REEDED,LINE,LINED,KASUMI,STRIPED".into(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedPiece {
    pub piece_id: String,
    pub order_no: String,
    pub customer_name: String,
    pub sr: String,
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub rotated: bool,
    pub polish: String,
    pub has_edgework: bool,
    pub has_bevel: bool,
    pub holes: u32,
    pub cutouts: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GuillotineCutLine {
    pub step: u32,
    pub stage: u8,         // 1 = full edge-to-edge rip/cross, 2 = strip cut, 3 = head trim
    pub orientation: String, // "H" | "V"
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RectZone {
    pub x_mm: f64,
    pub y_mm: f64,
    pub width_mm: f64,
    pub height_mm: f64,
    pub sqft: f64,
    pub kind: String, // "OFFCUT" | "WASTE" | "DEFECT"
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetLayout {
    pub sheet_index: u32,
    pub source_kind: String, // "SHEET" | "REMNANT"
    pub source_id: Option<i64>,
    pub source_code: String,
    pub rack_code: String,
    pub sheet_width_mm: f64,
    pub sheet_height_mm: f64,
    pub trim_mm: f64,
    pub placed: Vec<PlacedPiece>,
    pub cut_lines: Vec<GuillotineCutLine>,
    pub offcuts: Vec<RectZone>,
    pub waste_rects: Vec<RectZone>,
    pub defect_zones: Vec<DefectZone>,
    pub used_sqft: f64,
    pub sheet_sqft: f64,
    pub offcut_sqft: f64,
    pub scrap_sqft: f64,
    pub yield_pct: f64,
    pub waste_pct: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CutPlanResult {
    pub plan_code: String,
    pub glass_name: String,
    pub thickness_mm: f64,
    pub stage_mode: String,
    pub kerf_mm: f64,
    pub trim_mm: f64,
    pub sheets: Vec<SheetLayout>,
    pub unplaced_count: usize,
    pub unplaced_ids: Vec<String>,
    pub sheets_used: usize,
    pub remnants_reused: usize,
    pub remnants_created: usize,
    pub total_used_sqft: f64,
    pub total_sheet_sqft: f64,
    pub total_offcut_sqft: f64,
    pub total_scrap_sqft: f64,
    pub yield_pct: f64,
    pub waste_pct: f64,
}

#[derive(Debug, Clone)]
struct ExpandedPiece {
    piece_id: String,
    order_no: String,
    customer_name: String,
    sr: String,
    w: f64,
    h: f64,
    allow_rotate: bool,
    polish: String,
    has_edgework: bool,
    has_bevel: bool,
    holes: u32,
    cutouts: u32,
}

#[derive(Debug, Clone)]
struct FreeRect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

impl FreeRect {
    fn intersects_defect(&self, d: &DefectZone) -> bool {
        self.x < d.x_mm + d.width_mm - 0.1
            && self.x + self.w > d.x_mm + 0.1
            && self.y < d.y_mm + d.height_mm - 0.1
            && self.y + self.h > d.y_mm + 0.1
    }
}

/// Subtract defect zones from an initial usable rectangle using guillotine-safe splits.
fn carve_defect_zones(usable: FreeRect, defects: &[DefectZone], kerf: f64) -> Vec<FreeRect> {
    let mut rects = vec![usable];
    for d in defects {
        let mut next = Vec::new();
        for r in rects {
            if !r.intersects_defect(d) {
                next.push(r);
                continue;
            }
            // Choose guillotine splits around defect zone (left, right, bottom, top)
            let left_w = (d.x_mm - r.x - kerf).max(0.0);
            if left_w > 20.0 {
                next.push(FreeRect {
                    x: r.x,
                    y: r.y,
                    w: left_w,
                    h: r.h,
                });
            }
            let rx = (d.x_mm + d.width_mm + kerf).max(r.x);
            let right_w = (r.x + r.w - rx).max(0.0);
            if right_w > 20.0 {
                next.push(FreeRect {
                    x: rx,
                    y: r.y,
                    w: right_w,
                    h: r.h,
                });
            }
            // Top & bottom strips restricted to defect's horizontal span so rects stay disjoint
            let mid_x = r.x.max(d.x_mm - kerf);
            let mid_r = (r.x + r.w).min(d.x_mm + d.width_mm + kerf);
            let mid_w = (mid_r - mid_x).max(0.0);
            if mid_w > 20.0 {
                let bot_h = (d.y_mm - r.y - kerf).max(0.0);
                if bot_h > 20.0 {
                    next.push(FreeRect {
                        x: mid_x,
                        y: r.y,
                        w: mid_w,
                        h: bot_h,
                    });
                }
                let ty = (d.y_mm + d.height_mm + kerf).max(r.y);
                let top_h = (r.y + r.h - ty).max(0.0);
                if top_h > 20.0 {
                    next.push(FreeRect {
                        x: mid_x,
                        y: ty,
                        w: mid_w,
                        h: top_h,
                    });
                }
            }
        }
        rects = next;
    }
    rects
}

#[derive(Clone, Copy)]
enum SplitRule {
    HorizontalShelf, // 2-stage & 3-stage guillotine: full-width strips first
    VerticalBay,     // 2-stage & 3-stage guillotine: full-height bays first
}

#[derive(Clone, Copy)]
enum SortMode {
    HeightDesc,
    WidthDesc,
    AreaDesc,
    MaxSideDesc,
}

fn sort_pieces(pieces: &mut [ExpandedPiece], mode: SortMode) {
    match mode {
        SortMode::HeightDesc => pieces.sort_by(|a, b| {
            b.h.max(b.w)
                .partial_cmp(&a.h.max(a.w))
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.w.partial_cmp(&a.w).unwrap_or(std::cmp::Ordering::Equal))
        }),
        SortMode::WidthDesc => pieces.sort_by(|a, b| {
            b.w.partial_cmp(&a.w)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.h.partial_cmp(&a.h).unwrap_or(std::cmp::Ordering::Equal))
        }),
        SortMode::AreaDesc => pieces.sort_by(|a, b| {
            (b.w * b.h)
                .partial_cmp(&(a.w * a.h))
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
        SortMode::MaxSideDesc => pieces.sort_by(|a, b| {
            b.w.max(b.h)
                .partial_cmp(&a.w.max(a.h))
                .unwrap_or(std::cmp::Ordering::Equal)
        }),
    }
}

/// True Glass Guillotine Packer (strict edge-to-edge score & snap — 2-stage or 3-stage).
/// Never produces impossible non-guillotine wood/laser nesting layouts!
fn pack_single_sheet_guillotine(
    stock: &StockSheetOption,
    candidates: &[ExpandedPiece],
    used_mask: &[bool],
    settings: &OptimizerSettings,
    split_rule: SplitRule,
    sheet_index: u32,
) -> (SheetLayout, Vec<usize>) {
    let kerf = settings.kerf_mm.max(0.0);
    let trim = if stock.source_kind == "REMNANT" {
        settings.trim_mm.min(5.0).max(0.0)
    } else {
        settings.trim_mm.max(0.0)
    };
    let is_3_stage = settings.stage_mode != "2_stage";

    let usable = FreeRect {
        x: trim,
        y: trim,
        w: (stock.width_mm - 2.0 * trim).max(0.0),
        h: (stock.height_mm - 2.0 * trim).max(0.0),
    };
    let mut regions = carve_defect_zones(usable, &stock.defect_zones, kerf);
    let mut placed = Vec::new();
    let mut placed_indices = Vec::new();
    let mut cut_lines = Vec::new();
    let mut step = 1u32;
    let mut offcuts = Vec::new();
    let mut waste_rects = Vec::new();
    let mut local_used: HashSet<usize> = HashSet::new();

    let add_leftover = |r: FreeRect, offcuts: &mut Vec<RectZone>, waste: &mut Vec<RectZone>| {
        let sf = round2((r.w * r.h) / MM2_TO_SQFT_DIV);
        if r.w >= settings.min_offcut_mm && r.h >= settings.min_offcut_mm {
            offcuts.push(RectZone {
                x_mm: round2(r.x),
                y_mm: round2(r.y),
                width_mm: round2(r.w),
                height_mm: round2(r.h),
                sqft: sf,
                kind: "OFFCUT".into(),
                label: format!("{}×{}mm", r.w.round(), r.h.round()),
            });
        } else if r.w >= 15.0 && r.h >= 15.0 {
            waste.push(RectZone {
                x_mm: round2(r.x),
                y_mm: round2(r.y),
                width_mm: round2(r.w),
                height_mm: round2(r.h),
                sqft: sf,
                kind: "WASTE".into(),
                label: format!("{}×{}mm", r.w.round(), r.h.round()),
            });
        }
    };

    // Pack each disjoint defect-free region with strict edge-to-edge guillotine strips
    for reg in regions.drain(..) {
        match split_rule {
            SplitRule::HorizontalShelf => {
                let mut cur_y = reg.y;
                while cur_y < reg.y + reg.h - 1.0 {
                    let rem_h = (reg.y + reg.h) - cur_y;
                    // Pick first unplaced piece that fits inside (reg.w, rem_h)
                    let mut strip_h = 0.0f64;
                    let mut cur_x = reg.x;
                    let mut strip_items: Vec<(usize, PlacedPiece)> = Vec::new();

                    for (i, p) in candidates.iter().enumerate() {
                        if used_mask[i] || local_used.contains(&i) {
                            continue;
                        }
                        let mut chosen = None;
                        let fits_normal = p.w <= reg.w + 0.01 && p.h <= rem_h + 0.01;
                        let fits_rot = p.allow_rotate && p.h <= reg.w + 0.01 && p.w <= rem_h + 0.01;
                        if fits_normal {
                            chosen = Some((p.w, p.h, false));
                        } else if fits_rot {
                            chosen = Some((p.h, p.w, true));
                        }
                        if let Some((pw, ph, rot)) = chosen {
                            strip_h = ph;
                            local_used.insert(i);
                            strip_items.push((
                                i,
                                PlacedPiece {
                                    piece_id: p.piece_id.clone(),
                                    order_no: p.order_no.clone(),
                                    customer_name: p.customer_name.clone(),
                                    sr: p.sr.clone(),
                                    x_mm: round2(cur_x),
                                    y_mm: round2(cur_y),
                                    width_mm: round2(pw),
                                    height_mm: round2(ph),
                                    rotated: rot,
                                    polish: p.polish.clone(),
                                    has_edgework: p.has_edgework,
                                    has_bevel: p.has_bevel,
                                    holes: p.holes,
                                    cutouts: p.cutouts,
                                },
                            ));
                            cur_x += pw + kerf;
                            break;
                        }
                    }

                    if strip_items.is_empty() {
                        // Remaining height is an offcut or waste strip
                        add_leftover(
                            FreeRect {
                                x: reg.x,
                                y: cur_y,
                                w: reg.w,
                                h: rem_h,
                            },
                            &mut offcuts,
                            &mut waste_rects,
                        );
                        break;
                    }

                    // Fill rest of this horizontal guillotine strip (Stage 2 vertical cuts)
                    loop {
                        let rem_w = (reg.x + reg.w) - cur_x;
                        if rem_w < 10.0 {
                            break;
                        }
                        let mut best_fit: Option<(usize, f64, f64, bool, f64)> = None;
                        for (i, p) in candidates.iter().enumerate() {
                            if used_mask[i] || local_used.contains(&i) {
                                continue;
                            }
                            let opts: Vec<(f64, f64, bool)> = if p.allow_rotate && (p.w - p.h).abs() > 0.1 {
                                vec![(p.w, p.h, false), (p.h, p.w, true)]
                            } else {
                                vec![(p.w, p.h, false)]
                            };
                            for (pw, ph, rot) in opts {
                                if pw <= rem_w + 0.01 && ph <= strip_h + 0.01 {
                                    // Prefer tightest height match to minimize Stage 3 head trim
                                    let slack_h = strip_h - ph;
                                    let score = slack_h * 10.0 + (rem_w - pw) * 0.05;
                                    if best_fit.map(|b| score < b.4).unwrap_or(true) {
                                        best_fit = Some((i, pw, ph, rot, score));
                                    }
                                }
                            }
                        }
                        let Some((idx, pw, ph, rot, _)) = best_fit else {
                            break;
                        };
                        let p = &candidates[idx];
                        local_used.insert(idx);
                        strip_items.push((
                            idx,
                            PlacedPiece {
                                piece_id: p.piece_id.clone(),
                                order_no: p.order_no.clone(),
                                customer_name: p.customer_name.clone(),
                                sr: p.sr.clone(),
                                x_mm: round2(cur_x),
                                y_mm: round2(cur_y),
                                width_mm: round2(pw),
                                height_mm: round2(ph),
                                rotated: rot,
                                polish: p.polish.clone(),
                                has_edgework: p.has_edgework,
                                has_bevel: p.has_bevel,
                                holes: p.holes,
                                cutouts: p.cutouts,
                            },
                        ));
                        cur_x += pw + kerf;
                    }

                    // Stage 1: Full edge-to-edge horizontal score line across the region
                    let cut_y = round2(cur_y + strip_h + kerf * 0.5);
                    if cur_y + strip_h + 1.0 < reg.y + reg.h {
                        cut_lines.push(GuillotineCutLine {
                            step,
                            stage: 1,
                            orientation: "H".into(),
                            x1: round2(reg.x),
                            y1: cut_y,
                            x2: round2(reg.x + reg.w),
                            y2: cut_y,
                        });
                        step += 1;
                    }

                    // Stage 2 vertical cuts + Stage 3 head trims (optional in 3-stage mode)
                    for (j, (idx, pc)) in strip_items.into_iter().enumerate() {
                        if j > 0 {
                            let vx = round2(pc.x_mm - kerf * 0.5);
                            cut_lines.push(GuillotineCutLine {
                                step,
                                stage: 2,
                                orientation: "V".into(),
                                x1: vx,
                                y1: round2(cur_y),
                                x2: vx,
                                y2: round2(cur_y + strip_h),
                            });
                            step += 1;
                        }
                        if is_3_stage && pc.height_mm + 2.0 < strip_h {
                            let hy = round2(pc.y_mm + pc.height_mm + kerf * 0.5);
                            cut_lines.push(GuillotineCutLine {
                                step,
                                stage: 3,
                                orientation: "H".into(),
                                x1: pc.x_mm,
                                y1: hy,
                                x2: round2(pc.x_mm + pc.width_mm),
                                y2: hy,
                            });
                            step += 1;
                            add_leftover(
                                FreeRect {
                                    x: pc.x_mm,
                                    y: pc.y_mm + pc.height_mm + kerf,
                                    w: pc.width_mm,
                                    h: (strip_h - pc.height_mm - kerf).max(0.0),
                                },
                                &mut offcuts,
                                &mut waste_rects,
                            );
                        }
                        placed_indices.push(idx);
                        placed.push(pc);
                    }

                    // Right-side remnant of this strip
                    if cur_x < reg.x + reg.w - 15.0 {
                        cut_lines.push(GuillotineCutLine {
                            step,
                            stage: 2,
                            orientation: "V".into(),
                            x1: round2(cur_x - kerf * 0.5),
                            y1: round2(cur_y),
                            x2: round2(cur_x - kerf * 0.5),
                            y2: round2(cur_y + strip_h),
                        });
                        step += 1;
                        add_leftover(
                            FreeRect {
                                x: cur_x,
                                y: cur_y,
                                w: (reg.x + reg.w) - cur_x,
                                h: strip_h,
                            },
                            &mut offcuts,
                            &mut waste_rects,
                        );
                    }

                    cur_y += strip_h + kerf;
                }
            }
            SplitRule::VerticalBay => {
                let mut cur_x = reg.x;
                while cur_x < reg.x + reg.w - 1.0 {
                    let rem_w = (reg.x + reg.w) - cur_x;
                    let mut bay_w = 0.0f64;
                    let mut cur_y = reg.y;
                    let mut bay_items: Vec<(usize, PlacedPiece)> = Vec::new();

                    for (i, p) in candidates.iter().enumerate() {
                        if used_mask[i] || local_used.contains(&i) {
                            continue;
                        }
                        let fits_normal = p.w <= rem_w + 0.01 && p.h <= reg.h + 0.01;
                        let fits_rot = p.allow_rotate && p.h <= rem_w + 0.01 && p.w <= reg.h + 0.01;
                        let chosen = if fits_normal {
                            Some((p.w, p.h, false))
                        } else if fits_rot {
                            Some((p.h, p.w, true))
                        } else {
                            None
                        };
                        if let Some((pw, ph, rot)) = chosen {
                            bay_w = pw;
                            local_used.insert(i);
                            bay_items.push((
                                i,
                                PlacedPiece {
                                    piece_id: p.piece_id.clone(),
                                    order_no: p.order_no.clone(),
                                    customer_name: p.customer_name.clone(),
                                    sr: p.sr.clone(),
                                    x_mm: round2(cur_x),
                                    y_mm: round2(cur_y),
                                    width_mm: round2(pw),
                                    height_mm: round2(ph),
                                    rotated: rot,
                                    polish: p.polish.clone(),
                                    has_edgework: p.has_edgework,
                                    has_bevel: p.has_bevel,
                                    holes: p.holes,
                                    cutouts: p.cutouts,
                                },
                            ));
                            cur_y += ph + kerf;
                            break;
                        }
                    }

                    if bay_items.is_empty() {
                        add_leftover(
                            FreeRect {
                                x: cur_x,
                                y: reg.y,
                                w: rem_w,
                                h: reg.h,
                            },
                            &mut offcuts,
                            &mut waste_rects,
                        );
                        break;
                    }

                    loop {
                        let rem_h = (reg.y + reg.h) - cur_y;
                        if rem_h < 10.0 {
                            break;
                        }
                        let mut best_fit: Option<(usize, f64, f64, bool, f64)> = None;
                        for (i, p) in candidates.iter().enumerate() {
                            if used_mask[i] || local_used.contains(&i) {
                                continue;
                            }
                            let opts: Vec<(f64, f64, bool)> = if p.allow_rotate && (p.w - p.h).abs() > 0.1 {
                                vec![(p.w, p.h, false), (p.h, p.w, true)]
                            } else {
                                vec![(p.w, p.h, false)]
                            };
                            for (pw, ph, rot) in opts {
                                if pw <= bay_w + 0.01 && ph <= rem_h + 0.01 {
                                    let slack_w = bay_w - pw;
                                    let score = slack_w * 10.0 + (rem_h - ph) * 0.05;
                                    if best_fit.map(|b| score < b.4).unwrap_or(true) {
                                        best_fit = Some((i, pw, ph, rot, score));
                                    }
                                }
                            }
                        }
                        let Some((idx, pw, ph, rot, _)) = best_fit else {
                            break;
                        };
                        let p = &candidates[idx];
                        local_used.insert(idx);
                        bay_items.push((
                            idx,
                            PlacedPiece {
                                piece_id: p.piece_id.clone(),
                                order_no: p.order_no.clone(),
                                customer_name: p.customer_name.clone(),
                                sr: p.sr.clone(),
                                x_mm: round2(cur_x),
                                y_mm: round2(cur_y),
                                width_mm: round2(pw),
                                height_mm: round2(ph),
                                rotated: rot,
                                polish: p.polish.clone(),
                                has_edgework: p.has_edgework,
                                has_bevel: p.has_bevel,
                                holes: p.holes,
                                cutouts: p.cutouts,
                            },
                        ));
                        cur_y += ph + kerf;
                    }

                    let cut_x = round2(cur_x + bay_w + kerf * 0.5);
                    if cur_x + bay_w + 1.0 < reg.x + reg.w {
                        cut_lines.push(GuillotineCutLine {
                            step,
                            stage: 1,
                            orientation: "V".into(),
                            x1: cut_x,
                            y1: round2(reg.y),
                            x2: cut_x,
                            y2: round2(reg.y + reg.h),
                        });
                        step += 1;
                    }

                    for (j, (idx, pc)) in bay_items.into_iter().enumerate() {
                        if j > 0 {
                            let hy = round2(pc.y_mm - kerf * 0.5);
                            cut_lines.push(GuillotineCutLine {
                                step,
                                stage: 2,
                                orientation: "H".into(),
                                x1: round2(cur_x),
                                y1: hy,
                                x2: round2(cur_x + bay_w),
                                y2: hy,
                            });
                            step += 1;
                        }
                        if is_3_stage && pc.width_mm + 2.0 < bay_w {
                            let vx = round2(pc.x_mm + pc.width_mm + kerf * 0.5);
                            cut_lines.push(GuillotineCutLine {
                                step,
                                stage: 3,
                                orientation: "V".into(),
                                x1: vx,
                                y1: pc.y_mm,
                                x2: vx,
                                y2: round2(pc.y_mm + pc.height_mm),
                            });
                            step += 1;
                            add_leftover(
                                FreeRect {
                                    x: pc.x_mm + pc.width_mm + kerf,
                                    y: pc.y_mm,
                                    w: (bay_w - pc.width_mm - kerf).max(0.0),
                                    h: pc.height_mm,
                                },
                                &mut offcuts,
                                &mut waste_rects,
                            );
                        }
                        placed_indices.push(idx);
                        placed.push(pc);
                    }

                    if cur_y < reg.y + reg.h - 15.0 {
                        cut_lines.push(GuillotineCutLine {
                            step,
                            stage: 2,
                            orientation: "H".into(),
                            x1: round2(cur_x),
                            y1: round2(cur_y - kerf * 0.5),
                            x2: round2(cur_x + bay_w),
                            y2: round2(cur_y - kerf * 0.5),
                        });
                        step += 1;
                        add_leftover(
                            FreeRect {
                                x: cur_x,
                                y: cur_y,
                                w: bay_w,
                                h: (reg.y + reg.h) - cur_y,
                            },
                            &mut offcuts,
                            &mut waste_rects,
                        );
                    }
                    cur_x += bay_w + kerf;
                }
            }
        }
    }

    let sheet_sqft = round2((stock.width_mm * stock.height_mm) / MM2_TO_SQFT_DIV);
    let used_sqft = round2(
        placed
            .iter()
            .map(|p| (p.width_mm * p.height_mm) / MM2_TO_SQFT_DIV)
            .sum::<f64>(),
    );
    let offcut_sqft = round2(offcuts.iter().map(|o| o.sqft).sum::<f64>());
    let scrap_sqft = round2((sheet_sqft - used_sqft - offcut_sqft).max(0.0));
    let yield_pct = if sheet_sqft > 0.0 {
        round2((used_sqft / sheet_sqft) * 100.0)
    } else {
        0.0
    };
    let waste_pct = if sheet_sqft > 0.0 {
        round2((scrap_sqft / sheet_sqft) * 100.0)
    } else {
        0.0
    };

    let layout = SheetLayout {
        sheet_index,
        source_kind: stock.source_kind.clone(),
        source_id: stock.source_id,
        source_code: stock.code.clone(),
        rack_code: stock.rack_code.clone(),
        sheet_width_mm: stock.width_mm,
        sheet_height_mm: stock.height_mm,
        trim_mm: trim,
        placed,
        cut_lines,
        offcuts,
        waste_rects,
        defect_zones: stock.defect_zones.clone(),
        used_sqft,
        sheet_sqft,
        offcut_sqft,
        scrap_sqft,
        yield_pct,
        waste_pct,
    };

    (layout, placed_indices)
}

/// Strictly verify zero overlapping pieces, zero defect intersections, and within-sheet bounds.
pub fn validate_sheet_geometry(layout: &SheetLayout) -> Result<()> {
    let tol = 0.6;
    for (i, a) in layout.placed.iter().enumerate() {
        if a.x_mm < layout.trim_mm - tol
            || a.y_mm < layout.trim_mm - tol
            || a.x_mm + a.width_mm > layout.sheet_width_mm - layout.trim_mm + tol
            || a.y_mm + a.height_mm > layout.sheet_height_mm - layout.trim_mm + tol
        {
            return Err(GlassPulseError::Optimizer(format!(
                "Piece {} exceeds sheet bounds on sheet {}",
                a.piece_id, layout.sheet_index
            )));
        }
        for d in &layout.defect_zones {
            let ox = (a.x_mm + a.width_mm).min(d.x_mm + d.width_mm) - a.x_mm.max(d.x_mm);
            let oy = (a.y_mm + a.height_mm).min(d.y_mm + d.height_mm) - a.y_mm.max(d.y_mm);
            if ox > tol && oy > tol {
                return Err(GlassPulseError::Optimizer(format!(
                    "Piece {} intersects defect zone {} on sheet {}",
                    a.piece_id, d.label, layout.sheet_index
                )));
            }
        }
        for b in layout.placed.iter().skip(i + 1) {
            let ox = (a.x_mm + a.width_mm).min(b.x_mm + b.width_mm) - a.x_mm.max(b.x_mm);
            let oy = (a.y_mm + a.height_mm).min(b.y_mm + b.height_mm) - a.y_mm.max(b.y_mm);
            if ox > tol && oy > tol {
                return Err(GlassPulseError::Optimizer(format!(
                    "Overlap detected between {} and {} on sheet {}",
                    a.piece_id, b.piece_id, layout.sheet_index
                )));
            }
        }
    }
    Ok(())
}

/// Main 2D Guillotine Optimizer entry point:
/// - Strict glass & thickness matching (zero mismatch guarantee!)
/// - Internal directional grain lock (Moru / Fluted / Kasumi / Line never rotate!)
/// - Remnant-first intelligence (reuses matching offcuts before opening fresh jumbo sheets!)
/// - Multi-strategy search across Fast / Balanced / Max-Yield modes.
pub fn optimize_cut_plan(
    glass_name: &str,
    thickness_mm: f64,
    requests: &[CutPieceRequest],
    stock_sheets: &[StockSheetOption],
    remnants: &[Remnant],
    settings: &OptimizerSettings,
) -> Result<CutPlanResult> {
    if requests.is_empty() {
        return Err(GlassPulseError::Validation("No pieces provided for optimization".into()));
    }

    let mult = if settings.margin_both_sides { 2.0 } else { 1.0 };
    let mut expanded = Vec::new();
    for r in requests {
        let dir_locked = is_directional_glass(&r.glass_name, &settings.directional_keywords)
            || is_directional_glass(glass_name, &settings.directional_keywords);
        let add = if r.has_edgework {
            settings.polish_margin_mm * mult
        } else {
            0.0
        };
        for q in 0..r.qty.max(1) {
            expanded.push(ExpandedPiece {
                piece_id: if r.qty > 1 {
                    format!("{}-{}", r.id, q + 1)
                } else {
                    r.id.clone()
                },
                order_no: r.order_no.clone(),
                customer_name: r.customer_name.clone(),
                sr: r.sr.clone(),
                w: (r.width_mm + add).max(1.0),
                h: (r.height_mm + add).max(1.0),
                allow_rotate: r.allow_rotate && !dir_locked,
                polish: r.polish.clone(),
                has_edgework: r.has_edgework,
                has_bevel: r.has_bevel,
                holes: r.holes,
                cutouts: r.cutouts,
            });
        }
    }

    // Build compatible remnant pool (strictly matched by glass signature + thickness!)
    let mut compatible_remnants: Vec<StockSheetOption> = Vec::new();
    if settings.remnant_first {
        for rem in remnants {
            if rem.status != "AVAILABLE" {
                continue;
            }
            let (ok, _) = glasses_strictly_compatible(
                glass_name,
                thickness_mm,
                &rem.glass_name,
                rem.thickness_mm,
            );
            if ok {
                compatible_remnants.push(StockSheetOption {
                    source_kind: "REMNANT".into(),
                    source_id: Some(rem.id),
                    code: rem.remnant_code.clone(),
                    glass_name: rem.glass_name.clone(),
                    thickness_mm: rem.thickness_mm,
                    batch_code: rem.batch_code.clone(),
                    width_mm: rem.width_mm,
                    height_mm: rem.height_mm,
                    qty_available: 1,
                    rack_code: rem.rack_code.clone(),
                    defect_zones: Vec::new(),
                });
            }
        }
        // Try smallest useful remnants first to save large sheets
        compatible_remnants.sort_by(|a, b| {
            (a.width_mm * a.height_mm)
                .partial_cmp(&(b.width_mm * b.height_mm))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
    }

    let compatible_sheets: Vec<StockSheetOption> = stock_sheets
        .iter()
        .filter(|s| {
            s.qty_available > 0
                && glasses_strictly_compatible(
                    glass_name,
                    thickness_mm,
                    &s.glass_name,
                    s.thickness_mm,
                )
                .0
        })
        .cloned()
        .collect();

    if compatible_sheets.is_empty() && compatible_remnants.is_empty() {
        return Err(GlassPulseError::Validation(format!(
            "No strictly matching stock sheets or remnants found for {} ({}mm)",
            glass_name, thickness_mm
        )));
    }

    let sorts: &[SortMode] = match settings.effort_mode.as_str() {
        "fast" => &[SortMode::HeightDesc, SortMode::AreaDesc],
        "max_yield" => &[
            SortMode::HeightDesc,
            SortMode::WidthDesc,
            SortMode::AreaDesc,
            SortMode::MaxSideDesc,
        ],
        _ => &[SortMode::HeightDesc, SortMode::AreaDesc, SortMode::MaxSideDesc],
    };
    let rules: &[SplitRule] = &[SplitRule::HorizontalShelf, SplitRule::VerticalBay];

    let mut best_plan: Option<(usize, usize, f64, f64, Vec<SheetLayout>, Vec<String>)> = None;

    for &sm in sorts {
        let mut sorted = expanded.clone();
        sort_pieces(&mut sorted, sm);
        let mut used_mask = vec![false; sorted.len()];
        let mut sheets: Vec<SheetLayout> = Vec::new();
        let mut sheet_rem_qty: Vec<u32> = compatible_sheets.iter().map(|s| s.qty_available).collect();
        let mut rem_used: Vec<bool> = vec![false; compatible_remnants.len()];
        let mut s_idx = 1u32;

        // Pass 1: Remnant-first allocation (only keeps a remnant if it places >= 1 piece)
        if settings.remnant_first {
            for (ri, rem) in compatible_remnants.iter().enumerate() {
                if rem_used[ri] || used_mask.iter().all(|u| *u) {
                    continue;
                }
                let mut best_r: Option<(SheetLayout, Vec<usize>)> = None;
                for &rule in rules {
                    let (lay, idxs) = pack_single_sheet_guillotine(rem, &sorted, &used_mask, settings, rule, s_idx);
                    if !idxs.is_empty() {
                        if best_r.as_ref().map(|b| lay.used_sqft > b.0.used_sqft).unwrap_or(true) {
                            best_r = Some((lay, idxs));
                        }
                    }
                }
                if let Some((lay, idxs)) = best_r {
                    validate_sheet_geometry(&lay)?;
                    for i in idxs {
                        used_mask[i] = true;
                    }
                    rem_used[ri] = true;
                    sheets.push(lay);
                    s_idx += 1;
                }
            }
        }

        // Pass 2: Full stock sheets for remaining pieces
        while used_mask.iter().any(|u| !*u) {
            let mut best_s: Option<(usize, SheetLayout, Vec<usize>)> = None;
            for (si, st) in compatible_sheets.iter().enumerate() {
                if sheet_rem_qty[si] == 0 {
                    continue;
                }
                for &rule in rules {
                    let (lay, idxs) =
                        pack_single_sheet_guillotine(st, &sorted, &used_mask, settings, rule, s_idx);
                    if !idxs.is_empty() {
                        let better = match &best_s {
                            None => true,
                            Some((_, cur_lay, _)) => {
                                (lay.used_sqft, lay.offcut_sqft)
                                    > (cur_lay.used_sqft, cur_lay.offcut_sqft)
                            }
                        };
                        if better {
                            best_s = Some((si, lay, idxs));
                        }
                    }
                }
            }
            let Some((si, lay, idxs)) = best_s else {
                break;
            };
            validate_sheet_geometry(&lay)?;
            for i in idxs {
                used_mask[i] = true;
            }
            sheet_rem_qty[si] -= 1;
            sheets.push(lay);
            s_idx += 1;
        }

        let unplaced_ids: Vec<String> = sorted
            .iter()
            .enumerate()
            .filter(|(i, _)| !used_mask[*i])
            .map(|(_, p)| p.piece_id.clone())
            .collect();
        let unplaced_cnt = unplaced_ids.len();
        let full_sheets_used = sheets.iter().filter(|s| s.source_kind == "SHEET").count();
        let total_scrap: f64 = sheets.iter().map(|s| s.scrap_sqft).sum();
        let total_offcut: f64 = sheets.iter().map(|s| s.offcut_sqft).sum();

        let is_better = match &best_plan {
            None => true,
            Some((bu, bfs, bscrap, boff, _, _)) => {
                (unplaced_cnt, full_sheets_used, (total_scrap * 100.0) as i64, -((total_offcut * 100.0) as i64))
                    < (*bu, *bfs, (*bscrap * 100.0) as i64, -((*boff * 100.0) as i64))
            }
        };
        if is_better {
            best_plan = Some((unplaced_cnt, full_sheets_used, total_scrap, total_offcut, sheets, unplaced_ids));
        }
    }

    let (_, _, _, _, sheets, unplaced_ids) = best_plan.unwrap();
    let sheets_used = sheets.iter().filter(|s| s.source_kind == "SHEET").count();
    let remnants_reused = sheets.iter().filter(|s| s.source_kind == "REMNANT").count();
    let remnants_created: usize = sheets.iter().map(|s| s.offcuts.len()).sum();
    let total_used_sqft = round2(sheets.iter().map(|s| s.used_sqft).sum());
    let total_sheet_sqft = round2(sheets.iter().map(|s| s.sheet_sqft).sum());
    let total_offcut_sqft = round2(sheets.iter().map(|s| s.offcut_sqft).sum());
    let total_scrap_sqft = round2(sheets.iter().map(|s| s.scrap_sqft).sum());
    let yield_pct = if total_sheet_sqft > 0.0 {
        round2((total_used_sqft / total_sheet_sqft) * 100.0)
    } else {
        0.0
    };
    let waste_pct = if total_sheet_sqft > 0.0 {
        round2((total_scrap_sqft / total_sheet_sqft) * 100.0)
    } else {
        0.0
    };

    let plan_code = format!(
        "CP-{}-{}",
        Local::now().format("%y%m%d"),
        &uuid::Uuid::new_v4().simple().to_string()[..5].to_uppercase()
    );

    Ok(CutPlanResult {
        plan_code,
        glass_name: glass_name.to_string(),
        thickness_mm,
        stage_mode: settings.stage_mode.clone(),
        kerf_mm: settings.kerf_mm,
        trim_mm: settings.trim_mm,
        sheets,
        unplaced_count: unplaced_ids.len(),
        unplaced_ids,
        sheets_used,
        remnants_reused,
        remnants_created,
        total_used_sqft,
        total_sheet_sqft,
        total_offcut_sqft,
        total_scrap_sqft,
        yield_pct,
        waste_pct,
    })
}

/// Closed-loop atomic inventory sync: deducts used full sheets & remnants and registers new usable offcuts!
pub fn confirm_cut_plan(
    db: &mut GlassPulseDb,
    plan: &CutPlanResult,
    remnant_rack: &str,
) -> Result<i64> {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let plan_json = serde_json::to_string(plan)?;
    let conn = db.conn();
    let tx = conn.unchecked_transaction()?;

    tx.execute(
        "INSERT INTO cut_plans(
            plan_code, glass_name, thickness_mm, sheet_mode, kerf_mm, trim_mm,
            sheets_used, remnants_reused, remnants_created, yield_pct, waste_pct,
            status, plan_json, created_at, confirmed_at
         ) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,'CONFIRMED',?12,?13,?13)",
        params![
            plan.plan_code,
            plan.glass_name,
            plan.thickness_mm,
            plan.stage_mode,
            plan.kerf_mm,
            plan.trim_mm,
            plan.sheets_used as i64,
            plan.remnants_reused as i64,
            plan.remnants_created as i64,
            plan.yield_pct,
            plan.waste_pct,
            plan_json,
            ts
        ],
    )?;
    let plan_id = tx.last_insert_rowid();

    for sh in &plan.sheets {
        if sh.source_kind == "REMNANT" {
            if let Some(rid) = sh.source_id {
                tx.execute(
                    "UPDATE remnants SET status='USED', updated_at=?1 WHERE id=?2",
                    params![ts, rid],
                )?;
            }
        } else if sh.source_kind == "SHEET" {
            if let Some(iid) = sh.source_id {
                let qty: i64 = tx.query_row(
                    "SELECT qty FROM inventory_items WHERE id=?1",
                    params![iid],
                    |r| r.get(0),
                )?;
                let new_qty = (qty - 1).max(0);
                tx.execute(
                    "UPDATE inventory_items SET qty=?1, updated_at=?2 WHERE id=?3",
                    params![new_qty, ts, iid],
                )?;
                tx.execute(
                    "INSERT INTO stock_movements(ts, item_id, delta, qty_after, reason, ref, rack_code, sqft_delta, notes)
                     VALUES(?1,?2,-1,?3,'CUT_PLAN',?4,?5,?6,'Auto-deducted by 2D Cut Plan')",
                    params![ts, iid, new_qty, plan.plan_code, sh.rack_code, -sh.sheet_sqft],
                )?;
            }
        }
        for oc in &sh.offcuts {
            let code = format!(
                "REM-{}-{}",
                Local::now().format("%y%m%d"),
                &uuid::Uuid::new_v4().simple().to_string()[..5].to_uppercase()
            );
            tx.execute(
                "INSERT INTO remnants(
                    remnant_code, glass_name, thickness_mm, batch_code, width_mm, height_mm,
                    sqft, rack_code, parent_cut_plan_id, status, notes, created_at, updated_at
                 ) VALUES(?1,?2,?3,'',?4,?5,?6,?7,?8,'AVAILABLE',?9,?10,?10)",
                params![
                    code,
                    plan.glass_name,
                    plan.thickness_mm,
                    oc.width_mm,
                    oc.height_mm,
                    oc.sqft,
                    remnant_rack,
                    plan_id,
                    format!("Auto-saved from {}", plan.plan_code),
                    ts
                ],
            )?;
        }
    }

    tx.commit()?;
    Ok(plan_id)
}

/// Cleanly reverse a confirmed cut plan (restores full sheets & reused remnants, removes created offcuts).
pub fn undo_cut_plan(db: &mut GlassPulseDb, plan_id: i64) -> Result<()> {
    let ts = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let tx = db
        .conn()
        .unchecked_transaction();
    let _ = tx;
    let tx = TransactionBehavior::Immediate;
    let _ = tx;

    let (status, plan_json, plan_code): (String, String, String) = db.conn().query_row(
        "SELECT status, plan_json, plan_code FROM cut_plans WHERE id=?1",
        params![plan_id],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if status != "CONFIRMED" {
        return Err(GlassPulseError::Validation("Only CONFIRMED plans can be undone".into()));
    }
    let plan: CutPlanResult = serde_json::from_str(&plan_json)?;

    let tx = db.conn().unchecked_transaction()?;
    for sh in &plan.sheets {
        if sh.source_kind == "REMNANT" {
            if let Some(rid) = sh.source_id {
                tx.execute(
                    "UPDATE remnants SET status='AVAILABLE', updated_at=?1 WHERE id=?2",
                    params![ts, rid],
                )?;
            }
        } else if let Some(iid) = sh.source_id {
            let qty: i64 = tx.query_row(
                "SELECT qty FROM inventory_items WHERE id=?1",
                params![iid],
                |r| r.get(0),
            )?;
            let new_qty = qty + 1;
            tx.execute(
                "UPDATE inventory_items SET qty=?1, updated_at=?2 WHERE id=?3",
                params![new_qty, ts, iid],
            )?;
            tx.execute(
                "INSERT INTO stock_movements(ts, item_id, delta, qty_after, reason, ref, rack_code, sqft_delta, notes)
                 VALUES(?1,?2,1,?3,'CUT_PLAN_UNDO',?4,?5,?6,'Reversed cut plan')",
                params![ts, iid, new_qty, plan_code, sh.rack_code, sh.sheet_sqft],
            )?;
        }
    }
    tx.execute(
        "DELETE FROM remnants WHERE parent_cut_plan_id = ?1 AND status = 'AVAILABLE'",
        params![plan_id],
    )?;
    tx.execute(
        "UPDATE cut_plans SET status='UNDONE' WHERE id=?1",
        params![plan_id],
    )?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_req(id: &str, w: f64, h: f64, qty: u32, glass: &str) -> CutPieceRequest {
        CutPieceRequest {
            id: id.into(),
            order_no: "ORD-1".into(),
            customer_name: "Test".into(),
            sr: id.into(),
            glass_name: glass.into(),
            width_mm: w,
            height_mm: h,
            qty,
            polish: "CEP".into(),
            allow_rotate: true,
            has_edgework: true,
            has_bevel: false,
            holes: 0,
            cutouts: 0,
            batch_code: "".into(),
        }
    }

    #[test]
    fn guillotine_zero_overlap_and_remnant_first() {
        let sheets = vec![StockSheetOption {
            source_kind: "SHEET".into(),
            source_id: Some(1),
            code: "CLR-6-A1".into(),
            glass_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            batch_code: "".into(),
            width_mm: 2440.0,
            height_mm: 1830.0,
            qty_available: 5,
            rack_code: "Rack A-1".into(),
            defect_zones: Vec::new(),
        }];
        let remnants = vec![Remnant {
            id: 99,
            remnant_code: "REM-1".into(),
            glass_name: "6MM CLEAR".into(),
            thickness_mm: 6.0,
            batch_code: "".into(),
            width_mm: 1000.0,
            height_mm: 800.0,
            sqft: 8.61,
            rack_code: "Offcut Stand 1".into(),
            parent_cut_plan_id: None,
            status: "AVAILABLE".into(),
            notes: "".into(),
            created_at: "".into(),
        }];
        let reqs = vec![
            mk_req("P1", 900.0, 700.0, 1, "6MM CLEAR"), // Should fit on REM-1 first!
            mk_req("P2", 1200.0, 600.0, 2, "6MM CLEAR"),
            mk_req("P3", 800.0, 500.0, 3, "6MM CLEAR"),
        ];
        let plan = optimize_cut_plan(
            "6MM CLEAR",
            6.0,
            &reqs,
            &sheets,
            &remnants,
            &OptimizerSettings::default(),
        )
        .unwrap();
        assert_eq!(plan.unplaced_count, 0);
        assert_eq!(plan.remnants_reused, 1, "Should reuse matching remnant first!");
        assert!(plan.sheets_used >= 1);
        assert!(plan.yield_pct > 50.0);
        for sh in &plan.sheets {
            validate_sheet_geometry(sh).unwrap();
        }
    }

    #[test]
    fn defect_zone_and_directional_grain_lock() {
        let sheets = vec![StockSheetOption {
            source_kind: "SHEET".into(),
            source_id: Some(1),
            code: "MORU-5".into(),
            glass_name: "5MM MORU FLUTED".into(),
            thickness_mm: 5.0,
            batch_code: "".into(),
            width_mm: 2440.0,
            height_mm: 1830.0,
            qty_available: 2,
            rack_code: "Rack C-1".into(),
            defect_zones: vec![DefectZone {
                x_mm: 0.0,
                y_mm: 0.0,
                width_mm: 400.0,
                height_mm: 400.0,
                label: "Chipped corner".into(),
            }],
        }];
        let reqs = vec![mk_req("M1", 600.0, 1200.0, 2, "5MM MORU FLUTED")];
        let plan = optimize_cut_plan(
            "5MM MORU FLUTED",
            5.0,
            &reqs,
            &sheets,
            &[],
            &OptimizerSettings::default(),
        )
        .unwrap();
        assert_eq!(plan.unplaced_count, 0);
        for sh in &plan.sheets {
            validate_sheet_geometry(sh).unwrap();
            for p in &sh.placed {
                assert!(!p.rotated, "Directional Moru fluted glass must NEVER rotate!");
            }
        }
    }

    #[test]
    fn rejects_gold_mirror_matching_plain_mirror() {
        let sheets = vec![StockSheetOption {
            source_kind: "SHEET".into(),
            source_id: Some(1),
            code: "MIR-5".into(),
            glass_name: "5MM MIRROR".into(),
            thickness_mm: 5.0,
            batch_code: "".into(),
            width_mm: 2440.0,
            height_mm: 1830.0,
            qty_available: 5,
            rack_code: "Rack B-1".into(),
            defect_zones: Vec::new(),
        }];
        let reqs = vec![mk_req("G1", 600.0, 600.0, 1, "5MM GOLD MIRROR")];
        assert!(optimize_cut_plan(
            "5MM GOLD MIRROR",
            5.0,
            &reqs,
            &sheets,
            &[],
            &OptimizerSettings::default()
        )
        .is_err());
    }
}
