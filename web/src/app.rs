mod api;
mod dashboard;
mod events;
mod games;
pub mod plant;
mod players;

use topcoat::{
    Result,
    asset::{AssetBundle, RouterBuilderAssetExt, asset},
    context::Cx,
    font::{Font, fontsource::fontsource_font},
    icon::{icon, iconify::iconify_icon},
    router::{RouterBuilder, RouterBuilderDiscoverExt, Slot, href, layout, module_router, page},
    runtime::RuntimeLayer,
    tailwind,
    view::{View, attributes, class, component, view},
};

use crate::components::button::{ButtonSize, ButtonVariant, button_variants};
use crate::features::moisture::moisture_tile;
use crate::features::state::state_tile;

const GEIST: Font = fontsource_font!(GEIST, weight: [400, 700], style: Normal);

pub fn router() -> RouterBuilder {
    module_router!()
        .discover()
        .assets(AssetBundle::load().unwrap())
        .layer(RuntimeLayer::new())
}

#[layout]
async fn root(cx: &Cx, slot: Slot<'_>) -> Result<impl View> {
    Ok(view! {
        <!DOCTYPE html>
        <html lang="en" class="dark">
            <head>
                <meta charset="utf-8">
                <meta name="viewport" content="width=device-width, initial-scale=1">
                <title>"Plant"</title>
                <link rel="stylesheet" href=(tailwind::stylesheet!())>
                topcoat::font::link(font: GEIST)
                topcoat::runtime::script()
                topcoat::dev::script()
            </head>
            <body>(slot)</body>
        </html>
    })
}

/// The "← Home" link at the top of every subpage.
#[component]
pub async fn home_link(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <a
            href=(href!(home))
            class="w-fit text-sm text-muted-foreground transition-colors hover:text-foreground"
        >
            "← Home"
        </a>
    })
}

#[page]
async fn home(cx: &Cx) -> Result<impl View> {
    Ok(view! {
        <main class="mx-auto flex max-w-2xl flex-col gap-4 p-4 sm:p-6">
            <a
                href=(href!(plant::page))
                class="group flex flex-col gap-3 rounded-xl outline-none focus-visible:ring-2 focus-visible:ring-ring"
            >
                <div class="flex items-center justify-between">
                    <h1 class="inline-flex items-center gap-2 text-2xl font-semibold">
                        icon(
                            data: iconify_icon!("lucide:sprout"),
                            attrs: attributes! { class="inline-block size-6" }
                        )
                        "Plant"
                    </h1>
                    <span
                        class="text-sm text-muted-foreground transition-colors group-hover:text-foreground"
                    >
                        "Open dashboard →"
                    </span>
                </div>
                <div class="grid gap-4 sm:grid-cols-2">
                    moisture_tile()
                    state_tile()
                </div>
            </a>

            <nav class="grid grid-cols-2 gap-3">
                <a
                    href=(href!(events::events))
                    class=(class!(
                        button_variants(ButtonVariant::Secondary, ButtonSize::Lg),
                        "col-span-2"
                    ))
                >
                    icon(
                        data: iconify_icon!("lucide:calendar-days"),
                        attrs: attributes! { class="inline-block size-4" }
                    )
                    "Events"
                </a>
                <a
                    href=(href!(games::page))
                    class=(button_variants(ButtonVariant::Secondary, ButtonSize::Lg))
                >
                    icon(
                        data: iconify_icon!("lucide:dices"),
                        attrs: attributes! { class="inline-block size-4" }
                    )
                    "Games"
                </a>
                <a
                    href=(href!(players::page))
                    class=(button_variants(ButtonVariant::Secondary, ButtonSize::Lg))
                >
                    icon(
                        data: iconify_icon!("lucide:users"),
                        attrs: attributes! { class="inline-block size-4" }
                    )
                    "Players"
                </a>
            </nav>

            <script src=(asset!("./app/updated_ago.js"))></script>
        </main>
    })
}
