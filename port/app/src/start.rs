//! Das Startfenster unter Windows: Abbild wählen, einrichten, spielen, Einstellungen, Steuerung. In allen drei Wii-Ports gleich;
//! was sie unterscheidet, steht in `theme.rs`. Gezeichnet mit GDI+, in Maßen eines Bildes von 1280 × 720.

use crate::menu::{self, Row};
use crate::mods;
use crate::options::Options;
use crate::setup::{self, Step, window::wide};
use crate::theme;
use crate::words::t;
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
// (GDI+ bringt ein eigenes `Ok` mit.)
use std::result::Result::Ok;
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, SHCreateMemStream};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const DONE_WELL: Status = 0;
const WIDTH: f32 = 1280.0;
const HEIGHT: f32 = 720.0;
const LEFT: f32 = 72.0;
const WHITE: u32 = 0xffff_ffff;
const PALE: u32 = 0xffdc_e9e7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Event {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    Moved(i32, i32),
    Clicked(i32, i32),
    Close,
}

thread_local! {
    static EVENTS: RefCell<Vec<Event>> = const { RefCell::new(Vec::new()) };
    static DROPPED: RefCell<Option<PathBuf>> = const { RefCell::new(None) };
    /// Das fertige Bild, wie es ins Fenster kommt.
    static PICTURE: Cell<(HDC, i32, i32)> = const { Cell::new((null_mut(), 0, 0)) };
    static HAND: Cell<bool> = const { Cell::new(false) };
}

fn put(event: Event) {
    EVENTS.with_borrow_mut(|events| events.push(event));
}

unsafe extern "system" fn handle(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || ((l & 0xffff) as i16 as i32, ((l >> 16) & 0xffff) as i16 as i32);
    // SAFETY: Windows' eigene Werte, und ein Bild, das so lange lebt wie das Fenster.
    unsafe {
        match message {
            WM_CLOSE => put(Event::Close),
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut paint = std::mem::zeroed();
                let dc = BeginPaint(window, &mut paint);
                let (picture, width, height) = PICTURE.get();
                BitBlt(dc, 0, 0, width, height, picture, 0, 0, SRCCOPY);
                EndPaint(window, &paint);
            }
            WM_MOUSEMOVE => put(Event::Moved(at().0, at().1)),
            WM_LBUTTONDOWN => put(Event::Clicked(at().0, at().1)),
            WM_SETCURSOR if (l & 0xffff) as u32 == HTCLIENT => {
                SetCursor(LoadCursorW(null_mut(), if HAND.get() { IDC_HAND } else { IDC_ARROW }));
                return 1;
            }
            WM_KEYDOWN => {
                // (Gehalten wiederholen sich nur die Richtungen.)
                let first = l & (1 << 30) == 0;
                match w as VIRTUAL_KEY {
                    VK_UP => put(Event::Up),
                    VK_DOWN => put(Event::Down),
                    VK_LEFT => put(Event::Left),
                    VK_RIGHT => put(Event::Right),
                    VK_TAB if GetKeyState(VK_SHIFT as i32) < 0 => put(Event::Up),
                    VK_TAB => put(Event::Down),
                    VK_RETURN | VK_SPACE if first => put(Event::Accept),
                    VK_ESCAPE | VK_BACK if first => put(Event::Back),
                    _ => {}
                }
            }
            WM_DROPFILES => {
                let drop = w as _;
                let length = DragQueryFileW(drop, 0, null_mut(), 0);
                let mut name = vec![0u16; length as usize + 1];
                DragQueryFileW(drop, 0, name.as_mut_ptr(), length + 1);
                DragFinish(drop);
                use std::os::windows::ffi::OsStringExt;
                DROPPED.set(Some(std::ffi::OsString::from_wide(&name[..length as usize]).into()));
            }
            _ => return DefWindowProcW(window, message, w, l),
        }
    }
    0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Font {
    Title,
    Text,
    Strong,
}

/// Zeichnet in Maßen von 1280 × 720.
struct Canvas {
    dc: HDC,
    back: HDC,
    size: (i32, i32),
    scale: f32,
    graphics: *mut GpGraphics,
    fonts: *mut GpFontCollection,
    format: *mut GpStringFormat,
}

