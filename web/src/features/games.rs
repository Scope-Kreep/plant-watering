//! Players, game sessions, bets and drinks.
//!
//! Only events are stored. Every statistic is computed from the history, so a new
//! game can reuse these tables by adding an entry to [`GAMES`].

use std::collections::HashMap;

use jiff::Timestamp;
use toasty::Db;
use topcoat::Result;

/// A game listed on the games page.
pub struct Game {
    /// Stored in [`GameSession::game`]. Never change it once sessions exist.
    pub slug: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub path: &'static str,
    /// The values a bet and a winner may take.
    pub choices: &'static [&'static str],
}

pub const GAMES: &[Game] = &[Game {
    slug: "horse-race",
    title: "Horse Race",
    description: "Four aces race up a track of face-down cards. Back a suit and hand out sips when it wins.",
    path: "/games/horse-race",
    choices: &["hearts", "spades", "diamonds", "clubs"],
}];

pub fn game(slug: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.slug == slug)
}

pub const NAME_MAX_CHARS: usize = 24;
pub const MAX_BET: u32 = 99;
pub const MAX_PLAYERS_PER_SESSION: usize = 12;

#[derive(Debug, toasty::Model)]
pub struct Player {
    #[key]
    #[auto]
    pub id: u64,

    pub name: String,
    /// Lowercased name, so names are unique regardless of case. A deleted player
    /// gets a key no real name can have, which frees the name for reuse.
    #[unique]
    pub name_key: String,
    #[default(jiff::Timestamp::now())]
    pub created_at: Timestamp,
    /// Set when the player is deleted. The history stays, so other players'
    /// statistics do not change.
    pub deleted_at: Option<Timestamp>,
}

#[derive(Debug, toasty::Model)]
pub struct GameSession {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub game: String,
    pub winner: String,
    #[default(jiff::Timestamp::now())]
    pub created_at: Timestamp,
}

#[derive(Debug, toasty::Model)]
pub struct Bet {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub session_id: u64,
    #[index]
    pub player_id: u64,
    pub choice: String,
    pub amount: u32,
    pub won: bool,
}

#[derive(Debug, toasty::Model)]
pub struct Drink {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub session_id: u64,
    pub giver_id: u64,
    pub receiver_id: u64,
    pub sips: u32,
}

/// Why a request from a player or game was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Rejected {
    NameEmpty,
    NameTooLong,
    NameTaken,
    PlayerNotFound,
    Invalid(&'static str),
}

impl Rejected {
    pub fn code(&self) -> &'static str {
        match self {
            Rejected::NameEmpty => "name-empty",
            Rejected::NameTooLong => "name-too-long",
            Rejected::NameTaken => "name-taken",
            Rejected::PlayerNotFound => "player-not-found",
            Rejected::Invalid(_) => "invalid",
        }
    }

    pub fn message(&self) -> String {
        match self {
            Rejected::NameEmpty => "Enter a name.".to_string(),
            Rejected::NameTooLong => format!("Names can be at most {NAME_MAX_CHARS} characters."),
            Rejected::NameTaken => "A player with that name already exists.".to_string(),
            Rejected::PlayerNotFound => "That player no longer exists.".to_string(),
            Rejected::Invalid(why) => (*why).to_string(),
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Some(match code {
            "name-empty" => Rejected::NameEmpty,
            "name-too-long" => Rejected::NameTooLong,
            "name-taken" => Rejected::NameTaken,
            "player-not-found" => Rejected::PlayerNotFound,
            _ => return None,
        })
    }
}

/// Trims a name and returns it with its case-insensitive key.
fn clean_name(raw: &str) -> std::result::Result<(String, String), Rejected> {
    let name = raw
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>();
    if name.is_empty() {
        return Err(Rejected::NameEmpty);
    }
    if name.chars().count() > NAME_MAX_CHARS {
        return Err(Rejected::NameTooLong);
    }
    let key = name.to_lowercase();
    Ok((name, key))
}

/// The key of a deleted player. It starts with a control character, which
/// [`clean_name`] never lets through, so it cannot clash with a real name.
fn deleted_key(id: u64) -> String {
    format!("\u{7f}deleted:{id}")
}

pub async fn active_players(db: &mut Db) -> Result<Vec<Player>> {
    let mut players = Player::filter(Player::fields().deleted_at().is_none())
        .exec(db)
        .await?;
    players.sort_by(|a, b| a.name_key.cmp(&b.name_key));
    Ok(players)
}

async fn active_player(db: &mut Db, id: u64) -> Result<Option<Player>> {
    let player = Player::filter(
        Player::fields()
            .id()
            .eq(id)
            .and(Player::fields().deleted_at().is_none()),
    )
    .first()
    .exec(db)
    .await?;
    Ok(player)
}

