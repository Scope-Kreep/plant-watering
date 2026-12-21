//! Events, such as a trip, and the schedule of each.
//!
//! Several people edit the same plan at once, so every event and schedule item
//! has a `version`. A change must name the version it was made from; if someone
//! else saved in between, it is refused with the current state instead of
//! silently overwriting their change. Writes are serialized by [`WRITE`], so the
//! check and the write cannot interleave with another request's.
//!
//! Times are wall-clock times at the event, without a time zone, as a group
//! reads them off a printed plan.

use std::collections::HashMap;

use jiff::civil::{Date, DateTime};
use jiff::{SignedDuration, Span, Timestamp};
use toasty::Db;
use tokio::sync::Mutex;
use topcoat::Result;

pub const NAME_MAX_CHARS: usize = 80;
pub const TITLE_MAX_CHARS: usize = 120;
pub const LOCATION_MAX_CHARS: usize = 120;
pub const TEXT_MAX_CHARS: usize = 2000;
pub const MAX_EVENTS: usize = 200;
pub const MAX_ITEMS_PER_EVENT: usize = 500;
/// The longest an event may last, from its first day to its last.
pub const MAX_EVENT_DAYS: i64 = 366;
/// The most one shift may move the schedule, a week either way.
pub const MAX_SHIFT_MINUTES: i64 = 7 * 24 * 60;
/// Dates outside these years are refused, which also keeps every shift far
/// from the limits of the date types.
const FIRST_YEAR: i16 = 2000;
const LAST_YEAR: i16 = 2100;

/// Held for every write, so a version check and the write it allows happen
/// as one step.
static WRITE: Mutex<()> = Mutex::const_new(());

#[derive(Debug, toasty::Model)]
pub struct Event {
    #[key]
    #[auto]
    pub id: u64,

