//! Desktop host. Runs in a window, or `--headless` to run a script and write screenshots.
//!
//! pyrenity [--headless] [--script FILE] [--out DIR] [--size WxH] [--seed N] [--quality N]
//!          [--software]
//!
//! In a window, F12 saves a screenshot to `--out`, and lines typed into the terminal run
//! as commands (see pyrenity_app::script).

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Instant;

use pyrenity_app::render::{Quality, Renderer};
use pyrenity_app::script::{Output, Script};
use pyrenity_app::{App, gpu, wgpu};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, MouseButton, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{Window, WindowId};

const FRAME: f32 = 1.0 / 60.0;

struct Args {
    headless: bool,
    script: Option<PathBuf>,
    out: PathBuf,
    size: (u32, u32),
    seed: u64,
    /// A fixed quality tier, or picked automatically when not given.
    quality: Option<u32>,
    software: bool,
    mute: bool,
}

fn parse_args() -> Args {
    let mut a = Args {
        headless: false,
        script: None,
        out: PathBuf::from("."),
        size: (1280, 720),
        seed: 1,
        quality: None,
        software: false,
        mute: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = || it.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--headless" => a.headless = true,
            "--script" => a.script = Some(val().into()),
            "--out" => a.out = val().into(),
            "--size" => {
                let v = val();
                let (w, h) = v.split_once('x').expect("--size WxH");
                a.size = (w.parse().expect("width"), h.parse().expect("height"));
            }
            "--seed" => a.seed = val().parse().expect("seed"),
            "--quality" => a.quality = Some(val().parse().expect("quality")),
            "--software" => a.software = true,
            "--mute" => a.mute = true,
            _ => panic!("unknown argument {arg}"),
        }
    }
    a
}

fn main() {
    let args = parse_args();
    if args.headless {
        headless(args);
    } else {
        let event_loop = EventLoop::new().expect("event loop");
        let mut host = Host::new(args);
        event_loop.run_app(&mut host).expect("run app");
    }
}

fn device(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface>,
    software: bool,
) -> (wgpu::Adapter, wgpu::Device, wgpu::Queue) {
    let ask = |fallback: bool| {
        pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference:
                wgpu::PowerPreference::from_env().unwrap_or(wgpu::PowerPreference::HighPerformance),
            compatible_surface: surface,
            force_fallback_adapter: fallback,
            ..Default::default()
        }))
    };
    // With no GPU (a CI machine), a software one.
    let adapter = ask(software)
        .or_else(|_| ask(true))
        .expect("no GPU adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .expect("no GPU device");
    (adapter, device, queue)
}

fn save_png(path: &Path, rgba: &[u8], (w, h): (u32, u32)) {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).expect("create output dir");
    }
    let file = std::fs::File::create(path).expect("create png");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header()
        .expect("png header")
        .write_image_data(rgba)
        .expect("png data");
    println!("shot {}", path.display());
}

/// Carries out a host command. Returns false to quit.
fn host_command(words: &[String], app: &mut App, out: &Path, shots: &mut u32) -> bool {
    match words[0].as_str() {
        "shot" => {
            let name = words
                .get(1)
                .cloned()
                .unwrap_or_else(|| format!("shot-{:03}.png", *shots));
            *shots += 1;
            let rgba = app.capture();
            save_png(&out.join(name), &rgba, app.renderer.size());
        }
        "size" => {
            if let (Some(w), Some(h)) = (
                words.get(1).and_then(|w| w.parse().ok()),
                words.get(2).and_then(|h| h.parse().ok()),
            ) {
                app.resize((w, h));
            }
        }
        "quit" => return false,
        _ => {}
    }
    true
}

/// Where the fire is kept between runs.
fn fire_file() -> Option<PathBuf> {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("pyrenity").join("fire.txt"))
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Keeps the fire, with when it was kept on the first line.
fn keep_fire(app: &App) {
    if let Some(f) = fire_file() {
        let _ = std::fs::create_dir_all(f.parent().unwrap_or(Path::new(".")));
        let _ = std::fs::write(f, format!("{}\n{}", now_secs(), app.save_text()));
    }
}

