use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{content::Html, route};

use super::game_page;

/// The horse race is a self-contained page with its own look, so it is served
/// outside the root layout and its Tailwind styles, with only the tab added.
#[route(GET)]
async fn horse_race(cx: &Cx) -> Result<Html<String>> {
    Ok(game_page(cx, include_str!("horse_race.html")))
}
