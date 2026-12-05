use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{content::Html, route};

/// Like the horse race, Higher or Lower is a self-contained page with its own
/// look, served as is outside the root layout.
#[route(GET)]
async fn higher_or_lower(cx: &Cx) -> Result<Html<&'static str>> {
    Ok(Html(include_str!("higher_or_lower.html")))
}