/// Brings back the kept fire, if there is one.
fn restore_fire(app: &mut App) -> bool {
    let Some(text) = fire_file().and_then(|f| std::fs::read_to_string(f).ok()) else {
        return false;
    };
    let Some((at, body)) = text.split_once('\n') else {
        return false;
    };
    let away = now_secs().saturating_sub(at.trim().parse().unwrap_or(0)) as f32;
    app.load_text(body, away).is_ok()
}

/// Reads a photo file into RGBA pixels.
fn load_photo(path: &Path) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::open(path).ok()?.to_rgba8();
    Some((img.width(), img.height(), img.into_raw()))
}

/// Opens a web page in the browser.
fn open_url(url: &str) {
    let result = if cfg!(target_os = "windows") {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = result {
        eprintln!("could not open {url}: {e}");
    }
}

/// Does what the app asked the host to do. Returns whether to switch full screen.
fn answer_requests(app: &mut App) -> bool {
    let mut full = false;
    for r in app.take_requests() {
        match r {
            pyrenity_app::menus::HostRequest::PickPhoto => {
                // Drop a photo file onto the window to burn it. Until one is dropped, a
                // made-up one stands in.
                let id = app.paper.add_picture(pyrenity_app::paper::polaroid(
                    pyrenity_app::paper::sample_photo(),
                ));
                let _ = app.toss_photo(id);
            }
            pyrenity_app::menus::HostRequest::WriteNote => {
                let _ = app
                    .toss_note("Letting go of this year's worries, with thanks for all the good.");
            }
            pyrenity_app::menus::HostRequest::FullScreen => full = true,
            pyrenity_app::menus::HostRequest::Open(url) => open_url(&url),
            // Sharing is only in the web page.
            pyrenity_app::menus::HostRequest::Share => {}
        }
    }
    full
}

fn headless(args: Args) {
    let path = args.script.clone().expect("--headless needs --script");
    let text = std::fs::read_to_string(&path).expect("read script");
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let (adapter, device, queue) = device(&instance, None, args.software);
    let info = adapter.get_info();
    println!(
        "adapter {} ({:?}, {:?})",
        info.name, info.device_type, info.backend
    );
    let renderer = Renderer::new(
        device,
        queue,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        args.size,
        Quality::tier(args.quality.unwrap_or(2)),
    );
    let mut app = App::new(renderer, args.seed);
    // Scripted runs keep one quality, so shots compare.
    app.menus.quality = Some(args.quality.unwrap_or(2));
    // Frames are drawn somewhere, so the flames move on the GPU as they would on screen.
    let scratch = gpu::texture_2d(
        &app.renderer.device,
        "headless",
        args.size,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        wgpu::TextureUsages::RENDER_ATTACHMENT,
    );
    let mut scratch_view = scratch.create_view(&Default::default());
    let mut scratch_size = args.size;
    let mut script = Script::new(&text);
    let mut shots = 0;
    while !script.done() {
        for o in script.update(&mut app, FRAME) {
            match o {
                Output::Log(msg) => println!("{msg}"),
                Output::Host(words) => {
                    if !host_command(&words, &mut app, &args.out, &mut shots) {
                        return;
                    }
                }
            }
        }
        app.advance(FRAME);
        let _ = answer_requests(&mut app);
        if app.renderer.size() != scratch_size {
            scratch_size = app.renderer.size();
            let t = gpu::texture_2d(
                &app.renderer.device,
                "headless",
                scratch_size,
                wgpu::TextureFormat::Rgba8UnormSrgb,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            );
            scratch_view = t.create_view(&Default::default());
        }
        app.render(&scratch_view);
    }
    if script.failures > 0 {
        println!("{} failure(s)", script.failures);
        std::process::exit(1);
    }
}

struct Win {
    window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    app: App,
    /// Kept alive while it plays.
    _sound: Option<cpal::Stream>,
}

/// Plays the app's sound on the default output.
fn start_sound(app: &App) -> Option<cpal::Stream> {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let host = cpal::default_host();
    let device = host.default_output_device()?;
    let config = device.default_output_config().ok()?;
    let rate = config.sample_rate().0 as f32;
    let channels = config.channels() as usize;
    let synth = app.synth.clone();
    if let Ok(mut s) = synth.lock() {
        s.set_rate(rate);
    }
    let mut buf = Vec::new();
    let stream = device
        .build_output_stream(
            &config.into(),
            move |out: &mut [f32], _| {
                let frames = out.len() / channels;
                buf.resize(frames * 2, 0.0);
                if let Ok(mut s) = synth.lock() {
                    s.fill(&mut buf);
                }
                for f in 0..frames {
                    for c in 0..channels {
                        out[f * channels + c] = buf[f * 2 + c.min(1)];
                    }
                }
            },
            |e| eprintln!("sound: {e}"),
            None,
        )
        .ok()?;
    stream.play().ok()?;
    Some(stream)
}

struct Host {
    args: Args,
    win: Option<Win>,
    last: Instant,
    script: Option<Script>,
    stdin: mpsc::Receiver<String>,
    shots: u32,
    cursor: (f32, f32),
    /// The right mouse button is down: dragging moves the view.
    panning: bool,
    since_kept: f32,
}

impl Host {
    fn new(args: Args) -> Host {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut line = String::new();
            while std::io::stdin().read_line(&mut line).is_ok_and(|n| n > 0) {
                let _ = tx.send(line.trim().to_string());
                line.clear();
            }
        });
        let script = args
            .script
            .as_ref()
            .map(|p| Script::new(&std::fs::read_to_string(p).expect("read script")));
        Host {
            args,
            win: None,
            last: Instant::now(),
            script,
            stdin: rx,
            shots: 0,
            cursor: (0.0, 0.0),
            panning: false,
            since_kept: 0.0,
        }
    }

    fn frame(&mut self) {
        let Some(win) = &mut self.win else { return };
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().min(0.1);
        self.last = now;
        while let Ok(line) = self.stdin.try_recv() {
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            if words.is_empty() {
                continue;
            }
            match words[0].as_str() {
                "shot" | "size" | "quit" => {
                    if !host_command(&words, &mut win.app, &self.args.out, &mut self.shots) {
                        std::process::exit(0);
                    }
                }
                _ => match win.app.command(&words) {
                    Ok(Some(m)) => println!("{m}"),
                    Ok(None) => println!("ok"),
                    Err(e) => println!("error: {e}"),
                },
            }
        }
        if let Some(script) = &mut self.script {
            for o in script.update(&mut win.app, dt) {
                match o {
                    Output::Log(m) => println!("{m}"),
                    Output::Host(words) => {
                        if !host_command(&words, &mut win.app, &self.args.out, &mut self.shots) {
                            std::process::exit(0);
                        }
                    }
                }
            }
        }
        win.app.advance(dt);
        if answer_requests(&mut win.app) {
            let full = win.window.fullscreen().is_some();
            win.window.set_fullscreen(if full {
                None
            } else {
                Some(winit::window::Fullscreen::Borderless(None))
            });
        }
        self.since_kept += dt;
        if self.since_kept > 60.0 && self.script.is_none() {
            self.since_kept = 0.0;
            keep_fire(&win.app);
        }
        let tex = match win.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                win.surface.configure(&win.app.renderer.device, &win.config);
                return;
            }
            _ => return,
        };
        let view = tex.texture.create_view(&wgpu::TextureViewDescriptor {
            format: Some(win.app.renderer.format),
            ..Default::default()
        });
        win.app.render(&view);
        win.window.pre_present_notify();
        win.app.renderer.queue.present(tex);
    }
}

