use super::*;

// Bitmap rows for 0–9, colon, percent and a decimal mark. The narrower alphabet keeps a full
// time or a long line count legible even when only five rows are available.
const REGULAR: [[u8; 7]; 13] = [
    [14, 17, 17, 17, 17, 17, 14],
    [4, 12, 4, 4, 4, 4, 14],
    [14, 17, 1, 2, 4, 8, 31],
    [30, 1, 1, 14, 1, 1, 30],
    [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 16, 30, 1, 1, 30],
    [14, 16, 16, 30, 17, 17, 14],
    [31, 1, 2, 4, 8, 8, 8],
    [14, 17, 17, 14, 17, 17, 14],
    [14, 17, 17, 15, 1, 1, 14],
    [0, 0, 4, 0, 4, 0, 0],
    [25, 25, 2, 4, 8, 19, 19],
    [0, 0, 0, 0, 0, 12, 12],
];

const COMPACT: [[u8; 5]; 13] = [
    [7, 5, 5, 5, 7],
    [2, 6, 2, 2, 7],
    [7, 1, 7, 4, 7],
    [7, 1, 7, 1, 7],
    [5, 5, 7, 1, 1],
    [7, 4, 7, 1, 7],
    [7, 4, 7, 5, 7],
    [7, 1, 2, 2, 2],
    [7, 5, 7, 5, 7],
    [7, 5, 7, 1, 7],
    [0, 2, 0, 2, 0],
    [5, 1, 2, 4, 5],
    [0, 0, 0, 0, 2],
];

const COMPACT_ROWS: u16 = 5;
const REGULAR_ROWS: u16 = 7;
const DOUBLE_ROWS: u16 = 14;

pub(super) struct Digits<'a> {
    value: &'a str,
    pub height: u16,
    scale: usize,
}

impl<'a> Digits<'a> {
    pub fn fit(value: &'a str, width: u16, available_rows: u16) -> Self {
        // Each glyph is followed by a blank column, except the last.
        let regular_width = value.len() * 6 - 1;
        let compact_width = value.len() * 4 - 1;
        let scale = usize::from(width) / regular_width;

        let (height, scale) = match (available_rows, scale) {
            (21.., 3..) => (DOUBLE_ROWS, scale.min(4)),
            (REGULAR_ROWS.., 1..) => (REGULAR_ROWS, scale.min(2)),
            _ => (COMPACT_ROWS, (usize::from(width) / compact_width).min(2)),
        };

        Self {
            value,
            height,
            scale,
        }
    }

    pub fn draw(&self, frame: &mut Frame, area: Rect, color: Color, elapsed_ms: u128) {
        let line = |row| Rect::new(area.x, area.y + row, area.width, 1);
        if self.scale == 0 {
            let whole = self.value.bytes().all(|symbol| symbol.is_ascii_digit());
            let value = if whole {
                number(self.value)
            } else {
                self.value.to_owned()
            };
            let text = Line::from(value).centered().fg(color).bold();
            frame.render_widget(text, line(self.height / 2));
            return;
        }

        let glyph_width = if self.height == COMPACT_ROWS { 3 } else { 5 };
        let columns = self.value.len() * (glyph_width + 1) - 1;
        let revealed = (columns as u128 * elapsed_ms / REVEAL_MS) as usize;

        for row in 0..self.height {
            let pixels = self.render_row(row, glyph_width, revealed);
            frame.render_widget(Line::from(pixels).centered().fg(color), line(row));
        }
    }

    fn render_row(&self, row: u16, width: usize, revealed: usize) -> String {
        let mut pixels = String::new();
        for (index, symbol) in self.value.bytes().enumerate() {
            if index > 0 {
                pixels.extend(std::iter::repeat_n(' ', self.scale));
            }

            let bits = self.bitmap_row(symbol, row);
            let start = index * (width + 1);
            for column in 0..width {
                let lit = bits & (1 << (width - column - 1)) != 0;
                let pixel = match (lit, start + column < revealed) {
                    (false, _) => ' ',
                    (true, true) => '█',
                    (true, false) => '░',
                };

                pixels.extend(std::iter::repeat_n(pixel, self.scale));
            }
        }
        pixels
    }

    fn bitmap_row(&self, symbol: u8, row: u16) -> u8 {
        let digit = match symbol {
            b':' => 10,
            b'%' => 11,
            b'.' | b',' => 12,
            _ => usize::from(symbol - b'0'),
        };

        match self.height {
            COMPACT_ROWS => COMPACT[digit][usize::from(row)],
            DOUBLE_ROWS => REGULAR[digit][usize::from(row / 2)],
            _ => REGULAR[digit][usize::from(row)],
        }
    }
}
