//! A page of the VR menu drawn for the phone's screen: few rows, large letters.
//!
//! The phone fills about 10 by 17 degrees of the view in the hand, some 250 by 430 of the
//! headset's own pixels. So a page has [`ROWS`] rows of two lines (the name, and its value under
//! it) and the description below, and no letter is smaller than 15 of those pixels. The rows
//! come from the menu (vrmenu.rs `view`) as its movie takes them; nothing of the menu is written
//! here again.
//!
//! The letters are outlines in `assets/phone_letters.txt` (DejaVu Sans, see its licence beside
//! it), filled here by how much of each pixel they cover.

use alloc::string::String;
use alloc::vec::Vec;

/// The picture's size: the shape of the phone's screen (690 by 1206, PumpDump and phone-kit).
pub const WIDTH: usize = 460;
pub const HEIGHT: usize = 804;
/// Rows of the menu seen at once.
pub const ROWS: usize = 5;

const MARGIN: f32 = 16.0;
const TITLE_H: usize = 74;
const ROW_H: usize = 92;
const TITLE_SIZE: f32 = 32.0;
const COUNTER_SIZE: f32 = 26.0;
pub const LABEL_SIZE: f32 = 36.0;
pub const VALUE_SIZE: f32 = 32.0;
pub const DESC_SIZE: f32 = 28.0;
const DESC_LINE: f32 = 34.0;
pub const DESC_LINES: usize = 6;
/// What a line of text may take.
pub const TEXT_W: f32 = WIDTH as f32 - 2.0 * MARGIN;

type Rgb = [u8; 3];
const BACK: Rgb = [16, 18, 26];
const BAR: Rgb = [44, 24, 62];
const PICKED: Rgb = [255, 122, 168];
const TEXT: Rgb = [240, 240, 246];
const SOFT: Rgb = [176, 180, 200];
const DARK: Rgb = [24, 10, 24];
const ON: Rgb = [110, 226, 150];

// --- Letters ---------------------------------------------------------------------------------------

const LETTERS: &str = include_str!("../assets/phone_letters.txt");
/// Units of the outlines to the letters' size.
const EM: f32 = 256.0;
/// How far the letters' line lies under the top of their size.
const BASE: f32 = 0.80;

struct Letter {
    c: u32,
    advance: f32,
    /// Closed outlines: x, y (up), and whether the point lies on the outline.
    outlines: Vec<Vec<(f32, f32, bool)>>,
}

pub struct Letters(Vec<Letter>);

impl Letters {
    pub fn read() -> Letters {
        let mut all = Vec::new();
        for line in LETTERS.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split('/');
            let mut head = parts.next().unwrap_or("").split_ascii_whitespace();
            let (Some(c), Some(advance)) = (
                head.next().and_then(|w| w.parse().ok()),
                head.next().and_then(|w| w.parse().ok()),
            ) else {
                continue;
            };
            let outlines = parts
                .map(|p| {
                    let (mut points, mut x) = (Vec::new(), None);
                    for w in p.split_ascii_whitespace() {
                        if w == "*" {
                            if let Some((_, _, on)) = points.last_mut() {
                                *on = false;
                            }
                        } else if let Ok(v) = w.parse::<f32>() {
                            match x.take() {
                                None => x = Some(v),
                                Some(x) => points.push((x, v, true)),
                            }
                        }
                    }
                    points
                })
                .collect();
            all.push(Letter {
                c,
                advance,
                outlines,
            });
        }
        Letters(all)
    }

    fn of(&self, c: char) -> Option<&Letter> {
        let c = c as u32;
        self.0
            .binary_search_by_key(&c, |l| l.c)
            .ok()
            .map(|i| &self.0[i])
    }

    /// How wide `text` is at `size` pixels.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        text.chars()
            .filter_map(|c| self.of(c))
            .map(|l| l.advance)
            .sum::<f32>()
            * size
            / EM
    }

    /// Whether there is a letter for each character of `text`.
    #[cfg(test)]
    pub fn has(&self, text: &str) -> bool {
        text.chars().all(|c| self.of(c).is_some())
    }

    /// `text` in lines no wider than `width`, broken at the spaces.
    pub fn lines<'a>(&self, text: &'a str, size: f32, width: f32) -> Vec<&'a str> {
        let (mut out, mut from, mut good) = (Vec::new(), 0, 0);
        let ends = text
            .char_indices()
            .filter(|(_, c)| *c == ' ')
            .map(|(i, _)| i)
            .chain([text.len()]);
        for end in ends {
            if good > from && self.width(&text[from..end], size) > width {
                out.push(text[from..good].trim_end());
                from = good + 1;
            }
            good = end;
        }
        if from < text.len() {
            out.push(&text[from..]);
        }
        out
    }
}

