mod bussruta;
mod higher_or_lower;
mod horse_race;

use topcoat::Result;
use topcoat::asset::{asset, asset_config};
use topcoat::context::Cx;
use topcoat::router::{content::Html, page};
use topcoat::view::{View, view};

use crate::app::home_link;
use crate::components::card::{card, card_description, card_header, card_title};
use crate::features::games::GAMES;

/// Lists every game in [`GAMES`]. Adding a game there and giving it a page is
/// all it takes to show it here.
#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <main class="mx-auto flex max-w-2xl flex-col gap-4 p-4 sm:p-6">
            home_link()
            <h1 class="text-2xl font-semibold">"Games"</h1>
            <div class="grid gap-4 sm:grid-cols-2">
                for game in GAMES {
                    <a
                        href=(game.path)
                        class="rounded-xl outline-none transition-colors hover:[&>div]:bg-foreground/5 focus-visible:ring-2 focus-visible:ring-ring"
                    >
                        card(
                            card_header(
                                card_title((game.title))
                                card_description((game.description))
                            )
                        )
                    </a>
                }
            </div>
            <script src=(asset!("./games/tab.js")) defer=(true)></script>
        </main>
    })
}

/// Serves a game that is a self-contained HTML page, with the tab added. The
/// page loads the tab from the `{{tab_script}}` placeholder.
fn game_page(cx: &Cx, html: &'static str) -> Html<String> {
    let tab = asset_config(cx).resolve(cx, asset!("./games/tab.js"));
    Html(html.replace("{{tab_script}}", &tab))
}