impl Canvas {
    /// `width`, `height`: die Größe des Fensters in Pixeln.
    fn new(width: i32, height: i32) -> Step<Canvas> {
        // SAFETY: GDI+ bekommt nur Zeiger auf Dinge, die bis nach dem Aufruf leben (Bild und Schriften immer), und jeder Griff wird geprüft, bevor er gilt.
        unsafe {
            let mut token = 0;
            let start = GdiplusStartupInput { GdiplusVersion: 1, ..std::mem::zeroed() };
            if GdiplusStartup(&mut token, &start, null_mut()) != DONE_WELL {
                return Err("GDI+".into());
            }
            let sheet = || {
                let dc = CreateCompatibleDC(null_mut());
                let head = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: width, biHeight: -height, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
                let mut bits = null_mut();
                let bitmap = CreateDIBSection(dc, &BITMAPINFO { bmiHeader: head, ..std::mem::zeroed() }, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                SelectObject(dc, bitmap);
                dc
            };
            let (dc, back) = (sheet(), sheet());
            // Das Hintergrundbild, einmal auf die Größe des Fensters gebracht.
            let stream = SHCreateMemStream(theme::PICTURE.as_ptr(), theme::PICTURE.len() as u32);
            let (mut image, mut onto) = (null_mut(), null_mut());
            if GdipCreateBitmapFromStream(stream, &mut image) == DONE_WELL && GdipCreateFromHDC(back, &mut onto) == DONE_WELL {
                GdipSetInterpolationMode(onto, InterpolationModeHighQualityBicubic);
                GdipSetPixelOffsetMode(onto, PixelOffsetModeHighQuality);
                GdipDrawImageRectI(onto, image.cast(), 0, 0, width, height);
                GdipDeleteGraphics(onto);
                GdipDisposeImage(image.cast());
            }
            let (mut graphics, mut fonts, mut format) = (null_mut(), null_mut(), null_mut());
            if GdipCreateFromHDC(dc, &mut graphics) != DONE_WELL || GdipNewPrivateFontCollection(&mut fonts) != DONE_WELL {
                return Err("GDI+".into());
            }
            for font in [theme::TITLE_FONT, include_bytes!("../start/text.ttf"), include_bytes!("../start/fett.ttf")] {
                GdipPrivateAddMemoryFont(fonts, font.as_ptr().cast(), font.len() as i32);
            }
            GdipSetSmoothingMode(graphics, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(graphics, PixelOffsetModeHighQuality);
            GdipSetTextRenderingHint(graphics, TextRenderingHintAntiAlias);
            let mut generic = null_mut();
            GdipStringFormatGetGenericTypographic(&mut generic);
            GdipCloneStringFormat(generic, &mut format);
            Ok(Canvas { dc, back, size: (width, height), scale: width as f32 / WIDTH, graphics, fonts, format })
        }
    }

    fn background(&self) {
        // SAFETY: zwei Bilder gleicher Größe.
        unsafe { BitBlt(self.dc, 0, 0, self.size.0, self.size.1, self.back, 0, 0, SRCCOPY) };
    }

    fn filled(&self, color: u32, draw: impl FnOnce(*mut GpBrush)) {
        let mut brush = null_mut();
        // SAFETY: der Pinsel gilt, bis er gelöscht wird.
        unsafe {
            if GdipCreateSolidFill(color, &mut brush) == DONE_WELL {
                draw(brush.cast());
                GdipDeleteBrush(brush.cast());
            }
        }
    }

    fn rect(&self, [x, y, w, h]: [f32; 4], color: u32) {
        let s = self.scale;
        // SAFETY: gültige Griffe.
        self.filled(color, |brush| unsafe {
            GdipFillRectangle(self.graphics, brush, x * s, y * s, w * s, h * s);
        });
    }

    /// Dunkelt das Bild von links bis `end` ab, mit weichem Rand.
    fn shade(&self, end: f32) {
        const STEPS: u32 = 40;
        self.rect([0.0, 0.0, (end * self.scale).round() / self.scale, HEIGHT], theme::DARK);
        for i in 0..STEPS {
            // (Ganze Pixel, sonst gibt es Streifen.)
            let at = |i: u32| ((end + 4.0 * i as f32) * self.scale).round() / self.scale;
            let alpha = (theme::DARK >> 24) * (STEPS - i) / (STEPS + 1);
            self.rect([at(i), 0.0, at(i + 1) - at(i), HEIGHT], alpha << 24 | theme::DARK & 0xff_ffff);
        }
    }

    fn round(&self, [x, y, w, h]: [f32; 4], radius: f32, color: u32) {
        let s = self.scale;
        let (x, y, w, h, d) = (x * s, y * s, w * s, h * s, (radius * 2.0 * s).min(h * s));
        // SAFETY: der Pfad gilt, bis er gelöscht wird.
        self.filled(color, |brush| unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeAlternate, &mut path) == DONE_WELL {
                GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                GdipClosePathFigure(path);
                GdipFillPath(self.graphics, brush, path);
                GdipDeletePath(path);
            }
        });
    }