    pub name: String,
    pub description: String,
    pub location: String,
    pub starts_on: Date,
    pub ends_on: Date,
    /// Goes up by one on every change to the event itself.
    pub version: u64,
    #[default(jiff::Timestamp::now())]
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
pub struct ScheduleItem {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub event_id: u64,
    pub title: String,
    pub starts_at: DateTime,
    /// `None` for something that happens at a point in time, like a departure.
    pub ends_at: Option<DateTime>,
    pub location: String,
    pub notes: String,
    /// Goes up by one on every change to the item, including a shift.
    pub version: u64,
    #[default(jiff::Timestamp::now())]
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Why a change was refused.
#[derive(Debug)]
pub enum Rejected {
    Invalid(String),
    NotFound(&'static str),
    /// Someone else saved the event first. Holds the event as it is now.
    EventConflict(Event),
    /// Someone else saved the item first. Holds the item as it is now.
    ItemConflict(ScheduleItem),
    /// The items a shift would move are not the ones the client saw. Holds
    /// the event and its schedule as they are now.
    ScheduleConflict(Event, Vec<ScheduleItem>),
}

fn invalid<T>(why: impl Into<String>) -> std::result::Result<T, Rejected> {
    Err(Rejected::Invalid(why.into()))
}

/// What a request sends for an event, before it is checked.
pub struct EventInput {
    pub name: String,
    pub description: String,
    pub location: String,
    pub starts_on: String,
    pub ends_on: String,
}

/// What a request sends for a schedule item, before it is checked.
pub struct ItemInput {
    pub title: String,
    pub starts_at: String,
    pub ends_at: Option<String>,
    pub location: String,
    pub notes: String,
}

#[derive(Debug, PartialEq, Eq)]
struct EventFields {
    name: String,
    description: String,
    location: String,
    starts_on: Date,
    ends_on: Date,
}

#[derive(Debug, PartialEq, Eq)]
struct ItemFields {
    title: String,
    starts_at: DateTime,
    ends_at: Option<DateTime>,
    location: String,
    notes: String,
}

/// Invisible characters that only hide or reorder text: zero-width spaces,
/// direction marks and overrides, and the byte order mark. The zero-width
/// joiners that build emoji are kept.
fn is_hidden(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

/// One line of text: control and hidden characters are dropped, runs of
/// whitespace become one space, and the ends are trimmed.
fn clean_line(raw: &str) -> String {
    raw.chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|&c| !c.is_control() && !is_hidden(c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Text that may span lines. Line breaks are kept, tabs become spaces, other
/// control and hidden characters are dropped, and trailing spaces and blank
/// lines at the ends are trimmed.
fn clean_text(raw: &str) -> String {
    raw.replace("\r\n", "\n")
        .replace('\r', "\n")
        .lines()
        .map(|line| {
            line.chars()
                .map(|c| if c == '\t' { ' ' } else { c })
                .filter(|&c| !c.is_control() && !is_hidden(c))
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim_matches(|c: char| c == '\n' || c == ' ')
        .to_string()
}

fn check_length(
    label: &str,
    value: &str,
    max: usize,
    required: bool,
) -> std::result::Result<(), Rejected> {
    if required && value.is_empty() {
        return invalid(format!("Enter a {}.", label.to_lowercase()));
    }
    if value.chars().count() > max {
        return invalid(format!("{label} can be at most {max} characters."));
    }
    Ok(())
}

fn in_range(date: Date) -> bool {
    (FIRST_YEAR..=LAST_YEAR).contains(&date.year())
}

/// Whether `s` has exactly the digits and separators of `pattern`, where `9`
/// stands for any ASCII digit.
fn shaped_like(s: &str, pattern: &str) -> bool {
    s.len() == pattern.len()
        && s.bytes().zip(pattern.bytes()).all(|(c, p)| match p {
            b'9' => c.is_ascii_digit(),
            _ => c == p,
        })
}

/// Reads a date written `YYYY-MM-DD`.
fn parse_date(label: &str, raw: &str) -> std::result::Result<Date, Rejected> {
    let raw = raw.trim();
    let date = shaped_like(raw, "9999-99-99")
        .then(|| Date::strptime("%Y-%m-%d", raw).ok())
        .flatten();
    match date {
        Some(d) if in_range(d) => Ok(d),
        Some(_) => invalid(format!(
            "{label} must be between {FIRST_YEAR} and {LAST_YEAR}."
        )),
        None => invalid(format!("{label} is not a valid date.")),
    }
}

/// Reads a time written `YYYY-MM-DDTHH:MM`, as a `datetime-local` input sends
/// it. Seconds, if sent, are dropped: the plan is to the minute.
fn parse_datetime(label: &str, raw: &str) -> std::result::Result<DateTime, Rejected> {
    let raw = raw.trim();
    let time = if shaped_like(raw, "9999-99-99T99:99:99") {
        DateTime::strptime("%Y-%m-%dT%H:%M:%S", raw)
            .ok()
            .and_then(|t| t.with().second(0).build().ok())
    } else if shaped_like(raw, "9999-99-99T99:99") {
        DateTime::strptime("%Y-%m-%dT%H:%M", raw).ok()
    } else {
        None
    };
    match time {
        Some(t) if in_range(t.date()) => Ok(t),
        Some(_) => invalid(format!(
            "{label} must be between {FIRST_YEAR} and {LAST_YEAR}."
        )),
        None => invalid(format!("{label} is not a valid date and time.")),
    }
}

pub fn format_date(date: Date) -> String {
    date.strftime("%Y-%m-%d").to_string()
}

pub fn format_datetime(time: DateTime) -> String {
    time.strftime("%Y-%m-%dT%H:%M").to_string()
}

fn check_event(input: &EventInput) -> std::result::Result<EventFields, Rejected> {
    let name = clean_line(&input.name);
    check_length("Name", &name, NAME_MAX_CHARS, true)?;
    let location = clean_line(&input.location);
    check_length("Location", &location, LOCATION_MAX_CHARS, false)?;
    let description = clean_text(&input.description);
    check_length("Description", &description, TEXT_MAX_CHARS, false)?;
    let starts_on = parse_date("The first day", &input.starts_on)?;
    let ends_on = parse_date("The last day", &input.ends_on)?;
    if ends_on < starts_on {
        return invalid("The last day cannot be before the first day.");
    }
    let latest = starts_on
        .checked_add(Span::new().days(MAX_EVENT_DAYS))
        .map_err(|_| Rejected::Invalid("The dates are out of range.".into()))?;
    if ends_on > latest {
        return invalid(format!("An event can last at most {MAX_EVENT_DAYS} days."));
    }
    Ok(EventFields {
        name,
        description,
        location,
        starts_on,
        ends_on,
    })
}

fn check_item(input: &ItemInput) -> std::result::Result<ItemFields, Rejected> {
    let title = clean_line(&input.title);
    check_length("Title", &title, TITLE_MAX_CHARS, true)?;
    let location = clean_line(&input.location);
    check_length("Location", &location, LOCATION_MAX_CHARS, false)?;
    let notes = clean_text(&input.notes);
    check_length("Notes", &notes, TEXT_MAX_CHARS, false)?;
    let starts_at = parse_datetime("The start", &input.starts_at)?;
    let ends_at = match input.ends_at.as_deref().map(str::trim) {
        None | Some("") => None,
        Some(raw) => Some(parse_datetime("The end", raw)?),
    };
    if let Some(end) = ends_at {
        if end <= starts_at {
            return invalid("The end must be after the start.");
        }
        let latest = starts_at
            .checked_add(Span::new().days(MAX_EVENT_DAYS))
            .map_err(|_| Rejected::Invalid("The times are out of range.".into()))?;
        if end > latest {
            return invalid(format!("An item can last at most {MAX_EVENT_DAYS} days."));
        }
    }
    Ok(ItemFields {
        title,
        starts_at,
        ends_at,
        location,
        notes,
    })
}

fn event_fields(e: &Event) -> EventFields {
    EventFields {
        name: e.name.clone(),
        description: e.description.clone(),
        location: e.location.clone(),
        starts_on: e.starts_on,
        ends_on: e.ends_on,
    }
}

fn item_fields(i: &ScheduleItem) -> ItemFields {
    ItemFields {
        title: i.title.clone(),
        starts_at: i.starts_at,
        ends_at: i.ends_at,
        location: i.location.clone(),
        notes: i.notes.clone(),
    }
}

/// Moves a time by whole minutes, or `None` if it would leave the allowed years.
fn shifted(time: DateTime, minutes: i64) -> Option<DateTime> {
    time.checked_add(SignedDuration::from_mins(minutes))
        .ok()
        .filter(|t| in_range(t.date()))
}

/// Orders items by start, then items without an end before those with one,
/// then by end, then by id, so the order never depends on how rows are read.
pub fn sort_items(items: &mut [ScheduleItem]) {
    items.sort_by(|a, b| (a.starts_at, a.ends_at, a.id).cmp(&(b.starts_at, b.ends_at, b.id)));
}

/// Every event with its number of schedule items, earliest first.
pub async fn list_events(db: &mut Db) -> Result<Vec<(Event, usize)>> {
    let mut events = Event::all().exec(db).await?;
    events.sort_by(|a, b| (a.starts_on, a.ends_on, a.id).cmp(&(b.starts_on, b.ends_on, b.id)));
    let mut counts: HashMap<u64, usize> = HashMap::new();
    for item in ScheduleItem::all().exec(db).await? {
        *counts.entry(item.event_id).or_default() += 1;
    }
    Ok(events
        .into_iter()
        .map(|e| {
            let n = counts.get(&e.id).copied().unwrap_or(0);
            (e, n)
        })
        .collect())
}

async fn find_event(db: &mut Db, id: u64) -> Result<Option<Event>> {
    Ok(Event::filter_by_id(id).first().exec(db).await?)
}

async fn find_item(db: &mut Db, event_id: u64, id: u64) -> Result<Option<ScheduleItem>> {
    let item = ScheduleItem::filter_by_id(id).first().exec(db).await?;
    Ok(item.filter(|i| i.event_id == event_id))
}

async fn items_of(db: &mut Db, event_id: u64) -> Result<Vec<ScheduleItem>> {
    let mut items = ScheduleItem::filter_by_event_id(event_id).exec(db).await?;
    sort_items(&mut items);
    Ok(items)
}

const NO_EVENT: Rejected = Rejected::NotFound("That event no longer exists.");
const NO_ITEM: Rejected = Rejected::NotFound("That item no longer exists.");

/// An event and its schedule, in order.
pub async fn event_with_items(
    db: &mut Db,
    id: u64,
) -> Result<std::result::Result<(Event, Vec<ScheduleItem>), Rejected>> {
    let Some(event) = find_event(db, id).await? else {
        return Ok(Err(NO_EVENT));
    };
    let items = items_of(db, id).await?;
    Ok(Ok((event, items)))
}

pub async fn create_event(
    db: &mut Db,
    input: &EventInput,
) -> Result<std::result::Result<Event, Rejected>> {
    let fields = match check_event(input) {
        Ok(f) => f,
        Err(r) => return Ok(Err(r)),
    };
    let _write = WRITE.lock().await;
    if Event::all().exec(db).await?.len() >= MAX_EVENTS {
        return Ok(invalid(format!(
            "There can be at most {MAX_EVENTS} events."
        )));
    }
    let event = toasty::create!(Event {
        name: fields.name,
        description: fields.description,
        location: fields.location,
        starts_on: fields.starts_on,
        ends_on: fields.ends_on,
        version: 1,
        updated_at: Timestamp::now(),
    })
    .exec(db)
    .await?;
    Ok(Ok(event))
}

/// Saves an event that was edited from `version`.
pub async fn update_event(
    db: &mut Db,
    id: u64,
    version: u64,
    input: &EventInput,
) -> Result<std::result::Result<Event, Rejected>> {
    let fields = match check_event(input) {
        Ok(f) => f,
        Err(r) => return Ok(Err(r)),
    };
    let _write = WRITE.lock().await;
    let Some(mut event) = find_event(db, id).await? else {
        return Ok(Err(NO_EVENT));
    };
    // Nothing to change, as when a phone sends a save again because the
    // reply to the first one was lost. Not a conflict, and no new version.
    if event_fields(&event) == fields {
        return Ok(Ok(event));
    }
    if event.version != version {
        return Ok(Err(Rejected::EventConflict(event)));
    }
    event
        .update()
        .name(fields.name)
        .description(fields.description)
        .location(fields.location)
        .starts_on(fields.starts_on)
        .ends_on(fields.ends_on)
        .version(version + 1)
        .updated_at(Timestamp::now())
        .exec(db)
        .await?;
    // Read it back, so the reply is exactly what was stored.
    let Some(event) = find_event(db, id).await? else {
        return Ok(Err(NO_EVENT));
    };
    Ok(Ok(event))
}

/// Deletes an event and its whole schedule.
pub async fn delete_event(db: &mut Db, id: u64) -> Result<std::result::Result<(), Rejected>> {
    let _write = WRITE.lock().await;
    if find_event(db, id).await?.is_none() {
        return Ok(Err(NO_EVENT));
    }
    let mut tx = db.transaction().await?;
    ScheduleItem::filter_by_event_id(id)
        .delete()
        .exec(&mut tx)
        .await?;
    Event::filter_by_id(id).delete().exec(&mut tx).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

pub async fn create_item(
    db: &mut Db,
    event_id: u64,
    input: &ItemInput,
) -> Result<std::result::Result<ScheduleItem, Rejected>> {
    let fields = match check_item(input) {
        Ok(f) => f,
        Err(r) => return Ok(Err(r)),
    };
    let _write = WRITE.lock().await;
    if find_event(db, event_id).await?.is_none() {
        return Ok(Err(NO_EVENT));
    }
    let count = ScheduleItem::filter_by_event_id(event_id)
        .exec(db)
        .await?
        .len();
    if count >= MAX_ITEMS_PER_EVENT {
        return Ok(invalid(format!(
            "An event can have at most {MAX_ITEMS_PER_EVENT} items."
        )));
    }
    let item = toasty::create!(ScheduleItem {
        event_id,
        title: fields.title,
        starts_at: fields.starts_at,
        ends_at: fields.ends_at,
        location: fields.location,
        notes: fields.notes,
        version: 1,
        updated_at: Timestamp::now(),
    })
    .exec(db)
    .await?;
    Ok(Ok(item))
}

/// Saves an item that was edited from `version`.
pub async fn update_item(
    db: &mut Db,
    event_id: u64,
    id: u64,
    version: u64,
    input: &ItemInput,
) -> Result<std::result::Result<ScheduleItem, Rejected>> {
    let fields = match check_item(input) {
        Ok(f) => f,
        Err(r) => return Ok(Err(r)),
    };
    let _write = WRITE.lock().await;
    let Some(mut item) = find_item(db, event_id, id).await? else {
        return Ok(Err(NO_ITEM));
    };
    // As for an event: an unchanged save, such as a retry, is not a conflict.
    if item_fields(&item) == fields {
        return Ok(Ok(item));
    }
    if item.version != version {
        return Ok(Err(Rejected::ItemConflict(item)));
    }
    item.update()
        .title(fields.title)
        .starts_at(fields.starts_at)
        .ends_at(fields.ends_at)
        .location(fields.location)
        .notes(fields.notes)
        .version(version + 1)
        .updated_at(Timestamp::now())
        .exec(db)
        .await?;
    let Some(item) = find_item(db, event_id, id).await? else {
        return Ok(Err(NO_ITEM));
    };
    Ok(Ok(item))
}

pub async fn delete_item(
    db: &mut Db,
    event_id: u64,
    id: u64,
) -> Result<std::result::Result<(), Rejected>> {
    let _write = WRITE.lock().await;
    if find_item(db, event_id, id).await?.is_none() {
        return Ok(Err(NO_ITEM));
    }
    ScheduleItem::filter_by_id(id).delete().exec(db).await?;
    Ok(Ok(()))
}

/// Moves every item that starts at or after `from` by `minutes`, as when the
/// whole plan runs late. Returns the event with its new schedule.
///
/// `expected` is the `(id, version)` of every item the client saw it would
/// move. If the items that would move now differ in any way, nothing moves
/// and the current schedule is returned instead. So a shift sent twice, by a
/// retry or by two people at once, moves the plan once.
pub async fn shift_items(
    db: &mut Db,
    event_id: u64,
    from: &str,
    minutes: i64,
    expected: &[(u64, u64)],
) -> Result<std::result::Result<(Event, Vec<ScheduleItem>), Rejected>> {
    let from = match parse_datetime("The time to shift from", from) {
        Ok(t) => t,
        Err(r) => return Ok(Err(r)),
    };
    // `unsigned_abs`, since `abs` overflows on `i64::MIN`.
    if minutes == 0 || minutes.unsigned_abs() > MAX_SHIFT_MINUTES.unsigned_abs() {
        return Ok(invalid(format!(
            "Shift by 1 to {MAX_SHIFT_MINUTES} minutes, earlier or later."
        )));
    }
    let _write = WRITE.lock().await;
    let Some(event) = find_event(db, event_id).await? else {
        return Ok(Err(NO_EVENT));
    };
    let items = items_of(db, event_id).await?;
    let mut moving: Vec<(u64, u64)> = items
        .iter()
        .filter(|i| i.starts_at >= from)
        .map(|i| (i.id, i.version))
        .collect();
    let mut expected = expected.to_vec();
    moving.sort_unstable();
    expected.sort_unstable();
    if moving != expected {
        return Ok(Err(Rejected::ScheduleConflict(event, items)));
    }
    let mut moves = Vec::new();
    for item in items {
        if item.starts_at < from {
            continue;
        }
        let starts_at = shifted(item.starts_at, minutes);
        let ends_at = item.ends_at.map(|end| shifted(end, minutes));
        let (Some(starts_at), None | Some(Some(_))) = (starts_at, ends_at) else {
            return Ok(invalid("That would move an item out of the allowed years."));
        };
        moves.push((item, starts_at, ends_at.flatten()));
    }

    let now = Timestamp::now();
    let mut tx = db.transaction().await?;
    for (mut item, starts_at, ends_at) in moves {
        let version = item.version + 1;
        item.update()
            .starts_at(starts_at)
            .ends_at(ends_at)
            .version(version)
            .updated_at(now)
            .exec(&mut tx)
            .await?;
    }
    tx.commit().await?;
    let items = items_of(db, event_id).await?;
    Ok(Ok((event, items)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn event_input(name: &str, starts_on: &str, ends_on: &str) -> EventInput {
        EventInput {
            name: name.into(),
            description: String::new(),
            location: String::new(),
            starts_on: starts_on.into(),
            ends_on: ends_on.into(),
        }
    }

    fn item_input(title: &str, starts_at: &str, ends_at: Option<&str>) -> ItemInput {
        ItemInput {
            title: title.into(),
            starts_at: starts_at.into(),
            ends_at: ends_at.map(Into::into),
            location: String::new(),
            notes: String::new(),
        }
    }

    fn message(r: Rejected) -> String {
        match r {
            Rejected::Invalid(m) => m,
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn lines_are_collapsed_and_text_keeps_its_line_breaks() {
        assert_eq!(
            clean_line("  Dinner \t at\n the\u{0} buffet "),
            "Dinner at the buffet"
        );
        assert_eq!(
            clean_text("\r\n  Bring:\r\n\t- passport  \r\n- cash\u{7}\n\n"),
            "Bring:\n - passport\n- cash"
        );
        assert_eq!(clean_text(" \n \n"), "");
        // Hidden characters go before whitespace is collapsed, so they leave
        // no stray space and cannot make a name that looks empty.
        assert_eq!(clean_line("\u{0} Trip\u{200B}"), "Trip");
        assert_eq!(clean_line("\u{200B}\u{202E}\u{FEFF}"), "");
        assert_eq!(
            clean_line("Family 👨\u{200D}👩\u{200D}👧"),
            "Family 👨\u{200D}👩\u{200D}👧"
        );
    }

    #[test]
    fn dates_must_be_written_in_full() {
        assert_eq!(parse_date("D", "2027-03-14").ok(), Some(date(2027, 3, 14)));
        assert_eq!(
            parse_date("D", " 2027-03-14 ").ok(),
            Some(date(2027, 3, 14))
        );
        for bad in [
            "2027-3-14",
            "2027-02-30",
            "14.03.2027",
            "2027-03-14T10:00",
            "",
            "+2027-03-14",
        ] {
            assert!(parse_date("D", bad).is_err(), "{bad:?} was accepted");
        }
        assert!(parse_date("D", "1999-12-31").is_err());
        assert!(parse_date("D", "2101-01-01").is_err());
    }

    #[test]
    fn times_are_read_to_the_minute() {
        let t = date(2027, 3, 14).at(14, 30, 0, 0);
        assert_eq!(parse_datetime("T", "2027-03-14T14:30").ok(), Some(t));
        assert_eq!(parse_datetime("T", "2027-03-14T14:30:59").ok(), Some(t));
        for bad in [
            "2027-03-14 14:30",
            "2027-03-14T24:00",
            "2027-03-14T14:30Z",
            "2027-03-14",
            "2027-03-14T14:30:5",
            "2027-03-14T14:30:99",
        ] {
            assert!(parse_datetime("T", bad).is_err(), "{bad:?} was accepted");
        }
        assert_eq!(format_datetime(t), "2027-03-14T14:30");
        assert_eq!(format_date(t.date()), "2027-03-14");
    }

    #[test]
    fn events_need_a_name_and_days_in_order() {
        let ok = check_event(&event_input("  Ferry  trip ", "2027-03-14", "2027-03-16")).unwrap();
        assert_eq!(ok.name, "Ferry trip");
        assert!(check_event(&event_input("Day trip", "2027-03-14", "2027-03-14")).is_ok());
        assert_eq!(
            message(check_event(&event_input(" ", "2027-03-14", "2027-03-16")).unwrap_err()),
            "Enter a name."
        );
        assert_eq!(
            message(check_event(&event_input("Trip", "2027-03-16", "2027-03-14")).unwrap_err()),
            "The last day cannot be before the first day."
        );
        assert!(
            check_event(&event_input(
                &"x".repeat(NAME_MAX_CHARS),
                "2027-03-14",
                "2027-03-14"
            ))
            .is_ok()
        );
        assert!(
            check_event(&event_input(
                &"x".repeat(NAME_MAX_CHARS + 1),
                "2027-03-14",
                "2027-03-14"
            ))
            .is_err()
        );
        // 2028 is a leap year: 366 days from 2028-01-01 is 2029-01-01.
        assert!(check_event(&event_input("Year", "2028-01-01", "2029-01-01")).is_ok());
        assert!(check_event(&event_input("Year", "2028-01-01", "2029-01-02")).is_err());
    }

    #[test]
    fn items_need_a_title_and_an_end_after_the_start() {
        let ok = check_item(&item_input("Boarding", "2027-03-14T13:00", Some(""))).unwrap();
        assert_eq!(ok.ends_at, None);
        let overnight = check_item(&item_input(
            "Party",
            "2027-03-14T22:00",
            Some("2027-03-15T02:00"),
        ))
        .unwrap();
        assert_eq!(overnight.ends_at, Some(date(2027, 3, 15).at(2, 0, 0, 0)));
        assert_eq!(
            message(
                check_item(&item_input(
                    "Dinner",
                    "2027-03-14T19:00",
                    Some("2027-03-14T19:00")
                ))
                .unwrap_err()
            ),
            "The end must be after the start."
        );
        assert_eq!(
            message(check_item(&item_input("", "2027-03-14T19:00", None)).unwrap_err()),
            "Enter a title."
        );
        assert!(
            check_item(&item_input(
                "Long",
                "2027-01-01T10:00",
                Some("2028-01-02T10:00")
            ))
            .is_ok()
        );
        assert!(
            check_item(&item_input(
                "Long",
                "2027-01-01T10:00",
                Some("2028-01-02T10:01")
            ))
            .is_err()
        );
    }

    #[test]
    fn shifts_cross_midnight_and_stop_at_the_allowed_years() {
        let late = date(2027, 12, 31).at(23, 30, 0, 0);
        assert_eq!(shifted(late, 45), Some(date(2028, 1, 1).at(0, 15, 0, 0)));
        assert_eq!(shifted(late, -90), Some(date(2027, 12, 31).at(22, 0, 0, 0)));
        assert_eq!(shifted(date(2100, 12, 31).at(23, 0, 0, 0), 120), None);
    }

    #[test]
    fn items_sort_by_start_then_open_ended_first() {
        let at = |h| date(2027, 3, 14).at(h, 0, 0, 0);
        let item = |id, start, end| ScheduleItem {
            id,
            event_id: 1,
            title: String::new(),
            starts_at: start,
            ends_at: end,
            location: String::new(),
            notes: String::new(),
            version: 1,
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
        };
        let mut items = vec![
            item(1, at(12), Some(at(14))),
            item(2, at(12), None),
            item(3, at(9), Some(at(10))),
            item(4, at(12), Some(at(13))),
        ];
        sort_items(&mut items);
        let ids: Vec<u64> = items.iter().map(|i| i.id).collect();
        assert_eq!(ids, [3, 2, 4, 1]);
    }
}