/// How much of each pixel a shape covers, added up from its edges (the way font-rs does it: each
/// edge adds what it takes away from the pixels to its right).
struct Cover {
    w: usize,
    h: usize,
    a: Vec<f32>,
}

impl Cover {
    fn add(&mut self, y: usize, x: i32, v: f32) {
        if x >= 0 && (x as usize) < self.w {
            if let Some(c) = self.a.get_mut(y * self.w + x as usize) {
                *c += v;
            }
        }
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        if a.1 == b.1 {
            return;
        }
        let (dir, p, q) = if a.1 < b.1 { (1.0, a, b) } else { (-1.0, b, a) };
        let slope = (q.0 - p.0) / (q.1 - p.1);
        let mut x = if p.1 < 0.0 { p.0 - p.1 * slope } else { p.0 };
        let last = (libm::ceilf(q.1).max(0.0) as usize).min(self.h);
        for y in p.1.max(0.0) as usize..last {
            let dy = q.1.min((y + 1) as f32) - p.1.max(y as f32);
            let next = x + slope * dy;
            let d = dy * dir;
            let (x0, x1) = if x < next { (x, next) } else { (next, x) };
            let (f0, c1) = (libm::floorf(x0), libm::ceilf(x1));
            let (i0, i1) = (f0 as i32, c1 as i32);
            if i1 <= i0 + 1 {
                let mid = 0.5 * (x + next) - f0;
                self.add(y, i0, d - d * mid);
                self.add(y, i0 + 1, d * mid);
            } else {
                let s = 1.0 / (x1 - x0);
                let r0 = x0 - f0;
                let first = 0.5 * s * (1.0 - r0) * (1.0 - r0);
                let r1 = x1 - c1 + 1.0;
                let end = 0.5 * s * r1 * r1;
                self.add(y, i0, d * first);
                if i1 == i0 + 2 {
                    self.add(y, i0 + 1, d * (1.0 - first - end));
                } else {
                    let second = s * (1.5 - r0);
                    self.add(y, i0 + 1, d * (second - first));
                    for xi in i0 + 2..i1 - 1 {
                        self.add(y, xi, d * s);
                    }
                    let most = second + (i1 - i0 - 3) as f32 * s;
                    self.add(y, i1 - 1, d * (1.0 - most - end));
                }
                self.add(y, i1, d * end);
            }
            x = next;
        }
    }

    fn curve(&mut self, a: (f32, f32), c: (f32, f32), b: (f32, f32)) {
        const STEPS: usize = 5;
        let mut from = a;
        for i in 1..=STEPS {
            let t = i as f32 / STEPS as f32;
            let u = 1.0 - t;
            let on = |a: f32, c: f32, b: f32| u * u * a + 2.0 * u * t * c + t * t * b;
            let to = (on(a.0, c.0, b.0), on(a.1, c.1, b.1));
            self.line(from, to);
            from = to;
        }
    }
}

// --- The picture -----------------------------------------------------------------------------------

