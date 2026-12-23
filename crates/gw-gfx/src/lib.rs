//! The window for SCREEN 1 and SCREEN 2.
//!
//! macOS wants windows on the main thread, so BASIC runs on another one and leaves its picture
//! here. Nothing of the window system is touched before the first picture.

mod keys;
mod picture;

pub use picture::Picture;

use gw_core::screen::Screen;
use gw_core::terminal::{Display, Key};
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy};
use winit::keyboard::ModifiersState;
use winit::window::{Window, WindowId};

/// What the two threads share.
#[derive(Default)]
struct Shared {
    picture: Option<Arc<Picture>>,
    /// BASIC is done.
    over: bool,
    /// There is no window system.
    failed: bool,
    wake: Option<EventLoopProxy<()>>,
}

#[derive(Default)]
struct Link {
    shared: Mutex<Shared>,
    changed: Condvar,
}

impl Link {
    fn change(&self, f: impl FnOnce(&mut Shared)) {
        let mut shared = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut shared);
        if let Some(wake) = &shared.wake {
            // It fails when the loop has ended, and then nobody has to know.
            let _ = wake.send_event(());
        }
        self.changed.notify_all();
    }
    fn look<T>(&self, f: impl FnOnce(&Shared) -> T) -> T {
        f(&self.shared.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

/// The main thread's end.
pub struct Host {
    link: Arc<Link>,
    keys: Sender<Key>,
}

/// BASIC's end: a display that has a window next to it.
pub struct Windowed<D> {
    text: D,
    link: Arc<Link>,
    keys: Receiver<Key>,
    shown: Option<Arc<Picture>>,
}

/// Tells the main thread to go home, also when BASIC's thread panics.
pub struct Guard(Arc<Link>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.change(|s| s.over = true);
    }
}

/// How long to look at the terminal before looking at the window's keys again.
const TURN: Duration = Duration::from_millis(8);

/// The two ends, and the guard that BASIC's thread has to hold.
pub fn link() -> (Host, Connection, Guard) {
    let link = Arc::new(Link::default());
    let (keys, received) = channel();
    let host = Host {
        link: link.clone(),
        keys,
    };
    let guard = Guard(link.clone());
    let connection = Connection {
        link,
        keys: received,
    };
    (host, connection, guard)
}

/// BASIC's end before it has a display.
pub struct Connection {
    link: Arc<Link>,
    keys: Receiver<Key>,
}

impl Connection {
    pub fn beside<D: Display>(self, text: D) -> Windowed<D> {
        Windowed {
            text,
            link: self.link,
            keys: self.keys,
            shown: None,
        }
    }
}

impl<D: Display> Display for Windowed<D> {
    fn suspend(&mut self, on: bool) {
        self.text.suspend(on);
    }

    fn update(&mut self, screen: &Screen) {
        self.text.update(screen);
        let picture = Picture::of(screen);
        if picture.as_ref() != self.shown.as_deref() {
            self.shown = picture.map(Arc::new);
            let picture = self.shown.clone();
            self.link.change(|s| s.picture = picture);
        }
    }

    fn key(&mut self, wait: Duration) -> Option<Key> {
        if self.shown.is_none() {
            return self.text.key(wait);
        }
        let end = Instant::now() + wait;
        loop {
            if let Ok(k) = self.keys.try_recv() {
                return Some(k);
            }
            let left = end.saturating_duration_since(Instant::now());
            if let Some(k) = self.text.key(left.min(TURN)) {
                return Some(k);
            }
            if left.is_zero() {
                return None;
            }
        }
    }
}

impl Host {
    /// Show pictures until BASIC is done.
    pub fn serve(self) {
        {
            let shared = self.link.shared.lock().unwrap_or_else(|e| e.into_inner());
            let wait = self
                .link
                .changed
                .wait_while(shared, |s| s.picture.is_none() && !s.over);
            if wait.unwrap_or_else(|e| e.into_inner()).over {
                return;
            }
        }
        if self.show().is_err() {
            self.link.change(|s| s.failed = true);
            let shared = self.link.shared.lock().unwrap_or_else(|e| e.into_inner());
            drop(self.link.changed.wait_while(shared, |s| !s.over));
        }
    }

    fn show(&self) -> Result<(), Box<dyn std::error::Error>> {
        // Logged in from elsewhere there is no desktop, and macOS ends programs that ask for it.
        #[cfg(target_os = "macos")]
        if std::env::var_os("SSH_CONNECTION").is_some() {
            return Err("no desktop".into());
        }
        let events = EventLoop::<()>::with_user_event().build()?;
        let wake = events.create_proxy();
        self.link.change(|s| s.wake = Some(wake));
        let mut app = App {
            link: self.link.clone(),
            keys: self.keys.clone(),
            window: None,
            surface: None,
            picture: None,
            closed: false,
            #[cfg(target_os = "macos")]
            hidden: false,
            modifiers: ModifiersState::empty(),
        };
        events.run_app(&mut app)?;
        Ok(())
    }
}

type Surface = softbuffer::Surface<Rc<Window>, Rc<Window>>;

struct App {
    link: Arc<Link>,
    keys: Sender<Key>,
    window: Option<Rc<Window>>,
    surface: Option<Surface>,
    picture: Option<Arc<Picture>>,
    /// The user has closed the window. The next SCREEN statement opens it again.
    closed: bool,
    #[cfg(target_os = "macos")]
    hidden: bool,
    modifiers: ModifiersState,
}

/// What winit has no call for.
#[cfg(target_os = "macos")]
mod mac {
    use objc2_app_kit::NSApplication;
    use objc2_foundation::MainThreadMarker;

    /// A hidden application's new windows stay hidden too.
    pub fn unhide() {
        if let Some(main) = MainThreadMarker::new() {
            // SAFETY: on the main thread, and there does not have to be a sender.
            unsafe { NSApplication::sharedApplication(main).unhide(None) };
        }
    }
}

impl App {
    fn follow(&mut self, events: &ActiveEventLoop) {
        let (picture, over) = self.link.look(|s| (s.picture.clone(), s.over));
        if over {
            events.exit();
            return;
        }
        self.picture = picture;
        if self.picture.is_none() {
            self.closed = false;
            self.surface = None;
            if self.window.take().is_some() {
                // The terminal gets the keyboard back.
                #[cfg(target_os = "macos")]
                winit::platform::macos::ActiveEventLoopExtMacOS::hide_application(events);
                #[cfg(target_os = "macos")]
                (self.hidden = true);
            }
            return;
        }
        if self.window.is_none() && !self.closed && self.open(events).is_err() {
            self.link.change(|s| s.failed = true);
            self.closed = true;
        }
        if let Some(w) = &self.window {
            w.request_redraw();
        }
    }

    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), Box<dyn std::error::Error>> {
        #[cfg(target_os = "macos")]
        if std::mem::take(&mut self.hidden) {
            mac::unhide();
        }
        let look = Window::default_attributes()
            .with_title("GW-BASIC")
            .with_inner_size(LogicalSize::new(960.0, 720.0))
            .with_min_inner_size(LogicalSize::new(320.0, 240.0));
        let window = Rc::new(events.create_window(look)?);
        let context = softbuffer::Context::new(window.clone())?;
        self.surface = Some(Surface::new(&context, window.clone())?);
        window.focus_window();
        self.window = Some(window);
        Ok(())
    }

    fn draw(&mut self) -> Result<(), softbuffer::SoftBufferError> {
        let (Some(w), Some(surface), Some(p)) = (&self.window, &mut self.surface, &self.picture)
        else {
            return Ok(());
        };
        let size = w.inner_size();
        let (Some(width), Some(height)) =
            (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        else {
            return Ok(());
        };
        surface.resize(width, height)?;
        let mut buffer = surface.buffer_mut()?;
        p.scale(&mut buffer, size.width as usize, size.height as usize);
        buffer.present()
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        self.follow(events);
    }

    fn user_event(&mut self, events: &ActiveEventLoop, (): ()) {
        self.follow(events);
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::RedrawRequested => {
                // The next picture tries again.
                let _ = self.draw();
            }
            WindowEvent::ModifiersChanged(m) => self.modifiers = m.state(),
            WindowEvent::KeyboardInput { event, .. } if event.state == ElementState::Pressed => {
                for k in keys::keys(&event, self.modifiers) {
                    let _ = self.keys.send(k);
                }
            }
            WindowEvent::CloseRequested => {
                self.surface = None;
                self.window = None;
                self.closed = true;
                let _ = self.keys.send(Key::Break);
            }
            _ => {}
        }
    }
}
