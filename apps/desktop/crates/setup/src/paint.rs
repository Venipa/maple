//! The window as pixels `0x00RRGGBB`: GDI has no smooth curves and no glow. Measures in pixels at 96 dpi, as the windows of
//! the setup (crates/views/src/setup) have them, so that the next one stands where this one did.

include!(concat!(env!("OUT_DIR"), "/mark.rs"));

/// The distance of everything from the edges of the window.
pub const MARGIN: f32 = 24.0;
/// The bar and the half circles at its ends.
const BAR: f32 = 4.0;
/// How far a glow reaches.
const GLOW: f32 = 230.0;
/// The corners of a button.
const CORNER: f32 = 10.0;
/// The five petals and the middle of a leaf in a square of 100: middle, half width and height, angle in degrees.
const LEAF: [[f32; 5]; 6] = [
    [50.0, 52.0, 20.0, 20.0, 0.0],
    [50.0, 30.0, 12.0, 20.0, 0.0],
    [70.7, 44.5, 11.0, 18.0, 70.0],
    [29.3, 44.5, 11.0, 18.0, -70.0],
    [66.0, 66.0, 9.0, 14.0, 130.0],
    [34.0, 66.0, 9.0, 14.0, -130.0],
];
/// The leaves of the window: where the square starts as a part of the window, its side, its angle and how much is seen.
const LEAVES: [[f32; 5]; 2] = [
    [0.66, -0.12, 48.0, 25.0, 0.22],
    [0.94, 0.36, 34.0, -35.0, 0.18],
];

/// One of the two windows and the side of the logo in it.
pub struct Size {
    pub width: f32,
    pub height: f32,
    pub mark: f32,
}

/// The window with the bar.
pub const PROGRESS: Size = Size {
    width: 440.0,
    height: 220.0,
    mark: 62.0,
};
/// The one that says what went wrong.
pub const TROUBLE: Size = Size {
    width: 400.0,
    height: 168.0,
    mark: 48.0,
};

/// Everything the window is painted with, colours as `0xRRGGBB`, with how much of one is seen where it is not all.
#[derive(Clone, Copy)]
pub struct Colours {
    /// Above and below.
    pub ground: [u32; 2],
    /// At the upper left and at the lower right.
    pub glows: [(u32, f32); 2],
    pub leaf: Option<u32>,
    pub mark: [u32; 2],
    pub title: u32,
    pub text: u32,
    pub detail: u32,
    /// The part of the bar that is not done.
    pub track: u32,
    /// The bar and the main button.
    pub accent: u32,
    pub on_accent: u32,
    /// The other button.
    pub outline: (u32, f32),
    pub fill: (u32, f32),
}

pub const DARK: Colours = Colours {
    ground: [0x221719, 0x140d0f],
    glows: [(0xff8a65, 0.129), (0xe2483f, 0.094)],
    leaf: Some(0xff8a65),
    mark: MARK_COLOURS,
    title: 0xfbefe9,
    text: 0xf5e9e4,
    detail: 0xb9a19a,
    track: 0x3a2c2c,
    accent: 0xff8a65,
    on_accent: 0x221719,
    outline: (0xff8a65, 0.278),
    fill: (0xffffff, 0.031),
};

pub const LIGHT: Colours = Colours {
    ground: [0xfff8f2, 0xffeadc],
    glows: [(0xffb38a, 0.271), (0xff8a65, 0.149)],
    leaf: Some(0xff8a65),
    mark: MARK_COLOURS,
    title: 0x2b1b1d,
    text: 0x5a2d26,
    detail: 0x8a6a62,
    track: 0xf1d9cc,
    accent: 0xff8a65,
    on_accent: 0x2b1b1d,
    outline: (0xf0c9b8, 1.0),
    fill: (0xffffff, 0.6),
};

fn channels(colour: u32) -> [f32; 3] {
    [16, 8, 0].map(|shift| (colour >> shift & 255) as f32)
}

/// `part` of 1 of `colour` over `under`.
fn over(under: [f32; 3], colour: u32, part: f32) -> [f32; 3] {
    let colour = channels(colour);
    std::array::from_fn(|n| under[n] + (colour[n] - under[n]) * part)
}