/// A picture of our own, RGBA, rows from the top.
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: usize, h: usize, c: Rgb) -> Canvas {
        let mut px = Vec::with_capacity(w * h * 4);
        for _ in 0..w * h {
            px.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
        Canvas { w, h, px }
    }

    fn mix(&mut self, x: i32, y: i32, c: Rgb, how: f32) {
        if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h || how <= 0.002 {
            return;
        }
        let at = (y as usize * self.w + x as usize) * 4;
        if let Some(p) = self.px.get_mut(at..at + 3) {
            let k = (how.min(1.0) * 256.0) as i32;
            for (p, c) in p.iter_mut().zip(c) {
                *p = (i32::from(*p) + (((i32::from(c) - i32::from(*p)) * k) >> 8)) as u8;
            }
        }
    }

    /// A box with round corners of `r` pixels.
    pub fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
        let (mx, my) = (x + w / 2.0, y + h / 2.0);
        for py in libm::floorf(y) as i32..libm::ceilf(y + h) as i32 {
            for px in libm::floorf(x) as i32..libm::ceilf(x + w) as i32 {
                // How far the pixel's middle is outside of the box with its corners cut round.
                let dx = (libm::fabsf(px as f32 + 0.5 - mx) - w / 2.0 + r).max(0.0);
                let dy = (libm::fabsf(py as f32 + 0.5 - my) - h / 2.0 + r).max(0.0);
                let out = libm::sqrtf(dx * dx + dy * dy) - r;
                self.mix(px, py, c, (0.5 - out).clamp(0.0, 1.0));
            }
        }
    }

    /// `text` with its top at `y`; where it ends.
    pub fn text(&mut self, l: &Letters, text: &str, x: f32, y: f32, size: f32, c: Rgb) -> f32 {
        let (k, mut pen) = (size / EM, x);
        for letter in text.chars().filter_map(|c| l.of(c)) {
            self.letter(letter, pen, y + BASE * size, k, c);
            pen += letter.advance * k;
        }
        pen
    }

    fn letter(&mut self, l: &Letter, pen: f32, base: f32, k: f32, c: Rgb) {
        let all = || l.outlines.iter().flatten();
        let far = |f: fn(f32, f32) -> f32, v: fn(&(f32, f32, bool)) -> f32| {
            all().map(v).reduce(f).map(|v| v * k)
        };
        let (Some(x0), Some(x1), Some(y0), Some(y1)) = (
            far(f32::min, |p| p.0),
            far(f32::max, |p| p.0),
            far(f32::min, |p| p.1),
            far(f32::max, |p| p.1),
        ) else {
            return;
        };
        let (left, top) = (libm::floorf(pen + x0), libm::floorf(base - y1));
        let w = (libm::ceilf(pen + x1) - left) as usize + 2;
        let h = (libm::ceilf(base - y0) - top) as usize + 1;
        // (A size of text is never near this: a guard against a broken outline.)
        if w > 400 || h > 400 {
            return;
        }
        let mut a = Cover {
            w,
            h,
            a: alloc::vec![0.0; w * h],
        };
        for o in &l.outlines {
            let at = |i: usize| {
                let (x, y, on) = o[i % o.len()];
                ((pen + x * k - left, base - y * k - top), on)
            };
            let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let Some(start) = o.iter().position(|p| p.2) else {
                continue;
            };
            let (mut from, mut pull) = (at(start).0, None);
            for i in start + 1..=start + o.len() {
                let (p, on) = at(i);
                match (pull, on) {
                    (None, true) => {
                        a.line(from, p);
                        from = p;
                    }
                    (Some(q), true) => {
                        a.curve(from, q, p);
                        (from, pull) = (p, None);
                    }
                    (None, false) => pull = Some(p),
                    (Some(q), false) => {
                        let m = mid(q, p);
                        a.curve(from, q, m);
                        (from, pull) = (m, Some(p));
                    }
                }
            }
        }
        for y in 0..h {
            let mut sum = 0.0;
            for x in 0..w {
                sum += a.a[y * w + x];
                self.mix(
                    left as i32 + x as i32,
                    top as i32 + y as i32,
                    c,
                    libm::fabsf(sum),
                );
            }
        }
    }

    /// `text`, smaller if it would be wider than `width`.
    #[allow(clippy::too_many_arguments)]
    fn fit(&mut self, l: &Letters, text: &str, x: f32, y: f32, size: f32, width: f32, c: Rgb) {
        let w = l.width(text, size);
        let s = if w > width { size * width / w } else { size };
        self.text(l, text, x, y + (size - s) * BASE, s, c);
    }
}

// --- The page --------------------------------------------------------------------------------------

/// What a page shows, as the menu gives it to its movie.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub title: String,
    pub counter: String,
    /// The rows seen: `kind \t label \t detail`, one on a line (vrmenu.rs `encode_row`).
    pub rows: String,
    /// Which of them is picked.
    pub picked: usize,
    pub about: String,
    /// The first row seen and how many there are.
    pub top: usize,
    pub count: usize,
}

/// A row's value and whether it is a switch.
fn value_of<'a>(kind: &str, detail: &'a str) -> (&'a str, Option<bool>) {
    match kind {
        "1" => ("On", Some(true)),
        "0" => ("Off", Some(false)),
        _ => (detail.trim(), None),
    }
}

