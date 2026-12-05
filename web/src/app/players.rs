use serde::Deserialize;
use topcoat::{
    Result,
    asset::asset,
    context::Cx,
    router::{
        content::Form,
        error::{SeeOther, see_other},
        href, page, query_params, route,
    },
    view::{View, attributes, component, view},
};

use crate::app::home_link;
use crate::components::button::{ButtonSize, ButtonVariant, button};
use crate::components::card::{card, card_content, card_description, card_header, card_title};
use crate::components::input::input;
use crate::components::table::{
    table, table_body, table_cell, table_head, table_header, table_row,
};
use crate::db::db;
use crate::features::games::{
    self, ALL_GAMES, Line, NAME_MAX_CHARS, Rejected, Table, Unit, active_players, stats,
};

#[query_params]
struct PlayersQuery {
    error: Option<String>,
}

#[page]
pub async fn page(cx: &Cx) -> Result<impl View> {
    let error = query_params::<PlayersQuery>(cx)
        .ok()
        .and_then(|q| q.error.as_deref())
        .map(|code| {
            Rejected::from_code(code)
                .map(|r| r.message())
                .unwrap_or_else(|| "Something went wrong.".to_string())
        });
    let mut db = db(cx);
    let stats = stats(&mut db).await?;
    let players = active_players(&mut db).await?;
    let max = NAME_MAX_CHARS.to_string();

    Ok(view! {
        <main class="mx-auto flex max-w-3xl flex-col gap-4 p-4 sm:p-6">
            home_link()
            <h1 class="text-2xl font-semibold">"Players"</h1>

            stats_card(
                title: "Leaderboard",
                description: "All games",
                unit: &ALL_GAMES,
                show_best: false,
                table: &stats.total
            )
            for g in &stats.per_game {
                stats_card(
                    title: g.game.title,
                    description: "This game only",
                    unit: &g.game.unit,
                    show_best: g.game.show_best,
                    table: &g.table
                )
            }

            card(
                attrs: attributes! { id="manage" },
                card_header(
                    card_title("Manage players")
                    card_description(
                        "Names are unique, ignoring case. Deleting a player hides them, but their past games stay in the statistics."
                    )
                )
                card_content(
                    attrs: attributes! { class="flex flex-col gap-4" },
                    if let Some(error) = &error {
                        <p class="text-sm font-medium text-red-500" role="alert">
                            (error)
                        </p>
                    }
                    <form method="post" action=(href!(add)) class="flex gap-2">
                        input(
                            attrs: attributes! {
                                name="name"
                                placeholder="New player name"
                                maxlength=(max.as_str())
                                required=(true)
                                autocomplete="off"
                                aria-label="New player name"
                            }
                        )
                        button(attrs: attributes! { type="submit" }, "Add")
                    </form>
                    if players.is_empty() {
                        <p class="text-sm text-muted-foreground">"No players yet."</p>
                    } else {
                        <ul class="flex flex-col divide-y divide-border">
                            for p in &players {
                                <li class="py-2">
                                    <details class="group">
                                        <summary
                                            class="flex cursor-pointer list-none items-center justify-between gap-2 py-1"
                                        >
                                            <span class="font-medium">(&p.name)</span>
                                            <span
                                                class="text-sm text-muted-foreground group-open:hidden"
                                            >
                                                "Edit"
                                            </span>
                                            <span
                                                class="hidden text-sm text-muted-foreground group-open:inline"
                                            >
                                                "Close"
                                            </span>
                                        </summary>
                                        <div class="flex flex-col gap-2 pt-2 sm:flex-row">
                                            <form
                                                method="post"
                                                action=(href!(rename))
                                                class="flex flex-1 gap-2"
                                            >
                                                <input type="hidden" name="id" value=(p.id.to_string())>
                                                input(
                                                    attrs: attributes! {
                                                        name="name"
                                                        value=(p.name.as_str())
                                                        maxlength=(max.as_str())
                                                        required=(true)
                                                        autocomplete="off"
                                                        aria-label="New name"
                                                    }
                                                )
                                                button(
                                                    variant: ButtonVariant::Secondary,
                                                    attrs: attributes! { type="submit" },
                                                    "Rename"
                                                )
                                            </form>
                                            <form
                                                method="post"
                                                action=(href!(delete))
                                                onsubmit="return confirm('Delete this player? Their past games stay in the statistics.')"
                                            >
                                                <input type="hidden" name="id" value=(p.id.to_string())>
                                                button(
                                                    variant: ButtonVariant::Destructive,
                                                    size: ButtonSize::Md,
                                                    attrs: attributes! { type="submit" class="w-full" },
                                                    "Delete"
                                                )
                                            </form>
                                        </div>
                                    </details>
                                </li>
                            }
                        </ul>
                    }
                )
            )
            <script src=(asset!("./games/tab.js")) defer=(true)></script>
        </main>
    })
}

