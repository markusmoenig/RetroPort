#![cfg(target_arch = "wasm32")]

use std::{cell::RefCell, rc::Rc};

use eframe::egui;
use retroport_controls::Profile;
use retroport_library_ui::{Artwork, Game, LibraryUi, Manifest, decode_artwork};
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{CustomEvent, CustomEventInit, HtmlCanvasElement, Response, Url};

#[wasm_bindgen]
pub struct RetroPortWeb {
    runner: eframe::WebRunner,
}

#[wasm_bindgen]
impl RetroPortWeb {
    pub fn destroy(&self) {
        self.runner.destroy();
    }

    pub fn refresh(&self) {
        if let Some(app) = self.runner.app_mut::<Browser>() {
            app.context.request_repaint();
        }
    }
}

#[wasm_bindgen]
pub fn controls_profile(platform: &str, game_id: &str) -> String {
    let profile = Profile::for_game(platform, game_id);
    let bindings: Vec<_> = profile
        .bindings
        .iter()
        .map(|binding| {
            serde_json::json!({
                "control": binding.control as u8,
                "direction": binding.control.directional(),
                "key": binding.key,
            "aliases": binding.aliases(),
                "button": binding.button as u8,
                "buttonName": binding.button.name(),
                "label": binding.touch_label,
            })
        })
        .collect();
    serde_json::json!({
        "bindings": bindings,
        "hint": profile.keyboard_hint,
        "textInput": profile.text_input,
    })
    .to_string()
}

#[wasm_bindgen]
pub async fn mount(canvas: HtmlCanvasElement, catalogue: String) -> Result<RetroPortWeb, JsValue> {
    let bytes = fetch(&catalogue, 256 * 1024).await?;
    let mut manifest: Manifest =
        serde_json::from_slice(&bytes).map_err(|error| JsValue::from_str(&error.to_string()))?;
    manifest.games.retain(Game::playable);
    if manifest.schema_version != 1 || manifest.games.is_empty() {
        return Err(JsValue::from_str(
            "Unsupported or empty RetroPort catalogue.",
        ));
    }

    let runner = eframe::WebRunner::new();
    let options = eframe::WebOptions {
        renderer: eframe::Renderer::Wgpu,
        dithering: false,
        ..Default::default()
    };
    runner
        .start(
            canvas.clone(),
            options,
            Box::new(move |created| {
                let context = created.egui_ctx.clone();
                let pending = Rc::new(RefCell::new(Vec::new()));
                let mut games = manifest.games;
                for game in &mut games {
                    if let Some(image) = &game.artwork
                        && let Ok(url) = Url::new_with_base(image, &catalogue)
                    {
                        let id = game.id.clone();
                        let pending = Rc::clone(&pending);
                        let context = context.clone();
                        spawn_local(async move {
                            if let Ok(bytes) = fetch(&url.href(), 2 * 1024 * 1024).await
                                && let Ok(artwork) = decode_artwork(&bytes)
                            {
                                pending.borrow_mut().push((id, artwork));
                                context.request_repaint();
                            }
                        });
                    }
                    let rom = game.rom.local.as_deref().unwrap_or(&game.rom.url);
                    if let Ok(url) = Url::new_with_base(rom, &catalogue) {
                        game.rom.url = url.href();
                    }
                }
                Ok(Box::new(Browser {
                    context,
                    canvas,
                    games,
                    pending,
                    library: LibraryUi::new(&created.egui_ctx).embedded(),
                }))
            }),
        )
        .await?;
    Ok(RetroPortWeb { runner })
}

struct Browser {
    context: egui::Context,
    canvas: HtmlCanvasElement,
    games: Vec<Game>,
    pending: Rc<RefCell<Vec<(String, Artwork)>>>,
    library: LibraryUi,
}

impl eframe::App for Browser {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        for (id, artwork) in self.pending.borrow_mut().drain(..) {
            self.library.set_artwork(ui.ctx(), &id, artwork);
        }
        let storage = web_sys::window().and_then(|window| window.local_storage().ok().flatten());
        let can_continue = |game: &Game| {
            storage
                .as_ref()
                .and_then(|storage| {
                    storage
                        .get_item(&format!("retroport:resume:{}:{}", game.id, game.rom.sha256))
                        .ok()
                        .flatten()
                })
                .is_some()
        };
        if let Some(game) = self.library.show(ui, &self.games, can_continue, None, None)
            && let Ok(data) = serde_json::to_string(&game)
        {
            let event = CustomEventInit::new();
            event.set_detail(&JsValue::from_str(&data));
            if let Ok(event) = CustomEvent::new_with_event_init_dict("retroport-play", &event) {
                let _ = self.canvas.dispatch_event(&event);
            }
        }
    }

    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

async fn fetch(url: &str, limit: usize) -> Result<Vec<u8>, JsValue> {
    let window =
        web_sys::window().ok_or_else(|| JsValue::from_str("Browser window unavailable."))?;
    let response: Response = JsFuture::from(window.fetch_with_str(url))
        .await?
        .dyn_into()?;
    if !response.ok() {
        return Err(JsValue::from_str(&format!(
            "Could not fetch {url} ({}).",
            response.status()
        )));
    }
    let buffer = JsFuture::from(response.array_buffer()?).await?;
    let bytes = js_sys::Uint8Array::new(&buffer);
    if bytes.length() as usize > limit {
        return Err(JsValue::from_str("RetroPort asset exceeds its size limit."));
    }
    Ok(bytes.to_vec())
}
