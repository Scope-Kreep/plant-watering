use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{content::Html, route};

/// The horse race is a self-contained page with its own look, so it is served
/// as is, outside the root layout and its Tailwind styles.
#[route(GET)]
async fn horse_race(cx: &Cx) -> Result<Html<&'static str>> {
    Ok(Html(include_str!("horse_race.html")))
}