impl ApplicationHandler for Host {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.win.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title("pyrenity")
            .with_inner_size(LogicalSize::new(self.args.size.0, self.args.size.1));
        let window = Arc::new(el.create_window(attrs).expect("create window"));
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance
            .create_surface(window.clone())
            .expect("create surface");
        let (_adapter, device, queue) = device(&instance, Some(&surface), self.args.software);
        let caps = surface.get_capabilities(&_adapter);
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|f| {
                f.remove_srgb_suffix() == wgpu::TextureFormat::Bgra8Unorm
                    || f.remove_srgb_suffix() == wgpu::TextureFormat::Rgba8Unorm
            })
            .unwrap_or(caps.formats[0]);
        let view_format = gpu::srgb_view_format(format);
        let size = window.inner_size();
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width: size.width.max(1),
            height: size.height.max(1),
            present_mode: wgpu::PresentMode::AutoVsync,
            desired_maximum_frame_latency: 2,
            alpha_mode: caps.alpha_modes[0],
            view_formats: if view_format != format {
                vec![view_format]
            } else {
                vec![]
            },
            color_space: wgpu::SurfaceColorSpace::Auto,
        };
        surface.configure(&device, &config);
        let renderer = Renderer::new(
            device,
            queue,
            view_format,
            (config.width, config.height),
            Quality::tier(self.args.quality.unwrap_or(2)),
        );
        let mut app = App::new(renderer, self.args.seed);
        app.menus.quality = self.args.quality;
        app.ui_scale = window.scale_factor() as f32;
        if self.script.is_none() && !restore_fire(&mut app) {
            app.start_cozy();
        }
        let sound = if self.args.mute {
            None
        } else {
            start_sound(&app)
        };
        self.win = Some(Win {
            window,
            surface,
            config,
            app,
            _sound: sound,
        });
        self.last = Instant::now();
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => {
                if let Some(win) = &self.win
                    && self.script.is_none()
                {
                    keep_fire(&win.app);
                }
                el.exit();
            }
            WindowEvent::Resized(s) => {
                if let Some(win) = &mut self.win
                    && s.width > 0
                    && s.height > 0
                {
                    win.config.width = s.width;
                    win.config.height = s.height;
                    win.surface.configure(&win.app.renderer.device, &win.config);
                    win.app.resize((s.width, s.height));
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                if let Some(win) = &mut self.win {
                    let (x, y) = (position.x as f32, position.y as f32);
                    if self.panning {
                        win.app.pan_drag(x - self.cursor.0, y - self.cursor.1);
                    }
                    win.app.pointer_move(x, y);
                    self.cursor = (x, y);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Right | MouseButton::Middle,
                ..
            } => {
                self.panning = state == ElementState::Pressed;
            }
            WindowEvent::MouseWheel { delta, .. } => {
                if let Some(win) = &mut self.win {
                    let d = match delta {
                        winit::event::MouseScrollDelta::LineDelta(_, y) => -y * 60.0,
                        winit::event::MouseScrollDelta::PixelDelta(p) => -p.y as f32,
                    };
                    win.app.wheel(d);
                }
            }
            WindowEvent::MouseInput {
                state,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(win) = &mut self.win {
                    let (x, y) = self.cursor;
                    match state {
                        ElementState::Pressed => win.app.pointer_down(x, y),
                        ElementState::Released => win.app.pointer_up(x, y),
                    }
                }
            }
            WindowEvent::Touch(t) => {
                if let Some(win) = &mut self.win {
                    let (x, y) = (t.location.x as f32, t.location.y as f32);
                    match t.phase {
                        TouchPhase::Started => {
                            win.app.pointer_move(x, y);
                            win.app.pointer_down(x, y);
                        }
                        TouchPhase::Moved => win.app.pointer_move(x, y),
                        TouchPhase::Ended | TouchPhase::Cancelled => win.app.pointer_up(x, y),
                    }
                }
            }
            WindowEvent::ScaleFactorChanged { scale_factor, .. } => {
                if let Some(win) = &mut self.win {
                    win.app.ui_scale = scale_factor as f32;
                }
            }
            WindowEvent::DroppedFile(path) => {
                if let Some(win) = &mut self.win {
                    match load_photo(&path) {
                        Some((w, h, rgba)) => {
                            let id = win.app.add_photo(w, h, rgba);
                            let _ = win.app.toss_photo(id);
                        }
                        None => eprintln!("could not read {}", path.display()),
                    }
                }
            }
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed
                    && event.physical_key == PhysicalKey::Code(KeyCode::F12)
                    && let Some(win) = &mut self.win
                {
                    let words = vec!["shot".to_string()];
                    host_command(&words, &mut win.app, &self.args.out, &mut self.shots);
                }
            }
            WindowEvent::RedrawRequested => {
                self.frame();
                if let Some(win) = &self.win {
                    win.window.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _el: &ActiveEventLoop) {
        if let Some(win) = &self.win {
            win.window.request_redraw();
        }
    }
}
