use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, content::Json, path_param, route},
};

use crate::db::db;
use crate::features::games::{self, Created, NewBet, NewDrink, Player, Rejected, active_players};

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
}

#[derive(Deserialize)]
struct BetInput {
    player_id: u64,
    choice: String,
    amount: u32,
}

/// Stores a finished game and its bets. Returns the new session id.
#[route(POST "./sessions")]
async fn create_session(cx: &Cx, Json(input): Json<SessionInput>) -> Result<Reply> {
    let bets: Vec<NewBet> = input
        .bets
        .into_iter()
        .map(|b| NewBet {
            player_id: b.player_id,
            choice: b.choice,
            amount: b.amount,
        })
        .collect();
    Ok(
        match games::record_session(&mut db(cx), &input.game, &input.winner, &bets).await? {
            Ok(id) => (StatusCode::CREATED, Json(json!({ "id": id }))),
            Err(r) => rejected(&r),
        },
    )
}

path_param!(session_id: u64 else not_found);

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