    fn shape(&self, points: &[[f32; 2]], color: u32) {
        let points: Vec<PointF> = points.iter().map(|[x, y]| PointF { X: x * self.scale, Y: y * self.scale }).collect();
        // SAFETY: die Punkte leben bis nach dem Aufruf.
        self.filled(color, |brush| unsafe {
            GdipFillPolygon(self.graphics, brush, points.as_ptr(), points.len() as i32, FillModeAlternate);
        });
    }

    /// Schreibt den Text ab `x`, `y` (Oberkante), umbrochen auf `width`, und sagt, wie breit und hoch er ist. `align`: 0 links, 1 mittig, 2 rechts in `width`.
    fn text(&self, text: &str, [x, y]: [f32; 2], width: f32, font: Font, size: f32, align: i32, color: u32) -> [f32; 2] {
        let s = self.scale;
        let name = wide(match font {
            Font::Title => theme::TITLE_FACE,
            Font::Text => "Start Text",
            Font::Strong => "Start Fett",
        });
        let text = wide(text);
        let mut size_drawn = [0.0; 2];
        // SAFETY: alle Zeiger gelten bis nach dem Aufruf, jeder Griff wird wieder gelöscht.
        unsafe {
            let (mut family, mut drawn) = (null_mut(), null_mut());
            if GdipCreateFontFamilyFromName(name.as_ptr(), self.fonts, &mut family) != DONE_WELL && GdipCreateFontFamilyFromName(wide("Segoe UI").as_ptr(), null_mut(), &mut family) != DONE_WELL {
                return size_drawn;
            }
            if GdipCreateFont(family, size * s, FontStyleRegular, UnitPixel, &mut drawn) == DONE_WELL {
                GdipSetStringFormatAlign(self.format, align);
                let place = RectF { X: x * s, Y: y * s, Width: width * s, Height: 4000.0 };
                let mut around = std::mem::zeroed::<RectF>();
                GdipMeasureString(self.graphics, text.as_ptr(), -1, drawn, &place, self.format, &mut around, null_mut(), null_mut());
                size_drawn = [around.Width / s, around.Height / s];
                self.filled(color, |brush| {
                    GdipDrawString(self.graphics, text.as_ptr(), -1, drawn, &place, self.format, brush);
                });
                GdipDeleteFont(drawn);
            }
            GdipDeleteFontFamily(family);
        }
        size_drawn
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Page {
    /// Das Abbild fehlt; der Text sagt, was beim letzten Versuch nicht ging.
    Choose(String),
    Working,
    Menu,
    Settings,
    Controls,
}

/// Was sich wählen lässt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    Play,
    Settings,
    Controls,
    Image,
    Quit,
    Set(Row),
    Back,
}

struct Start<'a> {
    disc: &'a Path,
    data: &'a Path,
    hidden: bool,
    options: &'a mut Options,
    page: Page,
    at: usize,
    /// Wo die Einträge zuletzt standen, in Maßen von 1280 × 720.
    places: Vec<[f32; 4]>,
    work: Option<JoinHandle<Step<()>>>,
    window: HWND,
}

