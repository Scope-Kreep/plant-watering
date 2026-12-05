use topcoat::Result;
use topcoat::context::Cx;
use topcoat::router::{error::redirect, page};

/// The dashboard moved to /plant. Old bookmarks are sent there.
#[page]
pub async fn page(cx: &Cx) -> Result<()> {
    Err(redirect("/plant").into())
}