pub fn draw(l: &Letters, p: &Page) -> Canvas {
    let mut c = Canvas::new(WIDTH, HEIGHT, BACK);
    let wide = WIDTH as f32;
    c.fill(0.0, 0.0, wide, TITLE_H as f32, 0.0, BAR);
    let counter = l.width(&p.counter, COUNTER_SIZE);
    let (x, y) = (wide - MARGIN - counter, 24.0);
    c.text(l, &p.counter, x, y, COUNTER_SIZE, SOFT);
    let room = TEXT_W - counter - 12.0;
    c.fit(l, &p.title, MARGIN, 18.0, TITLE_SIZE, room, TEXT);

    let list = ROWS * ROW_H;
    for (i, row) in p.rows.lines().take(ROWS).enumerate() {
        let mut f = row.splitn(3, '\t');
        let (kind, label, detail) = (
            f.next().unwrap_or(""),
            f.next().unwrap_or(""),
            f.next().unwrap_or(""),
        );
        let (value, switch) = value_of(kind, detail);
        let y = (TITLE_H + i * ROW_H) as f32;
        let picked = i == p.picked;
        if picked {
            c.fill(6.0, y + 4.0, wide - 20.0, ROW_H as f32 - 8.0, 14.0, PICKED);
        }
        let (name, soft) = if picked { (DARK, DARK) } else { (TEXT, SOFT) };
        let page = kind == "s";
        let under = !value.is_empty();
        let top = y + if under { 9.0 } else { 26.0 };
        let room = TEXT_W - if page { 24.0 } else { 0.0 };
        c.fit(l, label, MARGIN, top, LABEL_SIZE, room, name);
        if page {
            let x = wide - MARGIN - 24.0;
            c.text(l, "\u{203A}", x, top, LABEL_SIZE, soft);
        }
        if under {
            // (On, or a test that is not at its normal value, A.)
            let on = switch.unwrap_or(value.starts_with("B:") || value.starts_with("C:"));
            let color = match on {
                true if !picked => ON,
                _ => soft,
            };
            let mut x = MARGIN;
            if let Some(on) = switch {
                // A switch: its knob to the right is on.
                c.fill(x, y + 55.0, 46.0, 26.0, 13.0, color);
                let back = if picked { PICKED } else { BACK };
                let knob = if on { x + 23.0 } else { x + 3.0 };
                c.fill(knob, y + 58.0, 20.0, 20.0, 10.0, back);
                x += 58.0;
            }
            let room = wide - MARGIN - x;
            c.fit(l, value, x, y + 50.0, VALUE_SIZE, room, color);
        }
    }
    // Where the rows seen are among all.
    if p.count > ROWS {
        let part = |n: usize| (n * list) as f32 / p.count as f32;
        let y = TITLE_H as f32 + 4.0;
        c.fill(wide - 9.0, y, 5.0, list as f32 - 8.0, 2.5, BAR);
        let (from, long) = (part(p.top), part(ROWS) - 8.0);
        c.fill(wide - 9.0, y + from, 5.0, long, 2.5, PICKED);
    }

    let y = (TITLE_H + list + 12) as f32;
    c.fill(MARGIN, y, TEXT_W, 2.0, 1.0, BAR);
    let lines = l.lines(&p.about, DESC_SIZE, TEXT_W);
    for (i, line) in lines.into_iter().take(DESC_LINES).enumerate() {
        let y = y + 14.0 + i as f32 * DESC_LINE;
        c.text(l, line, MARGIN, y, DESC_SIZE, TEXT);
    }
    c
}

/// An icon on the home screen: how large, and "VR" with a word under it, if it has one.
pub const ICON: usize = 128;