fn packed(colour: [f32; 3]) -> u32 {
    colour.iter().fold(0, |all, c| all << 8 | c.round() as u32)
}

/// A rectangle, left, top, width and height, with round corners.
fn rounded([x, y, w, h]: [f32; 4], corner: f32) -> impl Fn(f32, f32) -> bool {
    let corner = corner.min(w / 2.0).min(h / 2.0);
    move |u, v| {
        let dx = (x + corner - u).max(u - (x + w - corner)).max(0.0);
        let dy = (y + corner - v).max(v - (y + h - corner)).max(0.0);
        dx * dx + dy * dy <= corner * corner
    }
}

/// A window in the making. `scale`: 1 at 96 dpi.
pub struct Canvas {
    pub pixels: Vec<u32>,
    pub width: i32,
    pub height: i32,
    scale: f32,
}

impl Canvas {
    /// What every window has: the ground with its glows, the leaves, the logo and the cross to close it.
    pub fn new(size: &Size, width: i32, height: i32, scale: f32, c: &Colours) -> Canvas {
        let mut canvas = Canvas {
            pixels: vec![0; (width * height) as usize],
            width,
            height,
            scale,
        };
        canvas.ground(size, c);
        if let Some(colour) = c.leaf {
            for leaf in LEAVES {
                canvas.leaf(size, leaf, colour);
            }
        }
        canvas.mark(size, c);
        canvas.cross(size, c);
        canvas
    }

    fn ground(&mut self, size: &Size, c: &Colours) {
        let middles = [
            [size.width * 0.18, size.height * 0.20],
            [size.width * 0.85, size.height * 0.85],
        ];
        for y in 0..self.height {
            let v = (y as f32 + 0.5) / self.scale;
            let plain = over(channels(c.ground[0]), c.ground[1], v / size.height);
            for x in 0..self.width {
                let u = (x as f32 + 0.5) / self.scale;
                // The first one lies on top.
                let colour = [1, 0].into_iter().fold(plain, |under, n| {
                    let ([mx, my], (colour, most)) = (middles[n], c.glows[n]);
                    let near = (1.0 - (u - mx).hypot(v - my) / GLOW).max(0.0);
                    over(under, colour, most * near)
                });
                self.pixels[(y * self.width + x) as usize] = packed(colour);
            }
        }
    }

    /// Paints what is `inside` the area, left, top, width and height, with smooth edges.
    fn cover(
        &mut self,
        [x, y, w, h]: [f32; 4],
        (colour, part): (u32, f32),
        inside: impl Fn(f32, f32) -> bool,
    ) {
        let scale = self.scale;
        let pixels_of = |from: f32, length: f32, most: i32| {
            let end = ((from + length) * scale).ceil() as i32;
            ((from * scale).floor() as i32).clamp(0, most)..end.clamp(0, most)
        };
        let at = |pixel: i32, sample: i32| (pixel as f32 + (sample as f32 + 0.5) / 4.0) / scale;
        for py in pixels_of(y, h, self.height) {
            for px in pixels_of(x, w, self.width) {
                let hits = (0..16)
                    .filter(|sample| inside(at(px, sample % 4), at(py, sample / 4)))
                    .count();
                let pixel = &mut self.pixels[(py * self.width + px) as usize];
                *pixel = packed(over(channels(*pixel), colour, part * hits as f32 / 16.0));
            }
        }
    }

    fn leaf(&mut self, size: &Size, [left, top, side, angle, part]: [f32; 5], colour: u32) {
        let (left, top) = (left * size.width, top * size.height);
        let (sin, cos) = angle.to_radians().sin_cos();
        let petals = LEAF.map(|[x, y, w, h, angle]| {
            let (sin, cos) = angle.to_radians().sin_cos();
            (x, y, w, h, sin, cos)
        });
        let middle = [left + side / 2.0, top + side / 2.0];
        self.cover([left, top, side, side], (colour, part), |u, v| {
            let (du, dv) = (
                (u - middle[0]) * 100.0 / side,
                (v - middle[1]) * 100.0 / side,
            );
            let (u, v) = (du * cos + dv * sin + 50.0, dv * cos - du * sin + 50.0);
            petals.iter().any(|&(x, y, w, h, sin, cos)| {
                let (du, dv) = (u - x, v - y);
                ((du * cos + dv * sin) / w).hypot((dv * cos - du * sin) / h) <= 1.0
            })
        });
    }