impl Start<'_> {
    fn items(&self) -> Vec<Item> {
        match &self.page {
            // (Mit einem brauchbaren Spiel geht es auch ohne neues Abbild weiter.)
            Page::Choose(_) if !setup::needed(self.disc, self.data) => vec![Item::Image, Item::Back],
            Page::Choose(_) => vec![Item::Image, Item::Quit],
            Page::Working => Vec::new(),
            Page::Menu => vec![Item::Play, Item::Settings, Item::Controls, Item::Image, Item::Quit],
            Page::Settings => menu::start_rows().map(Item::Set).chain([Item::Back]).collect(),
            Page::Controls => vec![Item::Back],
        }
    }

    fn go(&mut self, page: Page) {
        // Zurück im Menü steht die Wahl, wo man herkam.
        self.at = match (&page, &self.page) {
            (Page::Menu, Page::Settings) => 1,
            (Page::Menu, Page::Controls) => 2,
            (Page::Menu, Page::Choose(_)) => 3,
            _ => 0,
        };
        self.page = page;
    }

    fn begin(&mut self, image: Option<PathBuf>) -> Step<()> {
        self.work = Some(setup::begin(image.map(setup::Image::At), self.disc, self.data, self.hidden)?);
        self.go(Page::Working);
        Ok(())
    }

    fn choose(&mut self) -> Step<()> {
        match setup::window::choose_image(self.window) {
            Some(image) => self.begin(Some(image)),
            None => Ok(()),
        }
    }

    /// Nimmt sie an und wählt sie; was daraus wurde, steht unter den Einstellungen.
    fn translation(&mut self, archive: &Path) {
        mods::add(archive);
        if let Some(name) = mods::added() {
            (self.options.translation, self.options.language) = (name, 0);
            self.options.save(self.data);
        }
        self.page = Page::Settings;
        self.at = self.items().iter().position(|item| *item == Item::Set(Row::AddTranslation)).unwrap_or(0);
    }

    /// `Some(true)`: spielen, `Some(false)`: beenden.
    fn act(&mut self, item: Item, up: bool) -> Step<Option<bool>> {
        match item {
            Item::Play => return Ok(Some(true)),
            Item::Quit => return Ok(Some(false)),
            Item::Settings => self.go(Page::Settings),
            Item::Controls => self.go(Page::Controls),
            Item::Image if self.page == Page::Menu => self.go(Page::Choose(String::new())),
            Item::Image => self.choose()?,
            Item::Back => self.go(Page::Menu),
            Item::Set(Row::AddTranslation) => {
                if let Some(archive) = setup::window::choose_translation(self.window) {
                    self.translation(&archive);
                }
            }
            Item::Set(row) => {
                row.change(self.options, up);
                self.options.save(self.data);
            }
        }
        Ok(None)
    }

    fn event(&mut self, event: Event, scale: f32) -> Step<Option<bool>> {
        let items = self.items();
        let find = |x: i32, y: i32| {
            let (x, y) = (x as f32 / scale, y as f32 / scale);
            self.places.iter().position(|[left, top, w, h]| x >= *left && x < left + w && y >= *top && y < top + h).filter(|i| *i < items.len()).map(|i| (i, x))
        };
        match event {
            Event::Close => return Ok(Some(false)),
            Event::Moved(x, y) => {
                let here = find(x, y);
                HAND.set(here.is_some());
                if let Some((i, _)) = here {
                    self.at = i;
                }
            }
            Event::Clicked(x, y) => {
                if let Some((i, x)) = find(x, y) {
                    self.at = i;
                    // Links vom Wert kleiner, sonst größer.
                    return self.act(items[i], x >= VALUE_AT);
                }
            }
            _ if items.is_empty() => {}
            Event::Up => self.at = (self.at + items.len() - 1) % items.len(),
            Event::Down => self.at = (self.at + 1) % items.len(),
            Event::Left | Event::Right => {
                if let Item::Set(_) = items[self.at] {
                    return self.act(items[self.at], event == Event::Right);
                }
            }
            Event::Accept => return self.act(items[self.at], true),
            Event::Back if items.contains(&Item::Back) => self.go(Page::Menu),
            Event::Back => {}
        }
        Ok(None)
    }

    fn draw(&mut self, c: &Canvas) {
        c.background();
        let items = self.items();
        self.places.clear();
        match &self.page {
            Page::Settings => self.draw_settings(c, &items),
            Page::Controls => self.draw_controls(c),
            _ => {
                let mut y = theme::TITLE_TOP;
                for line in theme::TITLE {
                    c.text(line, [LEFT - 3.0, y], 700.0, Font::Title, theme::TITLE_SIZE, 0, WHITE);
                    y += theme::TITLE_STEP;
                }
                match &self.page {
                    Page::Choose(why) => {
                        let why = why.clone();
                        self.draw_choose(c, &items, &why);
                    }
                    Page::Working => draw_working(c),
                    _ => self.draw_menu(c, &items),
                }
            }
        }
        c.text(&format!("{} {}", t("Inoffizieller Port", "Unofficial port"), env!("CARGO_PKG_VERSION")), [900.0, 684.0], 352.0, Font::Text, 17.0, 2, WHITE);
    }

    fn draw_menu(&mut self, c: &Canvas, items: &[Item]) {
        let mut y = 252.0;
        for (i, item) in items.iter().enumerate() {
            let label = match item {
                Item::Play => t("Spielen", "Play"),
                Item::Settings => t("Einstellungen", "Settings"),
                Item::Controls => t("Steuerung", "Controls"),
                Item::Image => t("Anderes Abbild wählen", "Choose another image"),
                _ => t("Beenden", "Quit"),
            };
            let (tall, size) = if i == 0 { (70.0, 37.0) } else { (52.0, 28.0) };
            let place = [LEFT - 22.0, y, 340.0, tall];
            if i == self.at {
                c.round(place, 4.0, theme::ACCENT);
            }
            c.text(label, [LEFT, y + (tall - size * 1.2) / 2.0], 600.0, if i == 0 || i == self.at { Font::Strong } else { Font::Text }, size, 0, WHITE);
            self.places.push(place);
            y += tall + if i == 0 { 12.0 } else { 3.0 };
        }
    }

    fn draw_choose(&mut self, c: &Canvas, items: &[Item], why: &str) {
        let mut y = 256.0;
        let text = if why.is_empty() {
            t("Das Spiel selbst ist nicht dabei. Wähle dein eigenes Disc-Abbild (.rvz oder .wia), den Rest macht das Programm.", "The game itself is not included. Choose your own disc image (.rvz or .wia), the program does the rest.")
        } else {
            why
        };
        y += c.text(text, [LEFT, y], 440.0, Font::Text, 23.0, 0, WHITE)[1] + 26.0;
        for (i, item) in items.iter().enumerate() {
            let label = match item {
                Item::Image => t("Disc-Abbild wählen", "Choose disc image"),
                Item::Back => t("Zurück", "Back"),
                _ => t("Beenden", "Quit"),
            };
            let place = [LEFT - 22.0, y, 300.0, if i == 0 { 62.0 } else { 50.0 }];
            if i == self.at {
                c.round(place, 4.0, theme::ACCENT);
            }
            let size = if i == 0 { 28.0 } else { 25.0 };
            c.text(label, [LEFT, y + (place[3] - size * 1.2) / 2.0], 500.0, if i == 0 { Font::Strong } else { Font::Text }, size, 0, WHITE);
            self.places.push(place);
            y += place[3] + 6.0;
            if i == 0 {
                y += c.text(t("Oder zieh die Datei in dieses Fenster.", "Or drag the file onto this window."), [LEFT, y + 6.0], 440.0, Font::Text, 20.0, 0, PALE)[1];
                y += c.text(&format!("{} {} GB {}", t("Dauert einige Minuten und braucht etwa", "Takes some minutes and needs about"), theme::GIGABYTES, t("Platz.", "of space.")), [LEFT, y + 6.0], 440.0, Font::Text, 20.0, 0, PALE)[1] + 20.0;
            }
        }
    }

    fn draw_settings(&mut self, c: &Canvas, items: &[Item]) {
        c.shade(600.0);
        c.text(t("Einstellungen", "Settings"), [LEFT - 2.0, 48.0], 560.0, Font::Title, theme::HEAD_SIZE, 0, WHITE);
        let tall = (450.0 / items.len() as f32).min(46.0);
        let size = (tall * 0.52).min(22.0);
        let mut y = 134.0;
        for (i, item) in items.iter().enumerate() {
            let here = i == self.at;
            if *item == Item::Back {
                y += 12.0;
            }
            let place = [LEFT - 22.0, y, if *item == Item::Back { 200.0 } else { 540.0 }, tall];
            if here {
                c.round([place[0], y + 1.0, place[2], tall - 2.0], 4.0, theme::ACCENT);
            }
            let top = y + (tall - size * 1.2) / 2.0;
            let font = if here { Font::Strong } else { Font::Text };
            if let Item::Set(row) = item {
                c.text(row.label(), [LEFT, top], 400.0, font, size, 0, WHITE);
                c.text(&row.value(self.options), [VALUE_AT - 95.0, top], 190.0, font, size, 1, WHITE);
                for side in [-1.0_f32, 1.0].into_iter().filter(|_| *row != Row::AddTranslation) {
                    let (x, middle, d) = (VALUE_AT + side * 112.0, y + tall / 2.0, tall * 0.15);
                    c.shape(&[[x, middle], [x - side * d * 1.1, middle - d], [x - side * d * 1.1, middle + d]], if here { WHITE } else { 0x80ff_ffff });
                }
            } else {
                c.text(t("Zurück", "Back"), [LEFT, top], 400.0, font, size, 0, WHITE);
            }
            self.places.push(place);
            y += tall;
        }
        if let Some(Item::Set(row)) = items.get(self.at) {
            c.text(row.hint(), [LEFT, 624.0], 520.0, Font::Text, 19.0, 0, PALE);
        }
    }

    fn draw_controls(&mut self, c: &Canvas) {
        c.shade(980.0);
        c.text(t("Steuerung", "Controls"), [LEFT - 2.0, 48.0], 560.0, Font::Title, theme::HEAD_SIZE, 0, WHITE);
        let columns = [LEFT, LEFT + 290.0, LEFT + 610.0];
        c.text(t("Tastatur und Maus", "Keyboard and mouse"), [columns[1], 122.0], 400.0, Font::Strong, 20.0, 0, WHITE);
        c.text("Gamepad", [columns[2], 122.0], 400.0, Font::Strong, 20.0, 0, WHITE);
        let tall = (460.0 / theme::CONTROLS.len() as f32).min(38.0);
        for (i, [what, what_en, keys, keys_en, pad, pad_en]) in theme::CONTROLS.iter().enumerate() {
            let y = 154.0 + tall * i as f32;
            if i % 2 == 0 {
                c.rect([LEFT - 22.0, y, 930.0, tall], 0x16ff_ffff);
            }
            let top = y + (tall - 24.0) / 2.0;
            c.text(t(what, what_en), [columns[0], top], 285.0, Font::Strong, 20.0, 0, WHITE);
            c.text(t(keys, keys_en), [columns[1], top], 315.0, Font::Text, 20.0, 0, WHITE);
            c.text(t(pad, pad_en), [columns[2], top], 310.0, Font::Text, 20.0, 0, WHITE);
        }
        let place = [LEFT - 22.0, 634.0, 200.0, 48.0];
        c.round(place, 4.0, theme::ACCENT);
        c.text(t("Zurück", "Back"), [LEFT, 643.0], 200.0, Font::Strong, 25.0, 0, WHITE);
        self.places.push(place);
    }
}

