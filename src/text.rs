use raylib_sys::Color;
use rayui::paint::Painter;
use rayui::platform::fonts::{Fonts, Weight};
use rayui::theme::Theme;
use std::borrow::Cow;

#[derive(Clone, Copy)]
pub enum Face {
    Title,
    Body,
    Bold,
}

impl Face {
    fn weight(self) -> Weight {
        match self {
            Self::Title => Weight::Display,
            Self::Body => Weight::Regular,
            Self::Bold => Weight::Bold,
        }
    }
}

fn single_line(text: &str) -> Cow<'_, str> {
    if text.chars().any(char::is_control) {
        return Cow::Owned(text.chars().map(|ch| if ch.is_control() { '?' } else { ch }).collect());
    }
    Cow::Borrowed(text)
}

pub struct Text {
    painter: Painter,
    units: f32,
}

impl Text {
    pub fn new(labels: &str) -> Self {
        Self { painter: Painter::new(Fonts::new([labels]), Theme::dark()), units: 1.0 }
    }

    pub fn need(&mut self, text: &str) {
        self.painter.fonts.ensure(text);
    }

    pub fn begin_frame(&mut self, scale: f32, origin: (f32, f32)) {
        self.painter.resize();
        self.units = scale / self.painter.scale;
        self.painter.origin = (origin.0 / self.painter.scale, origin.1 / self.painter.scale);
        self.painter.begin_frame();
    }

    pub fn measure(&mut self, face: Face, text: &str, size: f32) -> f32 {
        self.painter.measure(&single_line(text), size * self.units, face.weight()) / self.units
    }

    pub fn draw(&mut self, face: Face, text: &str, x: f32, y: f32, size: f32, color: Color) {
        self.painter.text(&single_line(text), x * self.units, y * self.units, size * self.units, face.weight(), color);
    }

    pub fn draw_mid(&mut self, face: Face, text: &str, x: f32, cy: f32, size: f32, color: Color) -> f32 {
        self.painter.text_mid(
            &single_line(text),
            x * self.units,
            cy * self.units,
            size * self.units,
            face.weight(),
            color,
        ) / self.units
    }

    pub fn fit(&mut self, face: Face, text: &str, size: f32, width: f32) -> String {
        let text = single_line(text);
        if self.measure(face, &text, size) <= width {
            return text.into_owned();
        }
        let size = size * self.units;
        let width = width * self.units;
        if self.painter.measure("…", size, face.weight()) > width {
            return String::new();
        }
        self.painter.fit(&text, width, size, face.weight())
    }

    pub fn fit_start(&mut self, face: Face, text: &str, size: f32, width: f32) -> String {
        let text = single_line(text);
        if self.measure(face, &text, size) <= width {
            return text.into_owned();
        }
        if self.measure(face, "…", size) > width {
            return String::new();
        }
        let mut boundaries: Vec<_> = text.char_indices().map(|(offset, _)| offset).collect();
        boundaries.push(text.len());
        let (mut lo, mut hi) = (0, boundaries.len() - 1);
        while lo < hi {
            let mid = (lo + hi) / 2;
            let candidate = format!("…{}", &text[boundaries[mid]..]);
            if self.measure(face, &candidate, size) <= width {
                hi = mid;
            } else {
                lo = mid + 1;
            }
        }
        format!("…{}", &text[boundaries[lo]..])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use raylib_sys as ffi;

    #[test]
    #[ignore = "requires a raylib desktop window"]
    fn late_glyphs_are_drawn_and_long_names_fit() {
        unsafe {
            ffi::SetConfigFlags(ffi::ConfigFlags::FLAG_WINDOW_HIDDEN as u32);
            ffi::InitWindow(640, 480, c"Font test".as_ptr());
            assert!(ffi::IsWindowReady());
        }
        let mut text = Text::new("Choose a folder");
        let game = "Nebula Quest 星穹璟旅";
        let folder = format!("年度珍藏掌机冒险角色扮演与复古街机游戏合集/{game}");
        let size = 15.0;
        text.begin_frame(1.0, (0.0, 0.0));
        let before = text.painter.fonts.face(Weight::Regular, 15);
        let glyph = '璟' as i32;
        let previous_index = unsafe { ffi::GetGlyphIndex(before, glyph) };
        assert_ne!(unsafe { (*before.glyphs.add(previous_index as usize)).value }, glyph);

        text.need(&folder);
        text.begin_frame(1.0, (0.0, 0.0));
        unsafe { ffi::BeginDrawing() };
        for face in [Face::Body, Face::Bold, Face::Title] {
            let atlas = text.painter.fonts.face(face.weight(), 15);
            let index = unsafe { ffi::GetGlyphIndex(atlas, glyph) };
            assert_eq!(unsafe { (*atlas.glyphs.add(index as usize)).value }, glyph);
            assert!(unsafe { (*atlas.recs.add(index as usize)).width } > 0.0);
            let width = text.measure(face, game, size);
            let prefix = text.fit(face, &folder, size, width);
            assert!(prefix.starts_with("年度") && prefix.ends_with('…'));
            assert!(text.measure(face, &prefix, size) <= width);
            let suffix_width = text.measure(face, &format!("…{game}"), size);
            let suffix = text.fit_start(face, &folder, size, suffix_width);
            assert_eq!(suffix, format!("…{game}"));
            let drawn_width =
                text.draw_mid(face, &suffix, 30.0, 50.0, size, ffi::Color { r: 255, g: 255, b: 255, a: 255 });
            assert_eq!(drawn_width, suffix_width);
        }
        unsafe { ffi::EndDrawing() };
        drop(text);
        unsafe { ffi::CloseWindow() };
    }
}