pub fn icon(l: &Letters, word: &str) -> Canvas {
    let mut c = Canvas::new(ICON, ICON, BAR);
    let side = ICON as f32;
    for y in 0..ICON {
        // From the bar's violet to the pink of the picked row.
        let k = y as f32 / side;
        let at = |i: usize| (f32::from(BAR[i]) * (1.0 - k) + f32::from(PICKED[i]) * k) as u8;
        let color = [at(0), at(1), at(2)];
        for x in 0..ICON {
            c.mix(x as i32, y as i32, color, 1.0);
        }
    }
    let mut line = |text: &str, y: f32, size: f32| {
        let x = (side - l.width(text, size)) / 2.0;
        c.text(l, text, x, y, size, TEXT);
    };
    if word.is_empty() {
        line("VR", 28.0, 66.0);
    } else {
        line("VR", 10.0, 54.0);
        line(word, 68.0, 36.0);
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lit(c: &Canvas) -> usize {
        c.px.chunks(4).filter(|p| p[..3] != BACK).count()
    }

    #[test]
    fn letters_are_read_and_filled() {
        let l = Letters::read();
        assert!(l.has("Aa0 \u{2039}\u{203A}\u{2026}\u{00B0}"));
        assert!(!l.has("\u{4E00}"));
        assert!(l.width("WW", 36.0) > l.width("ii", 36.0) * 2.0);
        // A full stop is a box: as much is filled as it is large.
        let mut c = Canvas::new(40, 60, [0; 3]);
        let end = c.text(&l, "-", 4.3, 2.0, 40.0, [255; 3]);
        assert!(end > 10.0);
        let sum: f32 = c.px.chunks(4).map(|p| f32::from(p[0]) / 255.0).sum();
        let o = &l.of('-').unwrap().outlines[0];
        let side = |v: fn(&(f32, f32, bool)) -> f32| {
            let all = || o.iter().map(v);
            (all().reduce(f32::max).unwrap() - all().reduce(f32::min).unwrap()) * 40.0 / EM
        };
        let want = side(|p| p.0) * side(|p| p.1);
        assert!((sum - want).abs() < 0.06 * want, "{sum} {want}");
        // A hole is a hole, whatever way round the outlines go.
        let mut c = Canvas::new(60, 60, [0; 3]);
        c.text(&l, "O", 4.0, 4.0, 48.0, [255; 3]);
        let w = l.width("O", 48.0);
        let at = |x: f32| c.px[((4.0 + 0.45 * 48.0) as usize * 60 + x as usize) * 4];
        assert_eq!(at(4.0 + w / 2.0), 0);
        assert!(at(4.0 + w * 0.2) > 200);
    }

    #[test]
    fn text_is_broken_at_spaces() {
        let l = Letters::read();
        let t = "How high your eyes sit in the car, in metres";
        let lines = l.lines(t, 28.0, 200.0);
        assert!(lines.len() > 2);
        assert!(lines.iter().all(|x| l.width(x, 28.0) <= 200.0));
        assert_eq!(lines.join(" "), t);
        assert!(l.lines("", 28.0, 200.0).is_empty());
        // A word that is wider than the line is a line of its own.
        let w = "incomprehensibilities";
        assert_eq!(l.lines(w, 28.0, 50.0), [w]);
    }

    #[test]
    fn a_page_is_drawn_and_nothing_goes_outside() {
        let l = Letters::read();
        let empty = draw(&l, &Page::default());
        assert_eq!(empty.px.len(), WIDTH * HEIGHT * 4);
        let p = Page {
            title: "A title that is far too long for its place on the phone".into(),
            counter: "12/14".into(),
            rows: "1\tOn or off\t\na\tA number\t\u{2039} 1.00 m \u{203A}\ns\tA page\t\na\t\u{4E00}\t\nx"
                .into(),
            picked: 1,
            about: "word ".repeat(200),
            top: 9,
            count: 14,
        };
        let c = draw(&l, &p);
        assert!(lit(&c) > lit(&empty) + 10_000);
        assert!(c.px.chunks(4).all(|p| p[3] == 255));
        // Nonsense draws something too.
        draw(
            &l,
            &Page {
                picked: 99,
                top: 99,
                count: 7,
                rows: "\n\n\t\t\t\n".into(),
                ..Page::default()
            },
        );
    }

    #[test]
    fn the_icon_says_vr() {
        let l = Letters::read();
        let (menu, tests) = (icon(&l, ""), icon(&l, "Tests"));
        assert!(menu.px != tests.px);
        for c in [menu, tests] {
            assert_eq!(c.px.len(), ICON * ICON * 4);
            assert!(c.px.chunks(4).filter(|p| p[..3] == TEXT).count() > 400);
        }
        assert!(l.width("Tests", 36.0) < ICON as f32 - 8.0);
    }
}
