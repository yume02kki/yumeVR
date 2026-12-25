//! Turns a menu screen, written as SVG, into pixels.

use glam::{Vec2, Vec3, Vec4, vec3, vec4};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::fontdb::Database;
use resvg::usvg::{FontdbResolver, Options, Resolvers, Tree};

/// Finer than the HMD's own screen, so text stays sharp when you lean in.
pub const PIXELS_PER_UNIT: f32 = 1.5;

pub struct Drawing {
    pub pixels: Pixmap,
    buttons: Vec<Button>,
    /// The center and radius of the circle that turns while you wait. Zero if there is none.
    pub spinner: Vec3,
}

pub struct Button {
    /// The id in the screen file.
    pub name: String,
    /// Left, top, right, bottom.
    pub area: Vec4,
}

impl Drawing {
    pub fn new(svg: &str, fonts: &FontdbResolver) -> Result<Drawing, String> {
        let resolvers = Resolvers {
            font: fonts,
            ..Resolvers::default()
        };
        let tree = Tree::from_str(svg, &Options::default(), &resolvers)
            .map_err(|error| error.to_string())?;

        // In the screen files, only buttons and the spinner have an id.
        let mut buttons = Vec::new();
        let mut spinner = Vec3::ZERO;
        for shape in tree.root().children() {
            let Some(area) = shape.abs_bounding_box() else {
                continue;
            };
            let (left, top) = (area.left(), area.top());
            let (right, bottom) = (area.right(), area.bottom());
            if shape.id() == "spinner" {
                let radius = (right - left) / 2.0;
                spinner = vec3(left + radius, top + radius, radius);
            } else if !shape.id().is_empty() {
                buttons.push(Button {
                    name: shape.id().to_string(),
                    area: vec4(left, top, right, bottom),
                });
            }
        }
        Ok(Drawing {
            pixels: draw(&tree).ok_or("the menu has no size")?,
            buttons,
            spinner,
        })
    }

    pub fn button_at(&self, spot: Vec2) -> Option<&Button> {
        self.buttons.iter().find(|button| {
            let [left, top, right, bottom] = button.area.to_array();
            (left..right).contains(&spot.x) && (top..bottom).contains(&spot.y)
        })
    }
}

fn draw(tree: &Tree) -> Option<Pixmap> {
    let size = tree.size();
    let width = size.width() * PIXELS_PER_UNIT;
    let height = size.height() * PIXELS_PER_UNIT;
    let mut pixels = Pixmap::new(width as u32, height as u32)?;
    let scale = Transform::from_scale(PIXELS_PER_UNIT, PIXELS_PER_UNIT);
    resvg::render(tree, scale, &mut pixels.as_mut());
    Some(pixels)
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
