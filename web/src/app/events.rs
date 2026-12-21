use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{content::Html, route};

/// The events planner is a self-contained page, like the games, served
/// outside the root layout. It talks to `/api/events`.
#[route(GET)]
pub async fn events(cx: &Cx) -> Result<Html<&'static str>> {
    Ok(Html(include_str!("events.html")))
}