#[component]
async fn stats_card(
    cx: &Cx,
    title: &str,
    description: &str,
    unit: &Unit,
    show_best: bool,
    table: &Table,
) -> Result<impl View> {
    // Someone who only received sips in a game still shows up in its table.
    let lines: Vec<&Line> = table.lines.iter().filter(|l| l.is_active()).collect();
    let summary = format!(
        "{description} · {} {} · {} {} drunk",
        table.sessions,
        if table.sessions == 1 {
            unit.one
        } else {
            unit.many
        },
        table.sips,
        if table.sips == 1 { "sip" } else { "sips" },
    );
    Ok(view! {
        card(
            card_header(
                card_title((title))
                card_description((summary))
            )
            if lines.is_empty() {
                card_content(
                    <p class="text-sm text-muted-foreground">"No games played yet."</p>
                )
            } else {
                table(
                    table_header(
                        table_row(
                            table_head("#")
                            table_head("Player")
                            table_head(
                                attrs: attributes! { class="text-right" },
                                (unit.heading)
                            )
                            table_head(
                                attrs: attributes! { class="text-right" },
                                "Wins"
                            )
                            table_head(
                                attrs: attributes! { class="hidden text-right sm:table-cell" },
                                "Win %"
                            )
                            if show_best {
                                table_head(
                                    attrs: attributes! {
                                        class="hidden text-right sm:table-cell"
                                        title="Biggest pot given out"
                                    },
                                    "Best"
                                )
                            }
                            table_head(
                                attrs: attributes! { class="text-right" },
                                "Given"
                            )
                            table_head(
                                attrs: attributes! { class="text-right" },
                                "Drunk"
                            )
                        )
                    )
                    table_body(
                        for (i, l) in lines.iter().enumerate() {
                            table_row(
                                table_cell(
                                    attrs: attributes! { class="tabular-nums text-muted-foreground" },
                                    ((i + 1).to_string())
                                )
                                table_cell(
                                    attrs: attributes! { class="font-medium" },
                                    (&l.name)
                                )
                                table_cell(
                                    attrs: attributes! { class="text-right tabular-nums" },
                                    (l.played.to_string())
                                )
                                table_cell(
                                    attrs: attributes! { class="text-right tabular-nums" },
                                    (l.wins.to_string())
                                )
                                table_cell(
                                    attrs: attributes! { class="hidden text-right tabular-nums sm:table-cell" },
                                    (l.win_rate())
                                )
                                if show_best {
                                    table_cell(
                                        attrs: attributes! { class="hidden text-right tabular-nums sm:table-cell" },
                                        (if l.best > 0 { l.best.to_string() } else { "—".to_string() })
                                    )
                                }
                                table_cell(
                                    attrs: attributes! { class="text-right tabular-nums" },
                                    (l.sips_given.to_string())
                                )
                                table_cell(
                                    attrs: attributes! { class="text-right tabular-nums" },
                                    (l.sips_drunk.to_string())
                                )
                            )
                        }
                    )
                )
            }
        )
    })
}

fn back(cx: &Cx, result: std::result::Result<(), Rejected>) -> SeeOther {
    let base = href!(page).resolve(cx);
    match result {
        Ok(()) => see_other(format!("{base}#manage")),
        Err(r) => see_other(format!("{base}?error={}#manage", r.code())),
    }
}

#[derive(Deserialize)]
struct AddInput {
    name: String,
}

#[route(POST "./add")]
async fn add(cx: &Cx, Form(input): Form<AddInput>) -> Result<SeeOther> {
    let result = match games::create_player(&mut db(cx), &input.name).await? {
        Ok(games::Created::New(_)) => Ok(()),
        Ok(games::Created::Existing(_)) => Err(Rejected::NameTaken),
        Err(r) => Err(r),
    };
    Ok(back(cx, result))
}

#[derive(Deserialize)]
struct RenameInput {
    id: u64,
    name: String,
}

#[route(POST "./rename")]
async fn rename(cx: &Cx, Form(input): Form<RenameInput>) -> Result<SeeOther> {
    let result = games::rename_player(&mut db(cx), input.id, &input.name).await?;
    Ok(back(cx, result))
}

#[derive(Deserialize)]
struct DeleteInput {
    id: u64,
}

#[route(POST "./delete")]
async fn delete(cx: &Cx, Form(input): Form<DeleteInput>) -> Result<SeeOther> {
    let result = games::delete_player(&mut db(cx), input.id).await?;
    Ok(back(cx, result))
}