/// Die Mitte der Werte in den Einstellungen.
const VALUE_AT: f32 = 474.0;

fn draw_working(c: &Canvas) {
    let (done, now) = setup::progress();
    let mut y = 256.0;
    y += c.text(t("Das Spiel wird eingerichtet. Das ist nur beim ersten Start nötig.", "Setting up the game. This is only needed the first time."), [LEFT, y], 440.0, Font::Text, 23.0, 0, WHITE)[1] + 20.0;
    // (Die Grenzen sind die aus `setup.rs`.)
    let step = if done < 100 { 0 } else if done < 150 { 1 } else { 2 };
    for (i, label) in [t("Dateien kopieren", "Copy the files"), t("Spiel übersetzen", "Translate the game"), t("Für deinen PC bauen", "Build it for your PC")].into_iter().enumerate() {
        let here = i == step;
        if i < step {
            c.shape(&[[LEFT, y + 14.0], [LEFT + 3.0, y + 11.0], [LEFT + 8.0, y + 16.0], [LEFT + 18.0, y + 6.0], [LEFT + 21.0, y + 9.0], [LEFT + 8.0, y + 22.0]], WHITE);
        } else {
            c.round([LEFT + 4.0, y + 9.0, 12.0, 12.0], 6.0, if here { WHITE } else { 0x70ff_ffff });
        }
        c.text(label, [LEFT + 36.0, y], 330.0, if here { Font::Strong } else { Font::Text }, 25.0, 0, if i > step { 0xb0ff_ffff } else { WHITE });
        y += 38.0;
    }
    c.text(&format!("{} %", done / 10), [LEFT + 340.0, 256.0 + (y - 256.0) - 38.0 * (3 - step) as f32], 100.0, Font::Strong, 25.0, 2, WHITE);
    c.round([LEFT, y + 10.0, 440.0, 12.0], 6.0, 0x9000_1018);
    c.round([LEFT, y + 10.0, (440.0 * done as f32 / 1000.0).max(12.0), 12.0], 6.0, theme::ACCENT);
    c.text(now, [LEFT, y + 34.0], 440.0, Font::Text, 19.0, 0, PALE);
}