    /// Each pixel is the average of what the built-in logo has in its place.
    fn mark(&mut self, size: &Size, c: &Colours) {
        let step = SIDE as f32 / (size.mark * self.scale);
        let start = MARGIN * self.scale;
        let from = start.floor() as i32;
        let to = (start + size.mark * self.scale).ceil() as i32;
        // The pixels of the logo that lie under pixel `n`, each with the length it has there.
        let parts = |n: i32| {
            let begin = ((n as f32 - start) * step).max(0.0);
            let end = ((n as f32 + 1.0 - start) * step).min(SIDE as f32);
            (begin as usize..(end.ceil() as usize).min(SIDE))
                .map(move |at| (at, end.min(at as f32 + 1.0) - begin.max(at as f32)))
        };
        for y in from..to.min(self.height) {
            for x in from..to.min(self.width) {
                let mut covered = [0.0f32; 2];
                for (row, tall) in parts(y) {
                    for (column, wide) in parts(x) {
                        let byte = MARK[row * SIDE + column];
                        covered[usize::from(byte >> 7)] += f32::from(byte & 127) * tall * wide;
                    }
                }
                let pixel = &mut self.pixels[(y * self.width + x) as usize];
                let colour = c.mark.iter().zip(covered).fold(
                    channels(*pixel),
                    |under, (&colour, covered)| {
                        over(under, colour, (covered / (127.0 * step * step)).min(1.0))
                    },
                );
                *pixel = packed(colour);
            }
        }
    }

    fn cross(&mut self, size: &Size, c: &Colours) {
        let [x, y, w, h] = cross(size);
        let (mx, my) = (x + w / 2.0, y + h / 2.0);
        let (arm, half) = (3.5, 0.375);
        let area = [mx - 4.0, my - 4.0, 8.0, 8.0];
        self.cover(area, (c.detail, 1.0), |u, v| {
            let (u, v) = (u - mx, v - my);
            [(u + v) / 2.0, (u - v) / 2.0]
                .into_iter()
                .zip([1.0, -1.0])
                .any(|(along, down)| {
                    let along = along.clamp(-arm, arm);
                    (u - along).hypot(v - along * down) <= half
                })
        });
    }

    /// The bar along the lower edge, `done` from 0 to 1.
    pub fn bar(&mut self, size: &Size, done: f32, c: &Colours) {
        let whole = [
            MARGIN,
            size.height - MARGIN - BAR,
            size.width - 2.0 * MARGIN,
            BAR,
        ];
        self.cover(whole, (c.track, 1.0), rounded(whole, BAR / 2.0));
        let [x, y, w, h] = whole;
        let filled = [x, y, w * done.clamp(0.0, 1.0), h];
        self.cover(filled, (c.accent, 1.0), rounded(filled, BAR / 2.0));
    }

    /// A button at `area`. `focus`: the keyboard is on it.
    pub fn button(&mut self, area: [f32; 4], main: bool, focus: bool, c: &Colours) {
        let ring = |inset: f32, wide: f32| {
            let shrunk = |by: f32| {
                let [x, y, w, h] = area;
                rounded([x + by, y + by, w - 2.0 * by, h - 2.0 * by], CORNER - by)
            };
            let (outer, inner) = (shrunk(inset), shrunk(inset + wide));
            move |u, v| outer(u, v) && !inner(u, v)
        };
        if main {
            self.cover(area, (c.accent, 1.0), rounded(area, CORNER));
        } else {
            self.cover(area, c.fill, rounded(area, CORNER));
            self.cover(area, c.outline, ring(0.0, 1.0));
        }
        if focus {
            let colour = if main { c.on_accent } else { c.accent };
            self.cover(area, (colour, 1.0), ring(3.0, 1.5));
        }
    }
}

/// Where a click closes the window, left, top, width and height.
pub fn cross(size: &Size) -> [f32; 4] {
    [size.width - 36.0, 0.0, 36.0, 29.0]
}
