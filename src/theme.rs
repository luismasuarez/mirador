//! Color palette and quantization.

use ratatui::style::Color;

#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: Color,
    pub panel: Color,
    pub line: Color,
    pub text: Color,
    pub muted: Color,
    pub dim: Color,
    pub accent: Color,
    pub accent_bg: Color,
    pub add: Color,
    pub warn: Color,
    pub del: Color,
    pub code: CodeColors,
}

#[derive(Clone, Copy)]
pub struct CodeColors {
    pub plain: Color,
    pub kw: Color,
    pub fun: Color,
    pub ty: Color,
    pub comment: Color,
}

impl Theme {
    pub fn for_mode(dark: bool, truecolor: bool, no_color: bool) -> Self {
        let raw = if dark { Self::dark_raw() } else { Self::light_raw() };
        if no_color {
            return Self::monochrome(raw);
        }
        if truecolor {
            raw
        } else {
            raw.quantized()
        }
    }

    fn dark_raw() -> Self {
        Self {
            bg: rgb(0x0b, 0x0d, 0x10),
            panel: rgb(0x0f, 0x12, 0x16),
            line: rgb(0x1d, 0x22, 0x2a),
            text: rgb(0xe8, 0xea, 0xf0),
            muted: rgb(0x8d, 0x95, 0xa5),
            dim: rgb(0x5c, 0x64, 0x74),
            accent: rgb(0x8b, 0x9d, 0xff),
            accent_bg: rgb(0x17, 0x1d, 0x2b),
            add: rgb(0x4a, 0xde, 0x80),
            warn: rgb(0xf0, 0xb3, 0x54),
            del: rgb(0xf0, 0x70, 0x70),
            code: CodeColors {
                plain: rgb(0xd6, 0xdb, 0xe6),
                kw: rgb(0xc7, 0x92, 0xea),
                fun: rgb(0x82, 0xaa, 0xff),
                ty: rgb(0xff, 0xcb, 0x6b),
                comment: rgb(0x54, 0x5c, 0x6b),
            },
        }
    }

    fn light_raw() -> Self {
        Self {
            bg: rgb(0xfa, 0xfa, 0xf8),
            panel: rgb(0xf2, 0xf2, 0xef),
            line: rgb(0xdd, 0xdd, 0xd7),
            text: rgb(0x1a, 0x1c, 0x22),
            muted: rgb(0x5f, 0x66, 0x74),
            dim: rgb(0x93, 0x99, 0xa5),
            accent: rgb(0x44, 0x55, 0xd8),
            accent_bg: rgb(0xe8, 0xea, 0xfd),
            add: rgb(0x1a, 0x7f, 0x3c),
            warn: rgb(0x9a, 0x63, 0x00),
            del: rgb(0xb3, 0x26, 0x1e),
            code: CodeColors {
                plain: rgb(0x2b, 0x2f, 0x38),
                kw: rgb(0x7c, 0x3a, 0xed),
                fun: rgb(0x1d, 0x4e, 0xd8),
                ty: rgb(0x9a, 0x67, 0x00),
                comment: rgb(0x8a, 0x91, 0x9e),
            },
        }
    }

    fn quantized(mut self) -> Self {
        self.bg = indexed(self.bg);
        self.panel = indexed(self.panel);
        self.line = indexed(self.line);
        self.text = indexed(self.text);
        self.muted = indexed(self.muted);
        self.dim = indexed(self.dim);
        self.accent = indexed(self.accent);
        self.accent_bg = indexed(self.accent_bg);
        self.add = indexed(self.add);
        self.warn = indexed(self.warn);
        self.del = indexed(self.del);
        self.code = CodeColors {
            plain: indexed(self.code.plain),
            kw: indexed(self.code.kw),
            fun: indexed(self.code.fun),
            ty: indexed(self.code.ty),
            comment: indexed(self.code.comment),
        };
        self
    }

    fn monochrome(mut self) -> Self {
        let _g = |c: Color| -> Color {
            let Color::Rgb(r, g, b) = c else { return c };
            let y = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) as u8;
            Color::Indexed(if y > 128 { 15 } else { 8 })
        };
        self.bg = Color::Reset;
        self.panel = Color::Reset;
        self.line = Color::Indexed(8);
        self.text = Color::Indexed(15);
        self.muted = Color::Indexed(7);
        self.dim = Color::Indexed(8);
        self.accent = Color::Indexed(15);
        self.accent_bg = Color::Indexed(8);
        self.add = Color::Indexed(15);
        self.warn = Color::Indexed(15);
        self.del = Color::Indexed(15);
        self.code = CodeColors {
            plain: Color::Indexed(15),
            kw: Color::Indexed(15),
            fun: Color::Indexed(15),
            ty: Color::Indexed(15),
            comment: Color::Indexed(8),
        };
        self
    }
}

fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::Rgb(r, g, b)
}

fn indexed(c: Color) -> Color {
    let Color::Rgb(r, g, b) = c else { return c };
    // cube + grayscale ramp
    let q = |v: u8| -> usize { ((v as f32 / 255.0) * 5.0).round() as usize };
    let cube_idx = 16 + 36 * q(r) + 6 * q(g) + q(b);
    // grayscale ramp candidate
    let gray = (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) as u8;
    let gray_idx = if gray < 8 { 16 } else if gray > 248 { 231 } else { (gray as usize - 8) / 10 + 232 };
    // pick whichever is closer in RGB
    let (cr, cg, cb) = (q(r) * 51, q(g) * 51, q(b) * 51);
    let cube_err = (cr as i32 - r as i32).pow(2)
        + (cg as i32 - g as i32).pow(2)
        + (cb as i32 - b as i32).pow(2);
    // grayscale value approx
    let gv = (gray_idx - 232) * 10 + 8;
    let gray_err = 3 * (gv as i32 - gray as i32).pow(2);
    if gray_err < cube_err {
        Color::Indexed(gray_idx as u8)
    } else {
        Color::Indexed(cube_idx as u8)
    }
}