/// Zeigt das Fenster, bis der Spieler spielen will. `Ok(false)`: Er will nicht. `hidden`: ein Testlauf, das Fenster liegt neben dem Bildschirm.
/// `stay`: Auch dann kommt das Menü, statt dass es nach der Einrichtung gleich weitergeht.
pub fn run(image: Option<PathBuf>, disc: &Path, data: &Path, hidden: bool, stay: bool, options: &mut Options) -> Step<bool> {
    setup::window::alone();
    // SAFETY: ein gewöhnliches Fenster, das nur dieser Thread anfasst; alle Texte leben bis nach dem Aufruf.
    unsafe {
        let module = GetModuleHandleW(null());
        let class = wide("WiiPortStart");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(handle), hInstance: module, lpszClassName: class.as_ptr(), hCursor: null_mut(), ..std::mem::zeroed() });
        // In der Größe, die der Spieler für Windows eingestellt hat, aber nie größer als der Platz über der Taskleiste.
        let dpi = GetDpiForSystem();
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
        let mut desk: RECT = std::mem::zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut desk).cast(), 0);
        let (desk_w, desk_h) = ((desk.right - desk.left) as f32, (desk.bottom - desk.top) as f32);
        let scale = (dpi as f32 / 96.0).min(desk_w * 0.94 / WIDTH).min(desk_h * 0.9 / HEIGHT).max(0.4);
        let (width, height) = ((WIDTH * scale).round() as i32, (HEIGHT * scale).round() as i32);
        let mut frame = RECT { left: 0, top: 0, right: width, bottom: height };
        AdjustWindowRectExForDpi(&mut frame, style, 0, 0, dpi);
        let (outer_w, outer_h) = (frame.right - frame.left, frame.bottom - frame.top);
        let (x, y) = (if hidden { -4000 } else { desk.left + (desk_w as i32 - outer_w) / 2 }, desk.top + (desk_h as i32 - outer_h) / 2);
        let canvas = Canvas::new(width, height)?;
        PICTURE.set((canvas.dc, width, height));
        let window = CreateWindowExW(0, class.as_ptr(), wide(theme::NAME).as_ptr(), style, x, y, outer_w, outer_h, null_mut(), null_mut(), module, null());
        if window.is_null() {
            return Err("CreateWindow".into());
        }
        let dark = 1i32;
        DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE as u32, (&raw const dark).cast(), 4);
        DragAcceptFiles(window, 1);
        let page = if setup::needed(disc, data) { Page::Choose(String::new()) } else { Page::Menu };
        let mut start = Start { disc, data, hidden, options, page, at: 0, places: Vec::new(), work: None, window };
        // Ein genanntes Abbild gilt, und zu einem Spiel ohne Code (nach einem Update) braucht es keines.
        if image.is_some() || (setup::needed(disc, data) && setup::has_game(disc)) {
            start.begin(image)?;
        }
        start.draw(&canvas);
        ShowWindow(window, if hidden { SW_SHOWNOACTIVATE } else { SW_SHOW });
        let answer = start.wait(&canvas, stay);
        DestroyWindow(window);
        // (Die Schriften und Bilder gehen mit dem Programm.)
        PICTURE.set((null_mut(), 0, 0));
        let mut message = std::mem::zeroed();
        while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if message.message == WM_QUIT {
                break;
            }
            DispatchMessageW(&message);
        }
        answer
    }
}

