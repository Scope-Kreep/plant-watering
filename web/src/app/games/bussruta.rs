use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{content::Html, route};

use super::game_page;

/// Like the horse race, Bussruta is a self-contained page with its own
/// look, served outside the root layout with only the tab added.
#[route(GET)]
async fn bussruta(cx: &Cx) -> Result<Html<String>> {
    Ok(game_page(cx, include_str!("bussruta.html")))
}
