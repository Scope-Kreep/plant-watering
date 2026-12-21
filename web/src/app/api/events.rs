//! The JSON API of the events planner, under `/api/events`.
//!
//! Dates are sent as `YYYY-MM-DD` and times as `YYYY-MM-DDTHH:MM`. A refused
//! request gets `{ "error", "code" }`; a version conflict (`409`) also gets
//! `current`, the event or item as it is now.

use serde::Deserialize;
use serde_json::{Value, json};
use topcoat::{
    Result,
    context::Cx,
    router::{StatusCode, content::Json, path_param, route},
};

use crate::db::db;
use crate::features::events::{
    self, Event, EventInput, ItemInput, Rejected, ScheduleItem, format_date, format_datetime,
};

type Reply = (StatusCode, Json<Value>);

fn event_json(e: &Event) -> Value {
    json!({
        "id": e.id,
        "name": e.name,
        "description": e.description,
        "location": e.location,
        "starts_on": format_date(e.starts_on),
        "ends_on": format_date(e.ends_on),
        "version": e.version,
    })
}

fn item_json(i: &ScheduleItem) -> Value {
    json!({
        "id": i.id,
        "event_id": i.event_id,
        "title": i.title,
        "starts_at": format_datetime(i.starts_at),
        "ends_at": i.ends_at.map(format_datetime),
        "location": i.location,
        "notes": i.notes,
        "version": i.version,
    })
}

fn schedule_json(event: &Event, items: &[ScheduleItem]) -> Value {
    json!({
        "event": event_json(event),
        "items": items.iter().map(item_json).collect::<Vec<_>>(),
    })
}

fn rejected(r: Rejected) -> Reply {
    let (status, error, code, current) = match r {
        Rejected::Invalid(why) => (StatusCode::BAD_REQUEST, why, "invalid", None),
        Rejected::NotFound(why) => (StatusCode::NOT_FOUND, why.to_string(), "not-found", None),
        Rejected::EventConflict(e) => (
            StatusCode::CONFLICT,
            "Someone else changed this event while you were editing it.".to_string(),
            "conflict",
            Some(event_json(&e)),
        ),
        Rejected::ItemConflict(i) => (
            StatusCode::CONFLICT,
            "Someone else changed this item while you were editing it.".to_string(),
            "conflict",
            Some(item_json(&i)),
        ),
        Rejected::ScheduleConflict(e, items) => (
            StatusCode::CONFLICT,
            "The schedule changed since you looked, so nothing was moved. Check it and try again."
                .to_string(),
            "conflict",
            Some(schedule_json(&e, &items)),
        ),
    };
    let mut body = json!({ "error": error, "code": code });
    if let Some(current) = current {
        body["current"] = current;
    }
    (status, Json(body))
}

fn reply<T>(
    outcome: std::result::Result<T, Rejected>,
    status: StatusCode,
    to_json: impl FnOnce(T) -> Value,
) -> Reply {
    match outcome {
        Ok(v) => (status, Json(to_json(v))),
        Err(r) => rejected(r),
    }
}

#[derive(Deserialize)]
struct EventBody {
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    location: String,
    starts_on: String,
    ends_on: String,
    /// The version the edit was made from. Only an update needs it.
    version: Option<u64>,
}

impl EventBody {
    fn input(self) -> (EventInput, Option<u64>) {
        let input = EventInput {
            name: self.name,
            description: self.description,
            location: self.location,
            starts_on: self.starts_on,
            ends_on: self.ends_on,
        };
        (input, self.version)
    }
}

#[derive(Deserialize)]
struct ItemBody {
    title: String,
    starts_at: String,
    #[serde(default)]
    ends_at: Option<String>,
    #[serde(default)]
    location: String,
    #[serde(default)]
    notes: String,
    /// The version the edit was made from. Only an update needs it.
    version: Option<u64>,
}

impl ItemBody {
    fn input(self) -> (ItemInput, Option<u64>) {
        let input = ItemInput {
            title: self.title,
            starts_at: self.starts_at,
            ends_at: self.ends_at,
            location: self.location,
            notes: self.notes,
        };
        (input, self.version)
    }
}

fn version_missing() -> Reply {
    rejected(Rejected::Invalid(
        "Send the version the change was made from.".to_string(),
    ))
}