impl Start<'_> {
    fn wait(&mut self, canvas: &Canvas, stay: bool) -> Step<bool> {
        let mut pads = wii_input::XInputPads::new();
        // Was beim Öffnen gehalten wird, ist noch keine Wahl.
        let (mut held, mut hold) = ([true; 6], menu::Hold::default());
        let mut shown = (0, "");
        let mut mouse = POINT { x: -1, y: -1 };
        loop {
            // SAFETY: Windows' eigene Nachrichten für das Fenster dieses Threads.
            unsafe {
                MsgWaitForMultipleObjects(0, null(), 0, 15, QS_ALLINPUT);
                let mut message = std::mem::zeroed();
                while PeekMessageW(&mut message, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                if GetForegroundWindow() == self.window {
                    let now = buttons(&mut pads);
                    let four = |held: &[bool; 6]| [held[0], held[1], held[2], held[3]];
                    let again = hold.again(four(&now), four(&held), std::time::Instant::now());
                    let items = self.items();
                    let slides = matches!(items.get(self.at), Some(Item::Set(row)) if row.value(self.options).ends_with('%'));
                    for (event, goes) in [(Event::Up, again[0] && self.at > 0), (Event::Down, again[1] && self.at + 1 < items.len()), (Event::Left, again[2] && slides), (Event::Right, again[3] && slides)] {
                        if goes {
                            put(event);
                        }
                    }
                    for (i, event) in [Event::Up, Event::Down, Event::Left, Event::Right, Event::Accept, Event::Back].into_iter().enumerate() {
                        if now[i] && !held[i] {
                            put(event);
                        }
                    }
                    held = now;
                } else {
                    held = [true; 6];
                }
            }
            let mut changed = false;
            for event in EVENTS.take() {
                // (Windows meldet eine ruhende Maus noch einmal: Sie nimmt den Tasten die Wahl nicht weg.)
                if let Event::Moved(x, y) = event {
                    if (mouse.x, mouse.y) == (x, y) {
                        continue;
                    }
                    mouse = POINT { x, y };
                }
                let before = (self.page.clone(), self.at);
                if let Some(answer) = self.event(event, canvas.scale)? {
                    return Ok(answer);
                }
                changed |= before != (self.page.clone(), self.at) || !matches!(event, Event::Moved(..));
            }
            if let Some(image) = DROPPED.take().filter(|_| self.page != Page::Working) {
                if mods::is_archive(&image) {
                    self.translation(&image);
                } else {
                    self.begin(Some(image))?;
                }
                changed = true;
            }
            if self.work.as_ref().is_some_and(|work| work.is_finished()) && let Some(work) = self.work.take() {
                let done = work.join().unwrap_or_else(|_| Err(t("Die Einrichtung ist abgestürzt, siehe log.txt.", "The setup crashed, see log.txt.").into()));
                match done {
                    Err(why) if self.hidden && !stay => return Err(why),
                    Err(why) => {
                        eprintln!("[error] {why}");
                        self.go(Page::Choose(why));
                    }
                    Ok(()) if self.hidden && !stay => return Ok(true),
                    Ok(()) => self.go(Page::Menu),
                }
                changed = true;
            }
            if self.page == Page::Working && shown != setup::progress() {
                shown = setup::progress();
                changed = true;
            }
            if changed {
                self.draw(canvas);
                // SAFETY: das Fenster dieses Threads.
                unsafe { InvalidateRect(self.window, null(), 0) };
            }
        }
    }
}

/// Hoch, runter, links, rechts, wählen, zurück: auf irgendeinem Gamepad gehalten.
fn buttons(pads: &mut wii_input::XInputPads) -> [bool; 6] {
    use wii_settings::PadButton as B;
    let mut found = Vec::new();
    pads.read(&mut found);
    let mut held = [false; 6];
    for pad in found.iter().map(|c| &c.pad) {
        let [x, y] = pad.stick(true);
        let now = [y > 0.5 || pad.button(B::DPadUp), y < -0.5 || pad.button(B::DPadDown), x < -0.5 || pad.button(B::DPadLeft), x > 0.5 || pad.button(B::DPadRight), pad.button(B::South) || pad.button(B::Start), pad.button(B::East)];
        held.iter_mut().zip(now).for_each(|(held, now)| *held |= now);
    }
    held
}
