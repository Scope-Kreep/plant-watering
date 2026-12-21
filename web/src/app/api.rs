mod events;

use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, content::Json, path_param, route},
};

use crate::db::db;
use crate::features::games::{
    self, Created, NewBet, NewDrink, NewPenalty, Player, Rejected, active_players,
};

type Reply = (StatusCode, Json<Value>);

fn player_json(p: &Player) -> Value {
    json!({ "id": p.id, "name": p.name })
}

fn rejected(r: &Rejected) -> Reply {
    let status = match r {
        Rejected::PlayerNotFound => StatusCode::NOT_FOUND,
        Rejected::NameTaken => StatusCode::CONFLICT,
        _ => StatusCode::BAD_REQUEST,
    };
    (
        status,
        Json(json!({ "error": r.message(), "code": r.code() })),
    )
}

#[route(GET "./health")]
async fn health(cx: &Cx) -> Result<&'static str> {
    Ok("ok")
}

/// Active players, sorted by name.
#[route(GET "./players")]
async fn list_players(cx: &Cx) -> Result<Json<Value>> {
    let players = active_players(&mut db(cx)).await?;
    Ok(Json(Value::Array(
        players.iter().map(player_json).collect(),
    )))
}

#[derive(Deserialize)]
struct NewPlayer {
    name: String,
}

/// Creates a player. If the name is already taken (ignoring case), the
/// existing player is returned with `200 OK` instead of `201 Created`.
#[route(POST "./players")]
async fn create_player(cx: &Cx, Json(input): Json<NewPlayer>) -> Result<Reply> {
    Ok(
        match games::create_player(&mut db(cx), &input.name).await? {
            Ok(Created::New(p)) => (StatusCode::CREATED, Json(player_json(&p))),
            Ok(Created::Existing(p)) => (StatusCode::OK, Json(player_json(&p))),
            Err(r) => rejected(&r),
        },
    )
}

#[derive(Deserialize)]
struct SessionInput {
    game: String,
    winner: String,
    bets: Vec<BetInput>,
    /// Sips the game itself made players drink. Most games send none.
    #[serde(default)]
    penalties: Vec<PenaltyInput>,
}

#[derive(Deserialize)]
struct BetInput {
    player_id: u64,
    choice: String,
    amount: u32,
}

#[derive(Deserialize)]
struct PenaltyInput {
    player_id: u64,
    sips: u32,
}

impl SessionInput {
    fn split(self) -> (String, String, Vec<NewBet>, Vec<NewPenalty>) {
        let bets = self
            .bets
            .into_iter()
            .map(|b| NewBet {
                player_id: b.player_id,
                choice: b.choice,
                amount: b.amount,
            })
            .collect();
        let penalties = self
            .penalties
            .into_iter()
            .map(|p| NewPenalty {
                player_id: p.player_id,
                sips: p.sips,
            })
            .collect();
        (self.game, self.winner, bets, penalties)
    }
}

/// Stores a game with its bets and penalties. Returns the new session id.
#[route(POST "./sessions")]
async fn create_session(cx: &Cx, Json(input): Json<SessionInput>) -> Result<Reply> {
    let (game, winner, bets, penalties) = input.split();
    let mut db = db(cx);
    Ok(
        match games::record_session(&mut db, &game, &winner, &bets, &penalties).await? {
            Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))),
            Err(r) => rejected(&r),
        },
    )
}

path_param!(session_id: u64 else not_found);

/// Replaces the winner, bets and penalties of a session, for games that save
/// while they are still going.
#[route(PUT "./sessions/{session_id}")]
async fn put_session(cx: &Cx, Json(input): Json<SessionInput>) -> Result<Reply> {
    let id = *session_id(cx)?;
    let (game, winner, bets, penalties) = input.split();
    let mut db = db(cx);
    Ok(
        match games::update_session(&mut db, id, &game, &winner, &bets, &penalties).await? {
            Ok(()) => (StatusCode::OK, Json(json!({ "id": id }))),
            Err(r) => rejected(&r),
        },
    )
}

#[derive(Deserialize)]
struct DrinksInput {
    drinks: Vec<DrinkInput>,
}

#[derive(Deserialize)]
struct DrinkInput {
    giver_id: u64,
    receiver_id: u64,
    sips: u32,
}

/// Replaces all drinks of a session, so sending the give-out again after a
/// change overwrites the earlier one.
#[route(PUT "./sessions/{session_id}/drinks")]
async fn put_drinks(cx: &Cx, Json(input): Json<DrinksInput>) -> Result<Reply> {
    let id = *session_id(cx)?;
    let drinks: Vec<NewDrink> = input
        .drinks
        .into_iter()
        .map(|d| NewDrink {
            giver_id: d.giver_id,
            receiver_id: d.receiver_id,
            sips: d.sips,
        })
        .collect();
    Ok(
        match games::replace_drinks(&mut db(cx), id, &drinks).await? {
            Ok(()) => (StatusCode::OK, Json(json!({ "ok": true }))),
            Err(r) => rejected(&r),
        },
    )
}

/// Every active player and what they owe on the tab, most owed first.
#[route(GET "./tab")]
async fn get_tab(cx: &Cx) -> Result<Json<Value>> {
    let lines = games::tab(&mut db(cx)).await?;
    Ok(Json(Value::Array(
        lines
            .iter()
            .map(|l| json!({ "id": l.player_id, "name": l.name, "owed": l.owed }))
            .collect(),
    )))
}

#[derive(Deserialize)]
struct TabInput {
    player_id: u64,
    /// `"add"` puts sips on the tab, `"drink"` takes them off.
    kind: String,
    sips: u32,
}

/// Puts sips on a player's tab or drinks them off. Returns what they owe now.
#[route(POST "./tab")]
async fn post_tab(cx: &Cx, Json(input): Json<TabInput>) -> Result<Reply> {
    let mut db = db(cx);
    Ok(
        match games::change_tab(&mut db, input.player_id, &input.kind, input.sips).await? {
            Ok(owed) => (
                StatusCode::OK,
                Json(json!({ "id": input.player_id, "owed": owed })),
            ),
            Err(r) => rejected(&r),
        },
    )
}
