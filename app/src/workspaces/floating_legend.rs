use egui::{Align, Color32, Id, Pos2, Rect, Sense, Ui, Vec2, vec2};
use egui_plot::{PlotItem, PlotUi};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Default)]
struct LegendState {
    offset: Option<Vec2>,
    rect: Option<Rect>,
    hidden: BTreeSet<String>,
    hovered: Option<String>,
}

/// A plot legend painted on the plot's layer so it appears in PNG and PDF exports.
pub(super) struct FloatingLegend {
    id: Id,
    state: LegendState,
    entries: BTreeMap<String, Color32>,
}

impl FloatingLegend {
    pub(super) fn new(ui: &Ui, id: &str) -> Self {
        let id = Id::unique((id, "floating_legend"));
        Self {
            id,
            state: ui.data(|d| d.get_temp(id)).unwrap_or_default(),
            entries: BTreeMap::new(),
        }
    }

    pub(super) fn contains_pointer(&self, ui: &Ui) -> bool {
        self.state
            .rect
            .is_some_and(|rect| ui.rect_contains_pointer(rect))
    }

    pub(super) fn add<'a>(&mut self, plot: &mut PlotUi<'a>, mut item: impl PlotItem + 'a) {
        let name = item.name();
        if !name.is_empty() {
            let color = item.color();
            let entry = self.entries.entry(name.to_owned()).or_insert(color);
            if *entry != color {
                *entry = Color32::TRANSPARENT;
            }
            if self.state.hidden.contains(name) {
                return;
            }
            if self.state.hovered.as_deref() == Some(name) {
                item.highlight();
            }
        }
        plot.add(item);
    }

    pub(super) fn show(
        mut self,
        ui: &mut Ui,
        plot: Rect,
        align: Align,
        text_style: egui::TextStyle,
    ) {
        let bounds = plot.shrink(4.0);
        self.state.rect = None;
        if !self.entries.is_empty() && bounds.width() > 24.0 && bounds.height() > 16.0 {
            let font = text_style.resolve(ui.style());
            let rows = ui.fonts_mut(|f| {
                self.entries
                    .keys()
                    .map(|name| f.layout_delayed_color(name.clone(), font.clone(), f32::INFINITY))
                    .collect::<Vec<_>>()
            });
            let spacing = ui.spacing().item_spacing.y;
            let row_width = rows
                .iter()
                .map(|g| g.size().x + 1.2 * g.size().y)
                .fold(0.0, f32::max);
            let row_height =
                rows.iter().map(|g| g.size().y).sum::<f32>() + spacing * (rows.len() - 1) as f32;
            let stroke = ui.visuals().window_stroke();
            let padding = vec2(16.0, 8.0) + Vec2::splat(stroke.width * 2.0);
            let scroll_width = if row_height + padding.y > bounds.height() {
                ui.spacing().scroll.allocated_width()
            } else {
                0.0
            };
            let size = (vec2(row_width + scroll_width, row_height) + padding).min(bounds.size());
            let max_offset = bounds.size() - size;
            let clamp = |offset: Vec2| offset.max(Vec2::ZERO).min(max_offset);
            let initial = vec2(
                if align == Align::RIGHT {
                    max_offset.x
                } else {
                    0.0
                },
                0.0,
            );
            let offset = clamp(self.state.offset.unwrap_or(initial));
            let rect = Rect::from_min_size(bounds.min + offset, size);
            self.state.rect = Some(rect);
            let grip = ui
                .interact(rect, self.id.with("frame"), Sense::drag())
                .on_hover_and_drag_cursor(egui::CursorIcon::Grab);
            let mut drag = grip.drag_delta();
            let mut hovered = None;
            let mut picked = None;
            let frame = egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(8, 4))
                .corner_radius(ui.visuals().window_corner_radius)
                .fill(ui.visuals().extreme_bg_color)
                .stroke(stroke)
                .multiply_with_opacity(0.75);
            let mut overlay = ui.new_child(egui::UiBuilder::new().id_salt(self.id).max_rect(rect));
            overlay.set_clip_rect(overlay.clip_rect().intersect(rect));
            frame.show(&mut overlay, |ui| {
                let height = (size.y - padding.y).max(0.0);
                egui::ScrollArea::vertical()
                    .max_height(height)
                    .min_scrolled_height(height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for ((name, color), galley) in self.entries.iter().zip(rows) {
                            let checked = !self.state.hidden.contains(name);
                            let h = galley.size().y;
                            let width = (galley.size().x + 1.2 * h).min(ui.available_width());
                            let (row, _) = ui
                                .allocate_exact_size(vec2(ui.available_width(), h), Sense::hover());
                            let x = if align == Align::RIGHT {
                                row.right() - width
                            } else {
                                row.left()
                            };
                            let response = ui
                                .interact(
                                    Rect::from_min_size(Pos2::new(x, row.top()), vec2(width, h)),
                                    self.id.with(name),
                                    Sense::click_and_drag(),
                                )
                                .on_hover_and_drag_cursor(egui::CursorIcon::Grab);
                            response.widget_info(|| {
                                egui::WidgetInfo::selected(
                                    egui::Role::CheckBox,
                                    true,
                                    checked,
                                    name,
                                )
                            });
                            if response.clicked() {
                                picked = Some(name.clone());
                            }
                            if response.hovered() {
                                hovered = Some(name.clone());
                            }
                            drag += response.drag_delta();
                            let visuals = ui.style().interact(&response);
                            let text = ui.visuals().text_color();
                            let icon_x = if align == Align::RIGHT {
                                row.right() - h / 2.0
                            } else {
                                x + h / 2.0
                            };
                            let icon = Pos2::new(icon_x, row.center().y);
                            ui.painter()
                                .circle(icon, 0.35 * h, visuals.bg_fill, visuals.bg_stroke);
                            if checked {
                                ui.painter().circle_filled(
                                    icon,
                                    0.25 * h,
                                    if *color == Color32::TRANSPARENT {
                                        text
                                    } else {
                                        *color
                                    },
                                );
                            }
                            let text_x = if align == Align::RIGHT {
                                x
                            } else {
                                x + 1.2 * h
                            };
                            let text_clip = Rect::from_min_max(
                                Pos2::new(text_x, row.top()),
                                Pos2::new(
                                    if align == Align::RIGHT {
                                        row.right() - 1.2 * h
                                    } else {
                                        row.right()
                                    },
                                    row.bottom(),
                                ),
                            );
                            ui.painter().with_clip_rect(text_clip).galley(
                                Pos2::new(text_x, row.top()),
                                galley,
                                text,
                            );
                        }
                    });
            });
            if drag != Vec2::ZERO {
                self.state.offset = Some(clamp(offset + drag));
                ui.ctx().request_repaint();
            } else if self.state.offset.is_some() {
                self.state.offset = Some(offset);
            }
            if let Some(name) = picked {
                if ui.input(|i| i.modifiers.alt) {
                    let isolated = self
                        .entries
                        .keys()
                        .all(|n| *n == name || self.state.hidden.contains(n));
                    self.state.hidden = self
                        .entries
                        .into_keys()
                        .filter(|n| !isolated && *n != name)
                        .collect();
                } else if !self.state.hidden.remove(&name) {
                    self.state.hidden.insert(name);
                }
                ui.ctx().request_repaint();
            }
            if self.state.hovered != hovered {
                self.state.hovered = hovered;
                ui.ctx().request_repaint();
            }
        }
        ui.data_mut(|d| d.insert_temp(self.id, self.state));
    }
}