async fn player_by_key(db: &mut Db, key: &str) -> Result<Option<Player>> {
    let player = Player::filter_by_name_key(key.to_string())
        .first()
        .exec(db)
        .await?;
    Ok(player)
}

/// Whether a new player was made or one with the same name already existed.
pub enum Created {
    New(Player),
    Existing(Player),
}

pub async fn create_player(
    db: &mut Db,
    raw: &str,
) -> Result<std::result::Result<Created, Rejected>> {
    let (name, key) = match clean_name(raw) {
        Ok(v) => v,
        Err(e) => return Ok(Err(e)),
    };
    if let Some(existing) = player_by_key(db, &key).await? {
        return Ok(Ok(Created::Existing(existing)));
    }
    let player = toasty::create!(Player {
        name,
        name_key: key,
    })
    .exec(db)
    .await?;
    Ok(Ok(Created::New(player)))
}

pub async fn rename_player(
    db: &mut Db,
    id: u64,
    raw: &str,
) -> Result<std::result::Result<(), Rejected>> {
    let (name, key) = match clean_name(raw) {
        Ok(v) => v,
        Err(e) => return Ok(Err(e)),
    };
    let Some(mut player) = active_player(db, id).await? else {
        return Ok(Err(Rejected::PlayerNotFound));
    };
    if let Some(other) = player_by_key(db, &key).await?
        && other.id != id
    {
        return Ok(Err(Rejected::NameTaken));
    }
    player.update().name(name).name_key(key).exec(db).await?;
    Ok(Ok(()))
}

pub async fn delete_player(db: &mut Db, id: u64) -> Result<std::result::Result<(), Rejected>> {
    let Some(mut player) = active_player(db, id).await? else {
        return Ok(Err(Rejected::PlayerNotFound));
    };
    player
        .update()
        .name_key(deleted_key(id))
        .deleted_at(Some(Timestamp::now()))
        .exec(db)
        .await?;
    Ok(Ok(()))
}

pub struct NewBet {
    pub player_id: u64,
    pub choice: String,
    pub amount: u32,
}

