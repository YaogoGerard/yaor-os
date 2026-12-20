//! Rend chaque app en PPM (contrôle visuel sans Wayland) :
//! cargo run -p yaor-apps --example preview -- <dossier>
use yaor_app::{App, KeyInput, Key};
use yaor_apps::{calc::Calc, editor::Editor, monitor::Monitor, viewer::Viewer};
use yaor_ui::{CpuPainter, Painter, Rect, Theme};

fn shot(app: &mut dyn App, th: &Theme, w: i32, h: i32, path: &str) {
    let mut buf = vec![0u8; (w * h * 4) as usize];
    {
        let mut p = CpuPainter::new(&mut buf, w, h);
        p.fill_rect(Rect { x: 0, y: 0, w, h }, th.panel_bg);
        app.paint(&mut p, th, w, h);
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    for px in buf.chunks(4) {
        out.extend_from_slice(&[px[2], px[1], px[0]]);
    }
    std::fs::write(path, out).unwrap();
}

fn main() {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    let th = Theme::CANONIQUE;
    let mut c = Calc::default();
    for k in ["2", "×", "(", "3", "+", "4", ")", "="] { c.press(k); }
    c.press("√("); c.press("1"); c.press("6");
    shot(&mut c, &th, 340, 520, &format!("{dir}/calc.ppm"));
    let mut e = Editor::from_text("fn main() {\n    println!(\"Bonjour YAOR\");\n    // éditeur caméléon\n}\n");
    e.key(KeyInput::plain(Key::Down));
    e.key(KeyInput { key: Key::Right, ctrl: false, shift: true, alt: false });
    e.key(KeyInput { key: Key::Right, ctrl: false, shift: true, alt: false });
    e.key(KeyInput { key: Key::Right, ctrl: false, shift: true, alt: false });
    shot(&mut e, &th, 640, 320, &format!("{dir}/edit.ppm"));
    let mut m = Monitor::new();
    std::thread::sleep(std::time::Duration::from_millis(600));
    m.refresh();
    m.refresh();
    m.key(KeyInput::plain(Key::Down));
    shot(&mut m, &th, 720, 520, &format!("{dir}/monitor.ppm"));
    let mut v = Viewer::new(std::env::args().nth(2).map(Into::into));
    shot(&mut v, &th, 600, 400, &format!("{dir}/view.ppm"));
}
