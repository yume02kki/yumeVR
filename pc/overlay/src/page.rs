use crate::canvas::{Area, Canvas, Color};
use crate::look;
use crate::words::{Fonts, Style, Weight};

pub const MOST_PLUGINS_SHOWN: usize = 3;
pub const MOST_BUTTONS_OF_A_PLUGIN: usize = 2;

const VERSION: &str = env!("CARGO_PKG_VERSION");
const TITLE_MIDDLE: f32 = 190.0;
const LINE_MIDDLE: f32 = 248.0;
const CONTENT_TOP: f32 = 290.0;
const FIRST_BUTTONS_TOP: f32 = 470.0;
const SECOND_BUTTONS_TOP: f32 = 566.0;
const BACK_TOP: f32 = 620.0;
const PLUGIN_ROW_WIDTH: f32 = 860.0;
const PLUGIN_ROW_HEIGHT: f32 = 92.0;
const PLUGIN_BUTTON_WIDTH: f32 = 170.0;
const PLUGIN_BUTTON_HEIGHT: f32 = 56.0;
const PLUGIN_BUTTON_GAP: f32 = 12.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Home,
    Plugins,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Press {
    BackToTheGame,
    Recenter,
    SwitchTheMic,
    QuitTheGame,
    ShowPlugins,
    ShowHome,
    Plugin { plugin: usize, button: usize },
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PluginPage {
    pub name: String,
    pub lines: Vec<String>,
    pub buttons: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    pub time: String,
    pub head_battery: Option<u8>,
    pub left_battery: Option<u8>,
    pub right_battery: Option<u8>,
    pub round_trip_millis: Option<u32>,
    pub mic_is_muted: bool,
    pub a_game_is_running: bool,
    pub plugins: Vec<PluginPage>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Main,
    Quiet,
    Alone,
    Small,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Button {
    pub area: Area,
    pub words: String,
    pub press: Press,
    kind: Kind,
}

fn panel() -> Area {
    Area {
        left: look::PANEL_SIDE,
        top: look::WINDOW_TOP,
        width: look::PANEL_WIDTH,
        height: look::PANEL_HEIGHT,
    }
}

fn width_of(kind: Kind) -> f32 {
    match kind {
        Kind::Main => look::BUTTON_MAIN_WIDTH,
        Kind::Quiet | Kind::Alone => look::BUTTON_QUIET_WIDTH,
        Kind::Small => PLUGIN_BUTTON_WIDTH,
    }
}

fn height_of(kind: Kind) -> f32 {
    match kind {
        Kind::Main | Kind::Quiet => look::BUTTON_HEIGHT,
        Kind::Alone => look::BUTTON_HEIGHT_ALONE,
        Kind::Small => PLUGIN_BUTTON_HEIGHT,
    }
}

fn row_of_buttons(top: f32, wanted: Vec<(Kind, &str, Press)>) -> Vec<Button> {
    let mut all_wide = -look::GAP_BUTTONS;
    for (kind, _, _) in &wanted {
        all_wide += width_of(*kind) + look::GAP_BUTTONS;
    }
    let mut left = panel().middle_x() - all_wide / 2.0;
    let mut buttons = Vec::new();
    for (kind, words, press) in wanted {
        let area = Area {
            left,
            top,
            width: width_of(kind),
            height: height_of(kind),
        };
        left += area.width + look::GAP_BUTTONS;
        buttons.push(Button {
            area,
            words: String::from(words),
            press,
            kind,
        });
    }
    buttons
}

fn home_buttons(facts: &Facts) -> Vec<Button> {
    let first = vec![
        (Kind::Main, "Back to the game", Press::BackToTheGame),
        (Kind::Quiet, "Plugins", Press::ShowPlugins),
    ];
    let mic = match facts.mic_is_muted {
        true => "Unmute mic",
        false => "Mute mic",
    };
    let mut second = vec![
        (Kind::Quiet, "Recenter", Press::Recenter),
        (Kind::Quiet, mic, Press::SwitchTheMic),
    ];
    if facts.a_game_is_running {
        second.push((Kind::Quiet, "Quit the game", Press::QuitTheGame));
    }
    let mut buttons = row_of_buttons(FIRST_BUTTONS_TOP, first);
    buttons.extend(row_of_buttons(SECOND_BUTTONS_TOP, second));
    buttons
}

fn plugin_row(place: usize) -> Area {
    Area {
        left: panel().middle_x() - PLUGIN_ROW_WIDTH / 2.0,
        top: CONTENT_TOP + place as f32 * (PLUGIN_ROW_HEIGHT + look::GAP_ROWS),
        width: PLUGIN_ROW_WIDTH,
        height: PLUGIN_ROW_HEIGHT,
    }
}

fn plugin_buttons(facts: &Facts) -> Vec<Button> {
    let mut buttons = Vec::new();
    for (plugin, page) in facts.plugins.iter().take(MOST_PLUGINS_SHOWN).enumerate() {
        let row = plugin_row(plugin);
        let mut right = row.left + row.width - look::ROW_INSET;
        let shown = page.buttons.iter().take(MOST_BUTTONS_OF_A_PLUGIN);
        for (button, words) in shown.enumerate().rev() {
            let area = Area {
                left: right - PLUGIN_BUTTON_WIDTH,
                top: row.middle_y() - PLUGIN_BUTTON_HEIGHT / 2.0,
                width: PLUGIN_BUTTON_WIDTH,
                height: PLUGIN_BUTTON_HEIGHT,
            };
            right = area.left - PLUGIN_BUTTON_GAP;
            buttons.push(Button {
                area,
                words: words.clone(),
                press: Press::Plugin { plugin, button },
                kind: Kind::Small,
            });
        }
    }
    buttons.extend(row_of_buttons(
        BACK_TOP,
        vec![(Kind::Alone, "Back", Press::ShowHome)],
    ));
    buttons
}

pub fn buttons(page: Page, facts: &Facts) -> Vec<Button> {
    match page {
        Page::Home => home_buttons(facts),
        Page::Plugins => plugin_buttons(facts),
    }
}

fn style(weight: Weight, size: f32, color: Color) -> Style {
    Style {
        weight,
        size,
        color,
    }
}

fn draw_window(canvas: &mut Canvas, fonts: &Fonts, facts: &Facts) {
    let whole = Area {
        left: 0.0,
        top: 0.0,
        width: look::WIDTH as f32,
        height: look::HEIGHT as f32,
    };
    let inside = Area {
        left: look::EDGE_LINE,
        top: look::EDGE_LINE,
        width: whole.width - 2.0 * look::EDGE_LINE,
        height: whole.height - 2.0 * look::EDGE_LINE,
    };
    canvas.fill(whole, look::WINDOW_EDGE);
    canvas.fill(inside, look::WINDOW);
    let brand_middle = look::WINDOW_TOP / 2.0;
    let moon_x = look::WINDOW_SIDE + 16.0;
    canvas.fill_circle(moon_x, brand_middle, 16.0, look::ACCENT);
    canvas.fill_circle(moon_x + 8.0, brand_middle - 5.0, 13.5, look::WINDOW);
    let brand = style(Weight::Bold, 28.0, look::TEXT);
    fonts.draw(canvas, "yumeVR", brand, moon_x + 30.0, brand_middle);
    let right = whole.width - look::WINDOW_SIDE;
    let corner = style(Weight::Regular, 24.0, look::TEXT_CORNER);
    fonts.draw_ending_at(canvas, &facts.time, corner, right, brand_middle);
    let version = style(Weight::Regular, 16.0, look::TEXT_VERSION);
    fonts.draw_ending_at(canvas, VERSION, version, right, whole.height - 36.0);
    canvas.fill(panel(), look::PANEL);
    let line = Area {
        height: look::PANEL_LINE,
        ..panel()
    };
    canvas.fill(line, look::ACCENT);
}

fn draw_heading(canvas: &mut Canvas, fonts: &Fonts, title: &str, line: &str) {
    let middle = panel().middle_x();
    let title_style = style(Weight::Bold, 44.0, look::TEXT);
    fonts.draw_in_the_middle(canvas, title, title_style, middle, TITLE_MIDDLE);
    let line_style = style(Weight::Regular, 22.0, look::TEXT_LINE);
    fonts.draw_in_the_middle(canvas, line, line_style, middle, LINE_MIDDLE);
}

fn draw_button(canvas: &mut Canvas, fonts: &Fonts, button: &Button, pointed_at: bool) {
    let (fill, ink) = match (button.kind, pointed_at) {
        (Kind::Main, false) => (look::ACCENT, look::INK),
        (Kind::Main, true) => (look::ACCENT_LIT, look::INK_LIT),
        (_, false) => (look::BUTTON_QUIET, look::TEXT),
        (_, true) => (look::BUTTON_QUIET_LIT, look::TEXT),
    };
    let words = match button.kind {
        Kind::Main => style(Weight::Bold, 28.0, ink),
        Kind::Quiet => style(Weight::SemiBold, 26.0, ink),
        Kind::Alone => style(Weight::SemiBold, 24.0, ink),
        Kind::Small => style(Weight::SemiBold, 20.0, ink),
    };
    canvas.fill(button.area, fill);
    let area = button.area;
    fonts.draw_in_the_middle(
        canvas,
        &button.words,
        words,
        area.middle_x(),
        area.middle_y(),
    );
}

fn percent(battery: Option<u8>) -> String {
    match battery {
        Some(percent) => format!("{percent}%"),
        None => String::from("–"),
    }
}

fn draw_numbers(canvas: &mut Canvas, fonts: &Fonts, facts: &Facts) {
    let round_trip = match facts.round_trip_millis {
        Some(millis) => format!("{millis} ms"),
        None => String::from("–"),
    };
    let tiles = [
        (percent(facts.head_battery), "HMD"),
        (percent(facts.left_battery), "Left controller"),
        (percent(facts.right_battery), "Right controller"),
        (round_trip, "Round trip"),
    ];
    let all_wide = tiles.len() as f32 * (look::NUMBER_WIDTH + look::GAP_ROWS) - look::GAP_ROWS;
    let mut left = panel().middle_x() - all_wide / 2.0;
    for (number, caption) in tiles {
        let area = Area {
            left,
            top: CONTENT_TOP,
            width: look::NUMBER_WIDTH,
            height: look::NUMBER_HEIGHT,
        };
        canvas.fill(area, look::TILE);
        let number_style = style(Weight::Bold, 52.0, look::TEXT);
        let caption_style = style(Weight::Regular, 20.0, look::TEXT_CAPTION);
        let middle = area.middle_x();
        fonts.draw_in_the_middle(canvas, &number, number_style, middle, area.top + 56.0);
        fonts.draw_in_the_middle(canvas, caption, caption_style, middle, area.top + 108.0);
        left += look::NUMBER_WIDTH + look::GAP_ROWS;
    }
}

fn draw_plugin_rows(canvas: &mut Canvas, fonts: &Fonts, facts: &Facts) {
    for (plugin, page) in facts.plugins.iter().take(MOST_PLUGINS_SHOWN).enumerate() {
        let row = plugin_row(plugin);
        canvas.fill(row, look::TILE);
        let left = row.left + look::ROW_INSET;
        let name = style(Weight::SemiBold, 26.0, look::TEXT);
        let line = style(Weight::Regular, 18.0, look::TEXT_CAPTION);
        let Some(first_line) = page.lines.first() else {
            fonts.draw(canvas, &page.name, name, left, row.middle_y());
            continue;
        };
        fonts.draw(canvas, &page.name, name, left, row.top + 32.0);
        fonts.draw(canvas, first_line, line, left, row.top + 64.0);
    }
}

pub fn draw(canvas: &mut Canvas, fonts: &Fonts, page: Page, facts: &Facts, pointed: Option<usize>) {
    draw_window(canvas, fonts, facts);
    match page {
        Page::Home => {
            let line = match facts.a_game_is_running {
                true => "Your game keeps running behind this.",
                false => "No game is running.",
            };
            draw_heading(canvas, fonts, "Menu", line);
            draw_numbers(canvas, fonts, facts);
        }
        Page::Plugins => {
            let line = match facts.plugins.is_empty() {
                true => "No plugin is running. Switch them on in the window on your PC.",
                false => "Small tools that change where you and your devices are.",
            };
            draw_heading(canvas, fonts, "Plugins", line);
            draw_plugin_rows(canvas, fonts, facts);
        }
    }
    for (place, button) in buttons(page, facts).iter().enumerate() {
        draw_button(canvas, fonts, button, pointed == Some(place));
    }
    canvas.round_the_corners(look::WINDOW_RADIUS);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn presses(page: Page, facts: &Facts) -> Vec<Press> {
        let buttons = buttons(page, facts);
        buttons.into_iter().map(|button| button.press).collect()
    }

    fn facts_with_a_plugin() -> Facts {
        Facts {
            plugins: vec![PluginPage {
                name: String::from("Mover"),
                lines: vec![String::from("Hold the stick")],
                buttons: vec![String::from("Reset"), String::from("Undo")],
            }],
            ..Facts::default()
        }
    }

    #[test]
    fn home_offers_to_quit_only_while_a_game_runs() {
        let mut facts = Facts::default();
        assert!(!presses(Page::Home, &facts).contains(&Press::QuitTheGame));

        facts.a_game_is_running = true;

        assert!(presses(Page::Home, &facts).contains(&Press::QuitTheGame));
    }

    #[test]
    fn every_button_is_inside_the_panel_and_none_overlap() {
        let mut facts = facts_with_a_plugin();
        facts.a_game_is_running = true;
        for page in [Page::Home, Page::Plugins] {
            let buttons = buttons(page, &facts);
            for (place, button) in buttons.iter().enumerate() {
                let area = button.area;
                assert!(area.left >= panel().left && area.top >= panel().top);
                assert!(area.left + area.width <= panel().left + panel().width);
                assert!(area.top + area.height <= panel().top + panel().height);
                for other in &buttons[place + 1..] {
                    let apart_across = area.left + area.width <= other.area.left
                        || other.area.left + other.area.width <= area.left;
                    let apart_down = area.top + area.height <= other.area.top
                        || other.area.top + other.area.height <= area.top;
                    assert!(apart_across || apart_down, "{page:?}: buttons overlap");
                }
            }
        }
    }

    #[test]
    fn a_plugins_buttons_keep_their_order_from_left_to_right() {
        let buttons = buttons(Page::Plugins, &facts_with_a_plugin());

        let reset = buttons.iter().find(|button| button.words == "Reset");
        let undo = buttons.iter().find(|button| button.words == "Undo");

        assert!(reset.unwrap().area.left < undo.unwrap().area.left);
        assert_eq!(
            undo.unwrap().press,
            Press::Plugin {
                plugin: 0,
                button: 1
            }
        );
    }

    #[test]
    fn the_mic_button_says_what_pressing_it_does() {
        let mut facts = Facts::default();
        let words = |facts: &Facts| {
            let buttons = buttons(Page::Home, facts);
            let mic = buttons
                .into_iter()
                .find(|button| button.press == Press::SwitchTheMic);
            mic.unwrap().words
        };
        assert_eq!(words(&facts), "Mute mic");

        facts.mic_is_muted = true;

        assert_eq!(words(&facts), "Unmute mic");
    }

    #[test]
    fn the_drawn_window_has_see_through_corners_and_a_panel() {
        let fonts = Fonts::new();
        let mut canvas = Canvas::new(look::WIDTH, look::HEIGHT);

        draw(&mut canvas, &fonts, Page::Home, &Facts::default(), None);

        assert_eq!(canvas.pixel(0, 0)[3], 0);
        assert_eq!(canvas.pixel(600, 110), [0xae, 0xbc, 0xff, 255]);
        assert_eq!(canvas.pixel(150, 700), [0x25, 0x28, 0x37, 255]);
    }

    #[test]
    fn a_button_that_is_pointed_at_lights_up() {
        let fonts = Fonts::new();
        let mut canvas = Canvas::new(look::WIDTH, look::HEIGHT);
        let facts = Facts::default();
        let first = buttons(Page::Home, &facts)[0].area;
        let (x, y) = (first.left as usize + 4, first.top as usize + 4);

        draw(&mut canvas, &fonts, Page::Home, &facts, None);
        assert_eq!(canvas.pixel(x, y), [0xae, 0xbc, 0xff, 255]);
        draw(&mut canvas, &fonts, Page::Home, &facts, Some(0));

        assert_eq!(canvas.pixel(x, y), [0xbd, 0xcc, 0xff, 255]);
    }
}
