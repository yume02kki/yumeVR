//! Turns a menu screen, written as SVG, into pixels.

use glam::Vec2;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::fontdb::Database;
use resvg::usvg::{self, FontdbResolver, Options, Resolvers, Tree};

/// Finer than the screen files, so text stays sharp when you lean in.
const PIXELS_PER_UNIT: f32 = 1.5;

pub struct Drawing {
    tree: Tree,
}

impl Drawing {
    pub fn new(svg: &str, fonts: &FontdbResolver) -> Result<Drawing, usvg::Error> {
        let resolvers = Resolvers {
            font: fonts,
            ..Resolvers::default()
        };
        let tree = Tree::from_str(svg, &Options::default(), &resolvers)?;
        Ok(Drawing { tree })
    }

    pub fn pixels(&self) -> Option<Pixmap> {
        let size = self.tree.size();
        let width = size.width() * PIXELS_PER_UNIT;
        let height = size.height() * PIXELS_PER_UNIT;
        let mut pixels = Pixmap::new(width as u32, height as u32)?;
        let scale = Transform::from_scale(PIXELS_PER_UNIT, PIXELS_PER_UNIT);
        resvg::render(&self.tree, scale, &mut pixels.as_mut());
        Some(pixels)
    }

    /// In the screen files, only buttons have an id.
    pub fn button_at(&self, spot: Vec2) -> Option<&str> {
        for shape in self.tree.root().children() {
            let Some(area) = shape.abs_bounding_box() else {
                continue;
            };
            let is_inside = (area.left()..area.right()).contains(&spot.x)
                && (area.top()..area.bottom()).contains(&spot.y);
            if is_inside && !shape.id().is_empty() {
                return Some(shape.id());
            }
        }
        None
    }
}

pub fn load_fonts() -> FontdbResolver {
    FontdbResolver::new(|| {
        let mut fonts = Database::new();
        for font in [
            include_bytes!("../fonts/Figtree-Regular.ttf").as_slice(),
            include_bytes!("../fonts/Figtree-Medium.ttf"),
            include_bytes!("../fonts/Figtree-SemiBold.ttf"),
            include_bytes!("../fonts/Figtree-Bold.ttf"),
        ] {
            fonts.load_font_data(font.to_vec());
        }
        fonts
    })
}