/// Stores a finished game with its bets and returns the session id.
pub async fn record_session(
    db: &mut Db,
    game_slug: &str,
    winner: &str,
    bets: &[NewBet],
) -> Result<std::result::Result<u64, Rejected>> {
    let Some(game) = game(game_slug) else {
        return Ok(Err(Rejected::Invalid("Unknown game.")));
    };
    if !game.choices.contains(&winner) {
        return Ok(Err(Rejected::Invalid("Unknown winner.")));
    }
    if bets.is_empty() || bets.len() > MAX_PLAYERS_PER_SESSION {
        return Ok(Err(Rejected::Invalid("Wrong number of bets.")));
    }
    let active: Vec<u64> = active_players(db).await?.iter().map(|p| p.id).collect();
    for (i, bet) in bets.iter().enumerate() {
        if !active.contains(&bet.player_id) {
            return Ok(Err(Rejected::PlayerNotFound));
        }
        if bets[..i].iter().any(|b| b.player_id == bet.player_id) {
            return Ok(Err(Rejected::Invalid(
                "A player can only bet once per game.",
            )));
        }
        if !game.choices.contains(&bet.choice.as_str()) {
            return Ok(Err(Rejected::Invalid("Unknown choice.")));
        }
        if !(1..=MAX_BET).contains(&bet.amount) {
            return Ok(Err(Rejected::Invalid("Bets must be between 1 and 99.")));
        }
    }

    let mut tx = db.transaction().await?;
    let session = toasty::create!(GameSession {
        game: game.slug.to_string(),
        winner: winner.to_string(),
    })
    .exec(&mut tx)
    .await?;
    for bet in bets {
        toasty::create!(Bet {
            session_id: session.id,
            player_id: bet.player_id,
            choice: bet.choice.clone(),
            amount: bet.amount,
            won: bet.choice == winner,
        })
        .exec(&mut tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Ok(session.id))
}

pub struct NewDrink {
    pub giver_id: u64,
    pub receiver_id: u64,
    pub sips: u32,
}

/// Replaces every drink in a session. Saving again after the give-out is
/// changed overwrites the earlier result instead of adding to it.
pub async fn replace_drinks(
    db: &mut Db,
    session_id: u64,
    drinks: &[NewDrink],
) -> Result<std::result::Result<(), Rejected>> {
    if GameSession::filter_by_id(session_id)
        .first()
        .exec(db)
        .await?
        .is_none()
    {
        return Ok(Err(Rejected::Invalid("Unknown session.")));
    }
    let bets = Bet::filter_by_session_id(session_id).exec(db).await?;

    // A winner may give out at most twice their bet, and only to others in the game.
    let mut left: HashMap<u64, u32> = bets
        .iter()
        .filter(|b| b.won)
        .map(|b| (b.player_id, b.amount * 2))
        .collect();
    for d in drinks {
        if d.sips == 0 || d.giver_id == d.receiver_id {
            return Ok(Err(Rejected::Invalid("Invalid drink.")));
        }
        if !bets.iter().any(|b| b.player_id == d.receiver_id) {
            return Ok(Err(Rejected::Invalid(
                "Drinks can only go to players in the game.",
            )));
        }
        let Some(budget) = left.get_mut(&d.giver_id) else {
            return Ok(Err(Rejected::Invalid("Only winners give out drinks.")));
        };
        let Some(rest) = budget.checked_sub(d.sips) else {
            return Ok(Err(Rejected::Invalid(
                "A winner gave out more than they won.",
            )));
        };
        *budget = rest;
    }

    let mut tx = db.transaction().await?;
    Drink::filter_by_session_id(session_id)
        .delete()
        .exec(&mut tx)
        .await?;
    for d in drinks {
        toasty::create!(Drink {
            session_id,
            giver_id: d.giver_id,
            receiver_id: d.receiver_id,
            sips: d.sips,
        })
        .exec(&mut tx)
        .await?;
    }
    tx.commit().await?;
    Ok(Ok(()))
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub player_id: u64,
    pub name: String,
    pub played: u32,
    pub wins: u32,
    pub sips_given: u32,
    pub sips_drunk: u32,
}

impl Line {
    pub fn win_rate(&self) -> String {
        if self.played == 0 {
            "—".to_string()
        } else {
            format!(
                "{:.0}%",
                f64::from(self.wins) / f64::from(self.played) * 100.0
            )
        }
    }
}

pub struct Table {
    pub sessions: u32,
    pub sips: u32,
    pub lines: Vec<Line>,
}

pub struct GameTable {
    pub game: &'static Game,
    pub table: Table,
}

pub struct Stats {
    pub total: Table,
    pub per_game: Vec<GameTable>,
}

/// Statistics for active players, computed from every stored session.
pub async fn stats(db: &mut Db) -> Result<Stats> {
    let players = active_players(db).await?;
    let sessions = GameSession::all().exec(db).await?;
    let bets = Bet::all().exec(db).await?;
    let drinks = Drink::all().exec(db).await?;

    let game_of: HashMap<u64, &str> = sessions.iter().map(|s| (s.id, s.game.as_str())).collect();

    let build = |only: Option<&str>| -> Table {
        let in_scope = |session_id: u64| {
            only.is_none_or(|g| game_of.get(&session_id).is_some_and(|s| *s == g))
        };
        let mut lines: Vec<Line> = players
            .iter()
            .map(|p| Line {
                player_id: p.id,
                name: p.name.clone(),
                ..Line::default()
            })
            .collect();
        let mut index: HashMap<u64, usize> = HashMap::new();
        for (i, l) in lines.iter().enumerate() {
            index.insert(l.player_id, i);
        }
        for b in bets.iter().filter(|b| in_scope(b.session_id)) {
            if let Some(&i) = index.get(&b.player_id) {
                lines[i].played += 1;
                lines[i].wins += u32::from(b.won);
            }
        }
        let mut sips = 0;
        for d in drinks.iter().filter(|d| in_scope(d.session_id)) {
            sips += d.sips;
            if let Some(&i) = index.get(&d.giver_id) {
                lines[i].sips_given += d.sips;
            }
            if let Some(&i) = index.get(&d.receiver_id) {
                lines[i].sips_drunk += d.sips;
            }
        }
        lines.sort_by(|a, b| {
            b.wins
                .cmp(&a.wins)
                .then(b.sips_given.cmp(&a.sips_given))
                .then(a.played.cmp(&b.played))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        Table {
            sessions: sessions
                .iter()
                .filter(|s| only.is_none_or(|g| s.game == g))
                .count() as u32,
            sips,
            lines,
        }
    };

    let total = build(None);
    let per_game = GAMES
        .iter()
        .map(|game| GameTable {
            game,
            table: build(Some(game.slug)),
        })
        .collect();
    Ok(Stats { total, per_game })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_trimmed_and_keyed_case_insensitively() {
        assert_eq!(
            clean_name("  Ola   Nordmann "),
            Ok(("Ola Nordmann".to_string(), "ola nordmann".to_string()))
        );
        assert_eq!(
            clean_name("ÆRLIG"),
            Ok(("ÆRLIG".to_string(), "ærlig".to_string()))
        );
    }

    #[test]
    fn bad_names_are_rejected() {
        assert_eq!(clean_name("   "), Err(Rejected::NameEmpty));
        assert_eq!(clean_name(&"x".repeat(25)), Err(Rejected::NameTooLong));
    }

    #[test]
    fn deleted_keys_never_match_a_name() {
        let key = deleted_key(7);
        assert!(clean_name(&key).map(|(_, k)| k != key).unwrap_or(true));
    }
}
