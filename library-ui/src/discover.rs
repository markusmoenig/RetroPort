use std::collections::HashMap;

use egui::{
    Align, Color32, Context, Id, Layout, Pos2, Rect, Response, RichText, Sense, Stroke,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};

use crate::{Artwork, Game, PLATFORMS};

const SCREEN: Color32 = Color32::from_rgb(16, 23, 23);
const PANEL: Color32 = Color32::from_rgb(29, 43, 37);
const MUTED: Color32 = Color32::from_rgb(172, 191, 180);
const INK: Color32 = Color32::from_rgb(242, 247, 236);
const ACCENT: Color32 = Color32::from_rgb(194, 244, 142);
const BORDER: Color32 = Color32::from_rgb(65, 85, 74);
const CONTROL_HEIGHT: f32 = 44.0;
const CONTROL_GAP: f32 = 12.0;
const UV: Rect = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));

#[derive(Default)]
pub struct LibraryUi {
    covers: HashMap<String, TextureHandle>,
    platform: Option<&'static str>,
    featured: HashMap<Option<&'static str>, String>,
    details: Option<DetailsPage>,
    library: bool,
    reset_scroll: bool,
    embedded: bool,
    controller_navigation: bool,
}

impl LibraryUi {
    pub fn new(context: &Context) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = SCREEN;
        visuals.override_text_color = Some(INK);
        visuals.hyperlink_color = ACCENT;
        visuals.selection.bg_fill = PANEL;
        visuals.selection.stroke = Stroke::new(2.0, ACCENT);
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "inter-bold".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../fonts/Inter-Bold.ttf"
            ))),
        );
        fonts
            .families
            .insert(display_family(), vec!["inter-bold".into()]);
        fonts.font_data.insert(
            "inter-semibold".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../fonts/Inter-SemiBold.ttf"
            ))),
        );
        let mut controls = vec!["inter-semibold".into()];
        controls.extend(
            fonts.families[&egui::FontFamily::Proportional]
                .iter()
                .cloned(),
        );
        fonts.families.insert(control_family(), controls);
        context.set_fonts(fonts);
        context.set_theme(egui::Theme::Dark);
        context.set_visuals(visuals);
        context.style_mut_of(egui::Theme::Dark, |style| {
            style.text_styles.insert(
                egui::TextStyle::Button,
                egui::FontId::new(14.0, control_family()),
            );
            style.spacing.button_padding = vec2(15.0, 8.0);
        });
        Self::default()
    }

    pub fn embedded(mut self) -> Self {
        self.embedded = true;
        self
    }

    pub fn for_controller(mut self) -> Self {
        self.controller_navigation = true;
        self
    }

    pub fn set_artwork(&mut self, context: &Context, id: &str, artwork: Artwork) {
        let image = egui::ColorImage::from_rgba_unmultiplied(artwork.size, &artwork.pixels);
        let texture = context.load_texture(id, image, TextureOptions::NEAREST);
        self.covers.insert(id.to_owned(), texture);
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        games: &[Game],
        can_continue: impl Fn(&Game) -> bool,
        loading: Option<&str>,
        notice: Option<&str>,
    ) -> Option<Game> {
        if let Some(details) = &mut self.details
            && let Some(game) = games.iter().find(|game| game.id == details.game_id)
        {
            let initial = std::mem::take(&mut details.initial);
            let (play, back) = self.show_details(ui, game, can_continue(game), loading, initial);
            if (play || back)
                && let Some(details) = self.details.take()
            {
                ui.ctx()
                    .memory_mut(|memory| memory.request_focus(details.opener));
                ui.ctx().request_repaint();
            }
            return play.then(|| game.clone());
        }
        self.details = None;

        let mut play = None;
        let (feature_platform, features) = self.features(games);
        let featured = self.feature_index(feature_platform, &features);
        let featured_game = features.get(featured).copied();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(SCREEN))
            .show(ui, |ui| {
                let keyboard_navigation = ui.ctx().memory(|m| m.focused().is_some());
                if !self.controller_navigation
                    && !keyboard_navigation
                    && ui.input(|i| i.key_pressed(egui::Key::Enter))
                {
                    if let Some(game) = featured_game {
                        if !self.library && loading.is_none() {
                            play = Some(game.clone());
                        }
                    }
                }
                let mut scroll = egui::ScrollArea::vertical()
                    .id_salt("browse")
                    .auto_shrink([false, false]);
                if std::mem::take(&mut self.reset_scroll) {
                    scroll = scroll.vertical_scroll_offset(0.0);
                }
                scroll.show(ui, |ui| {
                    let gutter = (ui.available_width() * 0.035).clamp(12.0, 36.0) as i8;
                    egui::Frame::new()
                        .inner_margin(egui::Margin::symmetric(gutter, 17))
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing = vec2(CONTROL_GAP, 9.0);
                            ui.allocate_ui_with_layout(
                                vec2(ui.available_width(), CONTROL_HEIGHT),
                                Layout::left_to_right(Align::Center),
                                |ui| {
                                    if !self.embedded {
                                        let (mark, _) = ui
                                            .allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                                        ui.painter().rect_filled(mark, 5, ACCENT);
                                        ui.painter().rect_stroke(
                                            mark.shrink2(vec2(5.0, 6.0)),
                                            1,
                                            Stroke::new(1.5, SCREEN),
                                            egui::StrokeKind::Inside,
                                        );
                                        ui.label(
                                            RichText::new("RetroPort")
                                                .family(display_family())
                                                .size(23.0)
                                                .color(INK),
                                        );
                                        ui.add_space(8.0);
                                    }
                                    for (label, library) in [("Discover", false), ("Library", true)]
                                    {
                                        let control =
                                            button(ui, label, self.library == library, true);
                                        if self.library == library
                                            && !keyboard_navigation
                                            && ui.input(|input| {
                                                [
                                                    egui::Key::ArrowUp,
                                                    egui::Key::ArrowDown,
                                                    egui::Key::ArrowLeft,
                                                    egui::Key::ArrowRight,
                                                ]
                                                .into_iter()
                                                .any(|key| input.key_pressed(key))
                                                    || (self.controller_navigation
                                                        && input.key_pressed(egui::Key::Enter))
                                            })
                                        {
                                            control.request_focus();
                                        }
                                        if control.clicked() && self.library != library {
                                            self.library = library;
                                            self.reset_scroll = true;
                                            ui.ctx().request_repaint();
                                        }
                                    }
                                },
                            );
                            ui.add_space(4.0);

                            if let Some(notice) = notice {
                                ui.label(RichText::new(notice).color(Color32::LIGHT_YELLOW));
                            }

                            if !self.library
                                && let Some(game) = featured_game
                            {
                                let result = ui
                                    .push_id(("feature", self.platform), |ui| {
                                        self.hero(
                                            ui,
                                            game,
                                            featured,
                                            features.len(),
                                            can_continue(game),
                                            loading,
                                        )
                                    })
                                    .inner;
                                if result.slide != 0 {
                                    let index = (featured as isize + result.slide)
                                        .rem_euclid(features.len() as isize)
                                        as usize;
                                    self.featured
                                        .insert(feature_platform, features[index].id.clone());
                                    ui.ctx().request_repaint();
                                }
                                if let Some(opener) = result.details {
                                    self.details = Some(DetailsPage::new(game, opener));
                                }
                                if result.play {
                                    play = Some(game.clone());
                                }
                                ui.add_space(8.0);
                            }

                            ui.horizontal_wrapped(|ui| {
                                for (platform, label) in std::iter::once((None, "All games")).chain(
                                    PLATFORMS
                                        .into_iter()
                                        .filter(|(name, _)| {
                                            !self.controller_navigation
                                                || games.iter().any(|game| game.platform == *name)
                                        })
                                        .map(|(name, label)| (Some(name), label)),
                                ) {
                                    let filter = control(
                                        ui,
                                        label,
                                        self.platform == platform,
                                        true,
                                        22,
                                        14.0,
                                    );
                                    if filter.clicked() {
                                        if self.controller_navigation {
                                            filter.request_focus();
                                        }
                                        self.platform = platform;
                                        ui.ctx().request_repaint();
                                    }
                                }
                            });
                            ui.add_space(5.0);

                            let mut visible: Vec<_> =
                                games.iter().filter(|game| self.matches(game)).collect();
                            visible.sort_by_key(|game| !game.featured);
                            let recent: Vec<_> = visible
                                .iter()
                                .copied()
                                .filter(|game| can_continue(game))
                                .collect();
                            if let Some(id) = self.shelf(ui, "Continue playing", &recent) {
                                self.details = Some(id);
                            }
                            if self.library {
                                if recent.is_empty() {
                                    empty(ui, "Games you’ve saved will appear here.");
                                }
                            } else if visible.is_empty() {
                                empty(ui, "No games for this platform yet.");
                            } else if let Some(platform) = self.platform {
                                if let Some(id) = self.shelf(ui, platform, &visible) {
                                    self.details = Some(id);
                                }
                            } else {
                                let shelves: [(&str, &[&str]); 2] = [
                                    (
                                        "Action & adventure",
                                        &[
                                            "Platformer",
                                            "Action",
                                            "Arcade",
                                            "Adventure",
                                            "RPG",
                                            "Survival",
                                        ],
                                    ),
                                    ("Puzzle & strategy", &["Puzzle", "Strategy", "City builder"]),
                                ];
                                let mut other = visible.clone();
                                for (title, genres) in shelves {
                                    let items: Vec<_> = visible
                                        .iter()
                                        .copied()
                                        .filter(|game| genres.contains(&game.genre.as_str()))
                                        .collect();
                                    other.retain(|game| !genres.contains(&game.genre.as_str()));
                                    if let Some(id) = self.shelf(ui, title, &items) {
                                        self.details = Some(id);
                                    }
                                }
                                if let Some(id) = self.shelf(ui, "More to discover", &other) {
                                    self.details = Some(id);
                                }
                            }
                        });
                });
            });

        if self.details.is_some() {
            ui.ctx().request_repaint();
        }
        play
    }

    fn show_details(
        &self,
        ui: &mut Ui,
        game: &Game,
        resume: bool,
        loading: Option<&str>,
        initial: bool,
    ) -> (bool, bool) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(SCREEN))
            .show(ui, |ui| {
                let gutter = (ui.available_width() * 0.035).clamp(12.0, 36.0) as i8;
                egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(gutter, 17))
                    .show(ui, |ui| {
                        let back = button(ui, "Back to browsing", false, true);
                        if initial {
                            back.request_focus();
                        }
                        ui.add_space(12.0);
                        let mut scroll = egui::ScrollArea::vertical()
                            .id_salt(("game-details", &game.id))
                            .auto_shrink([false, false]);
                        if initial {
                            scroll = scroll.vertical_scroll_offset(0.0);
                        }
                        let play = scroll
                            .show(ui, |ui| {
                                let wide = ui.available_width() >= 620.0;
                                ui.spacing_mut().item_spacing = vec2(24.0, 12.0);
                                if wide {
                                    ui.columns(2, |columns| {
                                        let play = self.game_info(
                                            &mut columns[0],
                                            game,
                                            resume,
                                            loading,
                                            true,
                                        );
                                        self.game_preview(&mut columns[1], game);
                                        play
                                    })
                                } else {
                                    self.game_title(ui, game, 30.0);
                                    self.game_preview(ui, game);
                                    self.game_info(ui, game, resume, loading, false)
                                }
                            })
                            .inner;
                        (
                            play,
                            back.clicked()
                                || ui.input(|input| input.key_pressed(egui::Key::Escape)),
                        )
                    })
                    .inner
            })
            .inner
    }

    fn game_title(&self, ui: &mut Ui, game: &Game, title_size: f32) {
        let system = if game.genre.is_empty() {
            game.platform.clone()
        } else {
            format!("{}  ·  {}", game.platform, game.genre)
        };
        ui.label(RichText::new(system).color(ACCENT));
        ui.label(
            RichText::new(&game.title)
                .family(display_family())
                .size(title_size)
                .color(INK),
        );
    }

    fn game_preview(&self, ui: &mut Ui, game: &Game) {
        let width = ui.available_width();
        let height = (width * 0.82).clamp(190.0, 420.0);
        let (image, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        self.paint_cover(ui, image, game, true);
    }

    fn game_info(
        &self,
        ui: &mut Ui,
        game: &Game,
        resume: bool,
        loading: Option<&str>,
        wide: bool,
    ) -> bool {
        if wide {
            self.game_title(ui, game, 42.0);
        }
        ui.label(RichText::new(&game.description).size(16.0).color(INK));
        let play = play_button(ui, game, resume, loading).clicked();
        ui.add_space(8.0);
        ui.label(RichText::new(format!("By {}", game.author)).color(MUTED));
        ui.hyperlink_to(&game.license, &game.source);
        if let Some(credit) = &game.artwork_credit {
            let label = format!("Artwork by {} · {}", credit.author, credit.license);
            if credit.source.starts_with("https://") {
                ui.hyperlink_to(label, &credit.source);
            } else {
                ui.label(RichText::new(label).color(MUTED));
            }
        }
        play
    }

    fn matches(&self, game: &Game) -> bool {
        self.platform
            .is_none_or(|platform| game.platform == platform)
    }

    fn features<'a>(&self, games: &'a [Game]) -> (Option<&'static str>, Vec<&'a Game>) {
        if self.platform.is_some() {
            let matching: Vec<_> = games.iter().filter(|game| self.matches(game)).collect();
            if !matching.is_empty() {
                return (self.platform, matching);
            }
        }
        let curated: Vec<_> = games.iter().filter(|game| game.featured).collect();
        let features = if curated.is_empty() {
            games.iter().collect()
        } else {
            curated
        };
        (None, features)
    }

    fn feature_index(&self, platform: Option<&'static str>, games: &[&Game]) -> usize {
        self.featured
            .get(&platform)
            .and_then(|id| games.iter().position(|game| game.id == *id))
            .unwrap_or(0)
    }

    fn hero(
        &self,
        ui: &mut Ui,
        game: &Game,
        index: usize,
        count: usize,
        resume: bool,
        loading: Option<&str>,
    ) -> HeroAction {
        let width = ui.available_width();
        let narrow = width < 560.0;
        let height = if narrow {
            384.0
        } else {
            (width * 0.34).clamp(264.0, 312.0)
        };
        let (area, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
        let tint = PANEL;
        ui.painter().rect_filled(area, 11, tint);

        let art = if narrow {
            Rect::from_min_max(area.min, pos2(area.right(), area.top() + 146.0))
        } else {
            Rect::from_min_max(pos2(area.left() + width * 0.22, area.top()), area.max)
        };
        self.paint_cover(ui, art, game, false);
        let (fade, vertical) = if narrow {
            (
                Rect::from_min_max(pos2(art.left(), art.bottom() - 66.0), art.max),
                true,
            )
        } else {
            (
                Rect::from_min_max(art.min, pos2(area.left() + width * 0.78, art.bottom())),
                false,
            )
        };
        let colors = if vertical {
            [Color32::TRANSPARENT, Color32::TRANSPARENT, tint, tint]
        } else {
            [tint, Color32::TRANSPARENT, Color32::TRANSPARENT, tint]
        };
        let mut mesh = egui::Mesh::default();
        for (pos, color) in [
            fade.left_top(),
            fade.right_top(),
            fade.right_bottom(),
            fade.left_bottom(),
        ]
        .into_iter()
        .zip(colors)
        {
            mesh.colored_vertex(pos, color);
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));

        let text = if narrow {
            Rect::from_min_max(
                pos2(area.left() + 14.0, area.top() + 116.0),
                area.right_bottom() - vec2(16.0, 102.0),
            )
        } else {
            Rect::from_min_max(
                area.min + vec2(29.0, 15.0),
                pos2(area.left() + width * 0.55, area.bottom() - 47.0),
            )
        };
        let mut copy = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(text)
                .layout(Layout::bottom_up(Align::Min)),
        );
        copy.spacing_mut().item_spacing = vec2(CONTROL_GAP, 8.0);

        let (play, details) = copy
            .horizontal_wrapped(|ui| {
                let play = play_button(ui, game, resume, loading).clicked();
                let details = button(ui, "Details", false, true);
                (play, details.clicked().then_some(details.id))
            })
            .inner;
        copy.label(RichText::new(&game.description).size(14.0).color(INK));
        let meta = [&game.platform, &game.genre]
            .into_iter()
            .filter(|s| !s.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("  ·  ");
        copy.label(RichText::new(meta).color(ACCENT));
        copy.label(
            RichText::new(&game.title)
                .family(display_family())
                .size(if narrow { 30.0 } else { 46.0 })
                .color(INK)
                .strong(),
        );
        copy.label(
            RichText::new("FEATURED GAME")
                .size(11.0)
                .color(MUTED)
                .strong(),
        );

        let mut slide = 0;
        if count > 1 {
            let controls =
                Rect::from_min_max(area.max - vec2(164.0, 61.0), area.max - vec2(16.0, 14.0));
            let mut pages = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(controls)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            pages.spacing_mut().item_spacing.x = 9.0;
            if control(&mut pages, "‹", false, true, 22, 23.0)
                .on_hover_text("Previous featured game")
                .clicked()
            {
                slide = -1;
            }
            egui::Frame::new()
                .fill(SCREEN)
                .corner_radius(10)
                .inner_margin(egui::Margin::symmetric(9, 5))
                .show(&mut pages, |ui| {
                    ui.label(
                        RichText::new(format!("{} / {}", index + 1, count))
                            .family(control_family())
                            .size(12.0)
                            .color(INK),
                    );
                });
            if control(&mut pages, "›", false, true, 22, 23.0)
                .on_hover_text("Next featured game")
                .clicked()
            {
                slide = 1;
            }
        }
        HeroAction {
            play,
            details,
            slide,
        }
    }

    fn shelf(&self, ui: &mut Ui, title: &str, games: &[&Game]) -> Option<DetailsPage> {
        if games.is_empty() {
            return None;
        }
        let mut selected = None;
        ui.label(
            RichText::new(title)
                .family(display_family())
                .size(19.0)
                .color(INK),
        );
        let available = ui.available_width();
        let columns = if available < 505.0 { 2.0 } else { 4.0 };
        let width = ((available - (columns - 1.0) * 10.0) / columns).max(112.0);
        ui.push_id((self.platform, title), |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    for game in games {
                        ui.push_id(&game.id, |ui| {
                            let height = width * 9.0 / 16.0;
                            let (area, response) =
                                ui.allocate_exact_size(vec2(width, height + 49.0), Sense::click());
                            response.widget_info(|| {
                                egui::WidgetInfo::labeled(
                                    egui::WidgetType::Button,
                                    true,
                                    &game.title,
                                )
                            });
                            let image = Rect::from_min_size(area.min, vec2(width, height));
                            self.paint_cover(ui, image, game, false);
                            if response.hovered() || response.has_focus() {
                                ui.painter().rect_stroke(
                                    image,
                                    8,
                                    Stroke::new(2.0, ACCENT),
                                    egui::StrokeKind::Inside,
                                );
                            }
                            let caption = Rect::from_min_max(
                                image.left_bottom() + vec2(3.0, 5.0),
                                area.right_bottom(),
                            );
                            let mut text = ui.new_child(
                                egui::UiBuilder::new()
                                    .max_rect(caption)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            text.spacing_mut().item_spacing.y = 2.0;
                            text.add(
                                egui::Label::new(
                                    RichText::new(&game.title).size(14.0).color(INK).strong(),
                                )
                                .truncate(),
                            );
                            text.add(
                                egui::Label::new(
                                    RichText::new(&game.platform).size(11.0).color(MUTED),
                                )
                                .truncate(),
                            );
                            if response.has_focus()
                                && ui.input(|input| {
                                    input.key_pressed(egui::Key::Tab)
                                        || input.key_pressed(egui::Key::ArrowLeft)
                                        || input.key_pressed(egui::Key::ArrowRight)
                                })
                            {
                                response.scroll_to_me(None);
                            }
                            if response.clicked() {
                                selected = Some(DetailsPage::new(game, response.id));
                            }
                        });
                    }
                });
            });
        });
        ui.add_space(9.0);
        selected
    }

    fn paint_cover(&self, ui: &Ui, area: Rect, game: &Game, contain: bool) {
        let paint = ui.painter().with_clip_rect(area);
        paint.rect_filled(area, 8, PANEL);
        if let Some(cover) = self.covers.get(&game.id) {
            let size = cover.size_vec2();
            let scale = if contain {
                (area.width() / size.x).min(area.height() / size.y)
            } else {
                (area.width() / size.x).max(area.height() / size.y)
            };
            paint.image(
                cover.id(),
                Rect::from_center_size(area.center(), size * scale),
                UV,
                Color32::WHITE,
            );
        }
    }
}

