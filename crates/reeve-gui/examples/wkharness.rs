//! The window page's tests in real WebKit: load a page in WebKitGTK and
//! print its title once it starts with `DONE` (the page's test script sets
//! it), then quit. Prints `TIMEOUT` after 60 s. `crates/reeve-gui/ui-tests/
//! run.sh` builds the page and runs this under Xvfb.

use gtk::prelude::*;
use webkit2gtk::{SettingsExt, WebViewExt};

fn main() {
    let uri = std::env::args()
        .nth(1)
        .expect("usage: wkharness file:///path/to/page.html");
    gtk::init().expect("gtk needs a display");
    let win = gtk::Window::new(gtk::WindowType::Toplevel);
    win.set_default_size(1280, 900);
    let view = webkit2gtk::WebView::new();
    if let Some(s) = WebViewExt::settings(&view) {
        s.set_allow_file_access_from_file_urls(true);
        s.set_enable_write_console_messages_to_stdout(true);
    }
    view.connect_title_notify(|v| {
        if let Some(t) = v.title() {
            if t.starts_with("DONE") {
                println!("{t}");
                gtk::main_quit();
            }
        }
    });
    win.add(&view);
    win.show_all();
    view.load_uri(&uri);
    glib::timeout_add_seconds_local(60, || {
        println!("TIMEOUT");
        gtk::main_quit();
        glib::ControlFlow::Break
    });
    gtk::main();
}
