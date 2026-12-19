use anyhow::{anyhow, Context, Result};
use slint::platform::{
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    EventLoopProxy, Platform, PlatformError, WindowAdapter,
};
use slint::EventLoopError;
use std::{
    borrow::Cow,
    rc::Rc,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy as TaoProxy},
    window::WindowBuilder,
};
use wry::{
    http::{Request, Response},
    NewWindowResponse, WebViewBuilder, WebViewBuilderExtWindows,
};

const ORIGIN: &str = "https://guardian.localhost/";
const INDEX: &str = include_str!("../web/index.html");
const CSS: &str = include_str!("../web/style.css");
const JS: &str = include_str!("../web/app.js");
enum UserEvent {
    Ui(Box<dyn FnOnce() + Send>),
    Web(String),
}
struct Proxy(std::sync::Mutex<TaoProxy<UserEvent>>);
impl EventLoopProxy for Proxy {
    fn quit_event_loop(&self) -> Result<(), EventLoopError> {
        // Only the native CloseRequested handler may close during an active session.
        Ok(())
    }
    fn invoke_from_event_loop(&self, cb: Box<dyn FnOnce() + Send>) -> Result<(), EventLoopError> {
        self.0
            .lock()
            .map_err(|_| EventLoopError::EventLoopTerminated)?
            .send_event(UserEvent::Ui(cb))
            .map_err(|_| EventLoopError::EventLoopTerminated)
    }
}
struct StatePlatform(TaoProxy<UserEvent>);
impl Platform for StatePlatform {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        // The legacy UI component owns shared state/callbacks only. No Slint window is shown.
        Ok(MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer))
    }
    fn new_event_loop_proxy(&self) -> Option<Box<dyn EventLoopProxy>> {
        Some(Box::new(Proxy(std::sync::Mutex::new(self.0.clone()))))
    }
}
fn assets(req: Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
    let (status, mime, body) = if req.method() != wry::http::Method::GET
        || req.uri().authority().map(|a| a.as_str()) != Some("localhost")
        || req.uri().scheme_str() != Some("guardian")
        || req.uri().query().is_some()
    {
        (404, "text/plain", "Not found")
    } else {
        match req.uri().path() {
            "/" => (200, "text/html; charset=utf-8", INDEX),
            "/style.css" => (200, "text/css; charset=utf-8", CSS),
            "/app.js" => (200, "text/javascript; charset=utf-8", JS),
            _ => (404, "text/plain", "Not found"),
        }
    };
    Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("X-Content-Type-Options", "nosniff")
        .header("Cache-Control", "no-store")
        .body(Cow::Borrowed(body.as_bytes()))
        .expect("fixed assets response")
}

pub fn run() -> Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    slint::platform::set_platform(Box::new(StatePlatform(event_loop.create_proxy())))
        .map_err(|e| anyhow!("Estado da interface: {e}"))?;
    let app = crate::init()?;
    let proxy = event_loop.create_proxy();
    let native = WindowBuilder::new()
        .with_title("Guardian Mod 0.7.1 · Central de Comandos")
        .with_inner_size(LogicalSize::new(1280., 800.))
        .with_min_inner_size(LogicalSize::new(420., 540.))
        .build(&event_loop)?;
    let view = WebViewBuilder::new().with_https_scheme(true)
        .with_incognito(true).with_devtools(false).with_default_context_menus(false)
        .with_drag_drop_handler(|_| true)
        .with_custom_protocol("guardian".into(), |_, req| assets(req))
        .with_navigation_handler(|url| url == ORIGIN || url == "guardian://localhost/")
        .with_new_window_req_handler(|_,_| NewWindowResponse::Deny)
        .with_ipc_handler(move |req| {
            if req.uri().to_string() == ORIGIN && req.body().len() <= 8192 {
                let _ = proxy.send_event(UserEvent::Web(req.into_body()));
            }
        })
        .with_url("guardian://localhost/")
        .build(&native).context("Não foi possível abrir o painel. Verifique se o Microsoft Edge WebView2 Runtime está instalado.")?;
    let mut bridge = crate::web_bridge::Bridge::with_engine(crate::commands::Engine::new(
        app.accounts.clone(),
        app.stop.clone(),
    ));
    let mut ready = false;
    let mut last = String::new();
    event_loop.run(move |event, _, flow| {
        // Keep the native window alive for at least as long as its WebView.
        let _ = &native;
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(125));
        match event {
            Event::UserEvent(UserEvent::Ui(f)) => f(),
            Event::UserEvent(UserEvent::Web(body)) => {
                if body == r#"{"op":"ready"}"# {
                    ready = true;
                    last.clear();
                }
                if ready {
                    bridge.handle(&app.w, &body);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if app.w.get_action_pending() {
                    app.w
                        .set_status("Aguarde a resposta da Twitch antes de fechar.".into());
                } else {
                    *flow = ControlFlow::Exit;
                    return;
                }
            }
            Event::MainEventsCleared => {
                slint::platform::update_timers_and_animations();
                if ready {
                    let data = bridge.snapshot(&app.w).to_string();
                    if data != last
                        && view
                            .evaluate_script(&format!("window.guardianState?.({data})"))
                            .is_ok()
                    {
                        last = data;
                    }
                }
            }
            _ => {}
        }
    });
}

pub fn show_error(error: &anyhow::Error) {
    #[link(name = "user32")]
    extern "system" {
        fn MessageBoxW(wnd: isize, text: *const u16, title: *const u16, flags: u32) -> i32;
    }
    let text: Vec<_> = format!("{error:#}").encode_utf16().chain([0]).collect();
    let title: Vec<_> = "Guardian Mod Web".encode_utf16().chain([0]).collect();
    // The Win32 API borrows both null-terminated strings for the call.
    unsafe {
        MessageBoxW(0, text.as_ptr(), title.as_ptr(), 0x10);
    }
}