#[derive(Default)]
struct HeroAction {
    play: bool,
    details: Option<Id>,
    slide: isize,
}

struct DetailsPage {
    game_id: String,
    opener: Id,
    initial: bool,
}

impl DetailsPage {
    fn new(game: &Game, opener: Id) -> Self {
        Self {
            game_id: game.id.clone(),
            opener,
            initial: true,
        }
    }
}

fn display_family() -> egui::FontFamily {
    egui::FontFamily::Name("retroport-display".into())
}

fn control_family() -> egui::FontFamily {
    egui::FontFamily::Name("retroport-control".into())
}

fn button(ui: &mut Ui, label: &str, active: bool, enabled: bool) -> Response {
    control(ui, label, active, enabled, 10, 14.0)
}

fn control(
    ui: &mut Ui,
    label: &str,
    active: bool,
    enabled: bool,
    radius: u8,
    size: f32,
) -> Response {
    let ink = if !enabled {
        MUTED.gamma_multiply(0.6)
    } else if active {
        SCREEN
    } else {
        INK
    };
    let text = ui.painter().layout_no_wrap(
        label.to_owned(),
        egui::FontId::new(size, control_family()),
        ink,
    );
    // Reserve the full hit area before applying any interaction styling.
    let width = (text.size().x.ceil() + 30.0).max(CONTROL_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(
        vec2(width, CONTROL_HEIGHT),
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label));
    if ui.is_rect_visible(rect) {
        let fill = if active {
            ACCENT
        } else if enabled && response.hovered() {
            PANEL
        } else {
            SCREEN
        };
        let border = if response.has_focus() {
            Stroke::new(2.0, if active { SCREEN } else { ACCENT })
        } else {
            Stroke::new(1.0, if active { ACCENT } else { BORDER })
        };
        let paint = ui.painter();
        paint.rect(rect, radius, fill, border, egui::StrokeKind::Inside);
        paint.galley(rect.center() - text.size() * 0.5, text, ink);
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

fn play_button(ui: &mut Ui, game: &Game, resume: bool, loading: Option<&str>) -> Response {
    let label = if loading == Some(game.id.as_str()) {
        "Loading…"
    } else if resume {
        "▶  Continue"
    } else {
        "▶  Play"
    };
    button(ui, label, true, loading.is_none())
}

fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(text).color(MUTED));
    ui.add_space(14.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wrapped_platform_controls_keep_their_bounds_when_focus_moves() {
        let context = Context::default();
        let _library = LibraryUi::new(&context);
        let draw = |events| {
            let mut controls = Vec::new();
            let mut frame = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(279.0, 240.0))),
                    events,
                    ..Default::default()
                },
                |ui| {
                    controls = ui
                        .horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(CONTROL_GAP, 9.0);
                            std::iter::once("All games")
                                .chain(PLATFORMS.map(|(_, label)| label))
                                .map(|label| {
                                    control(ui, label, label == "All games", true, 22, 14.0)
                                })
                                .collect()
                        })
                        .inner;
                },
            );
            frame.textures_delta.clear();
            controls
        };

        draw(Vec::new());
        let idle = draw(Vec::new());
        let positions: Vec<_> = idle.iter().map(|response| response.rect).collect();
        assert!(positions[3].top() > positions[0].top());
        for index in [0, 1, 4, 7, 0] {
            context.memory_mut(|memory| memory.request_focus(idle[index].id));
            let focused = draw(vec![egui::Event::PointerMoved(positions[index].center())]);
            assert!(focused[index].has_focus());
            assert_eq!(
                focused
                    .iter()
                    .map(|response| response.rect)
                    .collect::<Vec<_>>(),
                positions
            );
        }
    }

    #[test]
    fn controller_menu_filters_only_available_systems_without_launching_the_hero() {
        let context = Context::default();
        let mut library = LibraryUi::new(&context).for_controller();
        let game = |id: &str, platform: &str| Game {
            id: id.into(),
            title: id.into(),
            author: "Test developer".into(),
            platform: platform.into(),
            description: "Test game".into(),
            license: "MIT".into(),
            source: "https://example.com/".into(),
            artwork: None,
            artwork_credit: None,
            rom: crate::Rom {
                url: "https://example.com/test.gb".into(),
                size: 0,
                sha256: String::new(),
                local: None,
            },
            genre: "Action".into(),
            featured: true,
        };
        let games = [
            game("millennium", "Game Boy"),
            game("postie", "Game Boy Color"),
        ];

        let draw = |library: &mut LibraryUi, events| {
            let mut chosen = None;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(820.0, 760.0))),
                    events,
                    ..Default::default()
                },
                |ui| chosen = library.show(ui, &games, |_| false, None, None),
            );
            output.textures_delta.clear();
            assert!(chosen.is_none());
            output
        };
        let key = |key| {
            [true, false]
                .into_iter()
                .map(|pressed| egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .collect()
        };
        fn shape_position(shape: &egui::epaint::Shape, label: &str) -> Option<Pos2> {
            match shape {
                egui::epaint::Shape::Text(text) if text.galley.text() == label => {
                    Some(text.pos + text.galley.size() * 0.5)
                }
                egui::epaint::Shape::Vec(children) => children
                    .iter()
                    .find_map(|shape| shape_position(shape, label)),
                _ => None,
            }
        }

        draw(&mut library, Vec::new());
        let output = draw(&mut library, key(egui::Key::Enter));
        let position = |label| {
            output
                .shapes
                .iter()
                .find_map(|shape| shape_position(&shape.shape, label))
        };
        assert!(position("NES").is_none());
        let all = position("All games").expect("all-games filter");
        let color = position("Game Boy Color").expect("Game Boy Color filter");
        let click = |library: &mut LibraryUi, pos| {
            for pressed in [true, false] {
                draw(
                    library,
                    vec![
                        egui::Event::PointerMoved(pos),
                        egui::Event::PointerButton {
                            pos,
                            button: egui::PointerButton::Primary,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                );
            }
        };

        click(&mut library, color);
        assert_eq!(library.features(&games).1[0].id, "postie");
        click(&mut library, all);
        draw(&mut library, key(egui::Key::ArrowRight));
        draw(&mut library, Vec::new());
        draw(&mut library, key(egui::Key::Enter));
        assert_eq!(library.platform, Some("Game Boy"));
    }
}