path_param!(event_id: u64 else not_found);
path_param!(item_id: u64 else not_found);

/// Every event with its number of items, earliest first.
#[route(GET)]
async fn list(cx: &Cx) -> Result<Json<Value>> {
    let events = events::list_events(&mut db(cx)).await?;
    Ok(Json(Value::Array(
        events
            .iter()
            .map(|(e, count)| {
                let mut v = event_json(e);
                v["item_count"] = json!(count);
                v
            })
            .collect(),
    )))
}

#[route(POST)]
async fn create(cx: &Cx, Json(body): Json<EventBody>) -> Result<Reply> {
    let (input, _) = body.input();
    let outcome = events::create_event(&mut db(cx), &input).await?;
    Ok(reply(outcome, StatusCode::CREATED, |e| event_json(&e)))
}

/// One event and its schedule, in order.
#[route(GET "./{event_id}")]
async fn show(cx: &Cx) -> Result<Reply> {
    let id = *event_id(cx)?;
    let outcome = events::event_with_items(&mut db(cx), id).await?;
    Ok(reply(outcome, StatusCode::OK, |(e, items)| {
        schedule_json(&e, &items)
    }))
}

#[route(PUT "./{event_id}")]
async fn update(cx: &Cx, Json(body): Json<EventBody>) -> Result<Reply> {
    let id = *event_id(cx)?;
    let (input, version) = body.input();
    let Some(version) = version else {
        return Ok(version_missing());
    };
    let outcome = events::update_event(&mut db(cx), id, version, &input).await?;
    Ok(reply(outcome, StatusCode::OK, |e| event_json(&e)))
}

/// Deletes the event and its whole schedule.
#[route(DELETE "./{event_id}")]
async fn delete(cx: &Cx) -> Result<Reply> {
    let id = *event_id(cx)?;
    let outcome = events::delete_event(&mut db(cx), id).await?;
    Ok(reply(outcome, StatusCode::OK, |()| json!({ "ok": true })))
}

#[route(POST "./{event_id}/items")]
async fn create_item(cx: &Cx, Json(body): Json<ItemBody>) -> Result<Reply> {
    let id = *event_id(cx)?;
    let (input, _) = body.input();
    let outcome = events::create_item(&mut db(cx), id, &input).await?;
    Ok(reply(outcome, StatusCode::CREATED, |i| item_json(&i)))
}

#[route(PUT "./{event_id}/items/{item_id}")]
async fn update_item(cx: &Cx, Json(body): Json<ItemBody>) -> Result<Reply> {
    let event = *event_id(cx)?;
    let item = *item_id(cx)?;
    let (input, version) = body.input();
    let Some(version) = version else {
        return Ok(version_missing());
    };
    let outcome = events::update_item(&mut db(cx), event, item, version, &input).await?;
    Ok(reply(outcome, StatusCode::OK, |i| item_json(&i)))
}

#[route(DELETE "./{event_id}/items/{item_id}")]
async fn delete_item(cx: &Cx) -> Result<Reply> {
    let event = *event_id(cx)?;
    let item = *item_id(cx)?;
    let outcome = events::delete_item(&mut db(cx), event, item).await?;
    Ok(reply(outcome, StatusCode::OK, |()| json!({ "ok": true })))
}

#[derive(Deserialize)]
struct ShiftBody {
    from: String,
    minutes: i64,
    /// Every item the client saw it would move, with the version it saw.
    items: Vec<SeenItem>,
}

#[derive(Deserialize)]
struct SeenItem {
    id: u64,
    version: u64,
}

/// Moves every item from `from` on by `minutes`, as when the plan runs late.
/// `409` with the current schedule if the items that would move are not the
/// ones in `items`.
#[route(POST "./{event_id}/shift")]
async fn shift(cx: &Cx, Json(body): Json<ShiftBody>) -> Result<Reply> {
    let id = *event_id(cx)?;
    let seen: Vec<(u64, u64)> = body.items.iter().map(|i| (i.id, i.version)).collect();
    let outcome = events::shift_items(&mut db(cx), id, &body.from, body.minutes, &seen).await?;
    Ok(reply(outcome, StatusCode::OK, |(e, items)| {
        schedule_json(&e, &items)
    }))
}
