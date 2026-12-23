//! What a Mac program does and winit leaves out: opening files from Finder,
//! and asking about unsaved changes on Quit (⌘Q, the menu, the Dock).
//!
//! macOS tells the application delegate about both. winit 0.30 has a delegate
//! of its own and panics when it finds another one in its place, so the two
//! missing methods are added to winit's class instead.

use std::ffi::{CStr, c_char};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use eframe::{UserEvent, egui};
use objc2::runtime::{AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, sel};
use winit::event_loop::EventLoop;

/// Files macOS asked to open, not opened yet.
static OPEN: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
/// Quit was chosen while there were unsaved changes.
static QUIT: AtomicBool = AtomicBool::new(false);
/// The worksheet has unsaved changes (as of the last frame).
static UNSAVED: AtomicBool = AtomicBool::new(false);
static CONTEXT: OnceLock<egui::Context> = OnceLock::new();

/// `eframe::run_native`, with the two methods added before the program starts:
/// the file a program is started with arrives very early.
pub(crate) fn run(options: eframe::NativeOptions, app: eframe::AppCreator<'_>) -> eframe::Result {
    let event_loop = EventLoop::<UserEvent>::with_user_event().build()?;
    extend_delegate();
    let mut app = eframe::create_native("vNomen", options, app, &event_loop);
    event_loop.run_app(&mut app)?;
    Ok(())
}

/// Wakes the window when macOS calls.
pub(crate) fn set_context(ctx: &egui::Context) {
    let _ = CONTEXT.set(ctx.clone());
}

pub(crate) fn set_unsaved(unsaved: bool) {
    UNSAVED.store(unsaved, Ordering::Relaxed);
}

/// The files macOS asked to open since the last call.
pub(crate) fn files_to_open() -> Vec<PathBuf> {
    std::mem::take(&mut *OPEN.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Was Quit chosen (once)?
pub(crate) fn take_quit() -> bool {
    QUIT.swap(false, Ordering::Relaxed)
}

fn wake() {
    if let Some(ctx) = CONTEXT.get() {
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        ctx.request_repaint();
    }
}

/// `-[NSApplicationDelegate applicationShouldTerminate:]`
extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _: *mut AnyObject) -> usize {
    const CANCEL: usize = 0;
    const NOW: usize = 1;
    if !UNSAVED.load(Ordering::Relaxed) {
        return NOW;
    }
    // stay, and ask as when the window is closed
    QUIT.store(true, Ordering::Relaxed);
    wake();
    CANCEL
}

/// `-[NSApplicationDelegate application:openURLs:]`
extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _: *mut AnyObject, urls: *mut AnyObject) {
    // SAFETY: `urls` is the NSArray of NSURL that AppKit passes; the strings
    // are copied before the pool that owns them is drained.
    let files: Vec<PathBuf> = unsafe {
        let count: usize = msg_send![urls, count];
        (0..count)
            .filter_map(|i| {
                let url: *mut AnyObject = msg_send![urls, objectAtIndex: i];
                let path: *mut AnyObject = msg_send![url, path];
                if path.is_null() {
                    return None;
                }
                let text: *const c_char = msg_send![path, UTF8String];
                (!text.is_null())
                    .then(|| PathBuf::from(CStr::from_ptr(text).to_string_lossy().into_owned()))
            })
            .collect()
    };
    OPEN.lock().unwrap_or_else(|e| e.into_inner()).extend(files);
    wake();
}

fn extend_delegate() {
    // SAFETY: called on the main thread, after winit set its delegate and
    // before the program runs. The functions have the signatures that the type
    // strings and AppKit's documentation give.
    unsafe {
        let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let delegate: *mut AnyObject = msg_send![app, delegate];
        if delegate.is_null() {
            return;
        }
        let class = ffi::object_getClass(delegate).cast_mut();
        let add = |name: Sel, function: Imp, types: &CStr| {
            // adds nothing if a later winit has the method itself
            let _ = ffi::class_addMethod(class, name, function, types.as_ptr());
        };
        type ShouldTerminate = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject) -> usize;
        type OpenUrls = extern "C-unwind" fn(&AnyObject, Sel, *mut AnyObject, *mut AnyObject);
        add(
            sel!(applicationShouldTerminate:),
            std::mem::transmute::<ShouldTerminate, Imp>(should_terminate),
            c"Q@:@",
        );
        add(
            sel!(application:openURLs:),
            std::mem::transmute::<OpenUrls, Imp>(open_urls),
            c"v@:@@",
        );
        // AppKit notes which methods a delegate has when it is set
        let none: *mut AnyObject = std::ptr::null_mut();
        let _: () = msg_send![app, setDelegate: none];
        let _: () = msg_send![app, setDelegate: delegate];
    }
}
