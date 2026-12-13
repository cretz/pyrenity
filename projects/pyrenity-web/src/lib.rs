//! Browser host. The page owns the frame loop and input and calls in here. See
//! `src/main.ts`.

#[cfg(target_arch = "wasm32")]
mod web {
    use pyrenity_app::render::{Quality, Renderer};
    use pyrenity_app::{App, gpu, wgpu};
    use wasm_bindgen::prelude::*;

    fn js_err(e: impl std::fmt::Display) -> JsValue {
        JsValue::from_str(&e.to_string())
    }

    #[wasm_bindgen]
    pub struct Web {
        app: App,
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
    }

    #[wasm_bindgen]
    impl Web {
        pub async fn create(
            canvas: web_sys::HtmlCanvasElement,
            seed: u32,
            quality: u32,
        ) -> Result<Web, JsValue> {
            console_error_panic_hook::set_once();
            let size = (canvas.width().max(1), canvas.height().max(1));
            let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
                backends: wgpu::Backends::BROWSER_WEBGPU,
                ..wgpu::InstanceDescriptor::new_without_display_handle()
            });
            let surface = instance
                .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
                .map_err(js_err)?;
            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: Some(&surface),
                    ..Default::default()
                })
                .await
                .map_err(js_err)?;
            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor::default())
                .await
                .map_err(js_err)?;
            let caps = surface.get_capabilities(&adapter);
            let format = caps.formats[0];
            let view_format = gpu::srgb_view_format(format);
            let config = wgpu::SurfaceConfiguration {
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                format,
                width: size.0,
                height: size.1,
                present_mode: wgpu::PresentMode::AutoVsync,
                desired_maximum_frame_latency: 2,
                alpha_mode: caps.alpha_modes[0],
                view_formats: vec![view_format],
                color_space: wgpu::SurfaceColorSpace::Auto,
            };
            surface.configure(&device, &config);
            let renderer = Renderer::new(device, queue, view_format, size, Quality::tier(quality));
            let app = App::new(renderer, seed as u64);
            Ok(Web {
                app,
                surface,
                config,
            })
        }

        /// Advances and draws one frame.
        pub fn frame(&mut self, dt: f32, width: u32, height: u32) {
            if (width, height) != (self.config.width, self.config.height) && width > 0 && height > 0
            {
                self.config.width = width;
                self.config.height = height;
                self.surface
                    .configure(&self.app.renderer.device, &self.config);
                self.app.resize((width, height));
            }
            self.app.advance(dt);
            let tex = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(t)
                | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
                wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                    self.surface
                        .configure(&self.app.renderer.device, &self.config);
                    return;
                }
                _ => return,
            };
            let view = tex.texture.create_view(&wgpu::TextureViewDescriptor {
                format: Some(self.app.renderer.format),
                ..Default::default()
            });
            self.app.render(&view);
            self.app.renderer.queue.present(tex);
        }

        pub fn pointer_move(&mut self, x: f32, y: f32) {
            self.app.pointer_move(x, y);
        }

        pub fn pointer_down(&mut self, x: f32, y: f32) {
            self.app.pointer_down(x, y);
        }

        pub fn pointer_up(&mut self, x: f32, y: f32) {
            self.app.pointer_up(x, y);
        }

        /// A touch was taken over by a second finger, or cancelled.
        pub fn pointer_cancel(&mut self) {
            self.app.pointer_cancel();
        }

        /// Two fingers: `zoom` over 1 when spreading apart, and how far they slid.
        pub fn gesture(&mut self, zoom: f32, dx: f32, dy: f32) {
            self.app.gesture(zoom, dx, dy);
        }

        /// A mouse wheel or trackpad scroll.
        pub fn wheel(&mut self, delta: f32) {
            self.app.wheel(delta);
        }

        /// Dragging with the right mouse button.
        pub fn pan_drag(&mut self, dx: f32, dy: f32) {
            self.app.pan_drag(dx, dy);
        }

        /// The device's pixels per CSS pixel, for sizing the interface.
        pub fn set_ui_scale(&mut self, scale: f32) {
            self.app.ui_scale = scale;
        }

        /// What the page is asked to do, one per line: `photo` (pick one), `note` (write
        /// one), `fullscreen` (go full screen, or back) or `open URL` (a web page).
        pub fn take_requests(&mut self) -> String {
            self.app
                .take_requests()
                .iter()
                .map(|r| match r {
                    pyrenity_app::menus::HostRequest::PickPhoto => "photo".to_string(),
                    pyrenity_app::menus::HostRequest::WriteNote => "note".to_string(),
                    pyrenity_app::menus::HostRequest::FullScreen => "fullscreen".to_string(),
                    pyrenity_app::menus::HostRequest::Open(url) => format!("open {url}"),
                    pyrenity_app::menus::HostRequest::Share => "share".to_string(),
                })
                .collect::<Vec<_>>()
                .join("\n")
        }

        /// A photo the person picked, as RGBA pixels: its ghost shows on the fire, to lay.
        pub fn toss_photo(&mut self, w: u32, h: u32, rgba: Vec<u8>) -> String {
            let id = self.app.add_photo(w, h, rgba);
            match self.app.toss_photo(id) {
                Ok(()) => "ok".into(),
                Err(e) => e,
            }
        }

        /// A note the person wrote: its ghost shows on the fire, to lay.
        pub fn toss_note(&mut self, text: &str) -> String {
            match self.app.toss_note(text) {
                Ok(()) => "ok".into(),
                Err(e) => e,
            }
        }

        /// The fire as text, to keep in the browser.
        pub fn save_text(&self) -> String {
            self.app.save_text()
        }

        /// Brings back a kept fire, burned on for `away` seconds. False if it could not.
        pub fn load_text(&mut self, text: &str, away: f32) -> bool {
            self.app.load_text(text, away).is_ok()
        }

        /// Fills interleaved stereo samples for the page's audio.
        pub fn sound_fill(&mut self, out: &mut [f32], rate: f32) {
            if let Ok(mut s) = self.app.synth.lock() {
                s.set_rate(rate);
                s.fill(out);
            }
        }

        /// Moves time on without drawing (a page out of sight still hosting a shared
        /// fire, so guests are not left waiting).
        pub fn tick(&mut self, dt: f32) {
            self.app.advance(dt);
        }

        /// The page can share the fire: shows the share button.
        pub fn set_can_share(&mut self, on: bool) {
            self.app.menus.can_share = on;
        }

        /// Starts sharing this fire, as its host.
        pub fn share_host(&mut self) {
            self.app.share_host();
        }

        /// Starts joining a shared fire. Call `share_hello` once the host is reached.
        pub fn share_guest(&mut self) {
            self.app.share_guest();
        }

        pub fn share_hello(&mut self) {
            self.app.share_hello();
        }

        /// Stops sharing. The fire here stays as it is.
        pub fn share_stop(&mut self) {
            self.app.share_stop();
        }

        /// After leaving someone's fire: brings back this device's own, as it was when
        /// joining and burned on for `away` seconds. False if none is kept here.
        pub fn restore_own(&mut self, away: f32) -> bool {
            self.app.restore_own(away)
        }

        /// A message from peer `from` (numbered by the page, a guest's host being 0).
        pub fn share_receive(&mut self, from: u32, bytes: &[u8]) {
            self.app.share_receive(from, bytes);
        }

        /// What to send: each message as a u32 target (0xFFFFFFFF everyone, 0xFFFFFFFE the
        /// host, a peer number with the top bit set everyone but that peer, else a peer
        /// number), a u32 length, then its bytes, little endian.
        pub fn share_outbox(&mut self) -> Vec<u8> {
            use pyrenity_app::share::To;
            const OTHERS: u32 = 0x8000_0000;
            let mut out = Vec::new();
            for (to, bytes) in self.app.share_take_outbox() {
                let t = match to {
                    To::Everyone => u32::MAX,
                    To::Host => u32::MAX - 1,
                    To::Peer(p) => p,
                    To::Others(p) => OTHERS | p,
                };
                out.extend_from_slice(&t.to_le_bytes());
                out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
                out.extend_from_slice(&bytes);
            }
            out
        }

        /// Things to tell the person, one per line.
        pub fn share_notes(&mut self) -> String {
            self.app.share_take_notes().join(
                "
",
            )
        }

        /// Where sharing is up to, as JSON: {"role", "joined", "step", "matched", "apart"},
        /// or {"role": "none"}.
        pub fn share_status(&self) -> String {
            match &self.app.share {
                None => r#"{"role":"none"}"#.into(),
                Some(s) => format!(
                    r#"{{"role":"{}","joined":{},"step":{},"matched":{},"apart":{}}}"#,
                    if s.host { "host" } else { "guest" },
                    s.joined,
                    self.app.world.steps,
                    s.matched,
                    s.apart_count
                ),
            }
        }

        /// Runs a text command (see pyrenity_app::script) and returns what it said.
        pub fn command(&mut self, line: &str) -> String {
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            if words.is_empty() {
                return String::new();
            }
            match self.app.command(&words) {
                Ok(Some(m)) => m,
                Ok(None) => "ok".into(),
                Err(e) => format!("error: {e}"),
            }
        }
    }
}
