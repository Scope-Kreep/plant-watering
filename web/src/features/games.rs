//! Players, game sessions, bets, drinks and penalties.
//!
//! Only events are stored. Every statistic is computed from the history, so a new
//! game can reuse these tables by adding an entry to [`GAMES`].

use std::collections::HashMap;

use jiff::Timestamp;
use toasty::Db;
use toasty::db::Transaction;
use topcoat::Result;

/// A game listed on the games page.
pub struct Game {
    /// Stored in [`GameSession::game`]. Never change it once sessions exist.
    pub slug: &'static str,
    pub title: &'static str,
    pub description: &'static str,
    pub path: &'static str,
    /// The values a bet may take.
    pub choices: &'static [&'static str],
    /// The values a session's winner may take.
    pub outcomes: &'static [&'static str],
    pub payout: Payout,
    /// What one session is called on the players page.
    pub unit: Unit,
    /// Show each player's biggest give-out on the players page.
    pub show_best: bool,
}

/// How much a winning bet gives out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Payout {
    /// Twice the bet. The bet is between 1 and [`MAX_BET`].
    DoubleBet,
    /// The bet is the pot itself, from 2 to [`MAX_POT`]. It doubles, but the
    /// game caps it, so it need not be a power of two. A bet that did not win
    /// has amount 0.
    Pot,
    /// Every player may give out during the session, whether they won or not.
    /// The bet is how many sips the player got to give out, from 0 to
    /// [`MAX_POT`], and the drinks go to the other players in the session.
    Given,
}

impl Payout {
    pub fn gives_out(self, amount: u32) -> u32 {
        match self {
            Payout::DoubleBet => amount * 2,
            Payout::Pot | Payout::Given => amount,
        }
    }

    fn valid_amount(self, amount: u32, won: bool) -> bool {
        match self {
            Payout::DoubleBet => (1..=MAX_BET).contains(&amount),
            Payout::Pot if won => (2..=MAX_POT).contains(&amount),
            Payout::Pot => amount == 0,
            Payout::Given => amount <= MAX_POT,
        }
    }
}

pub struct Unit {
    pub one: &'static str,
    pub many: &'static str,
    /// Heading of the column that counts sessions.
    pub heading: &'static str,
}

/// The unit of the leaderboard that adds up every game.
pub const ALL_GAMES: Unit = Unit {
    one: "game",
    many: "games",
    heading: "Played",
};

pub const GAMES: &[Game] = &[
    Game {
        slug: "horse-race",
        title: "Horse Race",
        description: "Four aces race up a track of face-down cards. Back a suit and hand out sips when it wins.",
        path: "/games/horse-race",
        choices: &["hearts", "spades", "diamonds", "clubs"],
        outcomes: &["hearts", "spades", "diamonds", "clubs"],
        payout: Payout::DoubleBet,
        unit: Unit {
            one: "race",
            many: "races",
            heading: "Races",
        },
        show_best: false,
    },
    Game {
        slug: "higher-or-lower",
        title: "Higher or Lower",
        description: "Beat the dealer three times in a row, then let the pot double for as long as you dare. Every miss is yours to drink.",
        path: "/games/higher-or-lower",
        // One bet per try at three in a row: the player is out to stop with
        // a pot. A try is "stopped" when they do, "ended" while it is going
        // and after a miss, and "quit" when the game is ended during a try
        // that was not the player's first in the turn.
        choices: &["stopped"],
        outcomes: &["stopped", "ended", QUIT],
        payout: Payout::Pot,
        // Every try at three in a row is one game: a miss or an unfinished
        // try is a loss, stopping is a win.
        unit: Unit {
            one: "try",
            many: "tries",
            heading: "Tries",
        },
        show_best: true,
    },
    Game {
        slug: BUSSRUTA,
        title: "Bussruta",
        description: "Lay a pyramid, put down your matching cards and give out sips. Whoever is left holding the most cards rides the bus.",
        path: "/games/bussruta",
        // One session per round. Everyone bets "safe" until the pyramid is
        // done; then the player left with the most cards "rides" the bus and
        // the winner is "safe": the rider loses and the others win. A round
        // still "open" when the game ends has no rider and is not counted,
        // but its drinks and penalties are.
        choices: &[SAFE, RIDES],
        outcomes: &[SAFE, OPEN],
        payout: Payout::Given,
        unit: Unit {
            one: "round",
            many: "rounds",
            heading: "Rounds",
        },
        show_best: false,
    },
];

pub fn game(slug: &str) -> Option<&'static Game> {
    GAMES.iter().find(|g| g.slug == slug)
}

/// The outcome of a try in a pot game that was given up when the game ended.
const QUIT: &str = "quit";

const BUSSRUTA: &str = "bussruta";
/// A Bussruta player who does not ride the bus, and a round that has a rider.
const SAFE: &str = "safe";
/// The Bussruta player who rides the bus.
const RIDES: &str = "rides";
/// A Bussruta round whose rider is not known yet.
const OPEN: &str = "open";

/// Whether a session's bets fit its winner, beyond each bet on its own.
fn bets_fit(game: &Game, winner: &str, bets: &[NewBet]) -> bool {
    if game.slug != BUSSRUTA {
        return true;
    }
    let riders = bets.iter().filter(|b| b.choice == RIDES).count();
    riders == usize::from(winner == SAFE)
}

/// Whether a session counts as a game played. Only an unfinished Bussruta
/// round does not.
fn decided(game_slug: &str, winner: &str) -> bool {
    !(game_slug == BUSSRUTA && winner == OPEN)
}

pub const NAME_MAX_CHARS: usize = 24;
pub const MAX_BET: u32 = 99;
/// The game itself has no cap. This only stops absurd values from a client.
pub const MAX_POT: u32 = 1 << 20;
pub const MAX_PLAYERS_PER_SESSION: usize = 12;
pub const MAX_PENALTIES_PER_SESSION: usize = 1000;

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

/// Sips a player drinks because of the game itself, such as a wrong guess
/// against the dealer, rather than sips another player gave them.
#[derive(Debug, toasty::Model)]
pub struct Penalty {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub session_id: u64,
    pub player_id: u64,
    pub sips: u32,
}

/// One change to a player's tab: sips put on it because they could not be
/// drunk right away, or sips drunk off it later. A tab is separate from the
/// statistics: sips count as drunk when they are given out.
#[derive(Debug, toasty::Model)]
pub struct TabEntry {
    #[key]
    #[auto]
    pub id: u64,

    #[index]
    pub player_id: u64,
    /// [`TAB_ADD`] or [`TAB_DRINK`].
    pub kind: String,
    pub sips: u32,
    #[default(jiff::Timestamp::now())]
    pub created_at: Timestamp,
}

pub const TAB_ADD: &str = "add";
pub const TAB_DRINK: &str = "drink";
/// The most sips one change to a tab can be.
pub const MAX_TAB_SIPS: u32 = 999;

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

/// A player who is not a real person, there to take sips off the real ones.
/// The game pages know them by this name and give them worse odds.
pub const FAKE_PLAYER: &str = "Chanh";

/// Makes sure the fake player can be picked. Run at startup, so they come back
/// after being deleted or renamed.
pub async fn ensure_fake_player(db: &mut Db) -> Result<()> {
    if let Err(r) = create_player(db, FAKE_PLAYER).await? {
        eprintln!("could not add {FAKE_PLAYER}: {}", r.message());
    }
    Ok(())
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

pub struct NewPenalty {
    pub player_id: u64,
    pub sips: u32,
}

/// Checks a game result before it is stored.
async fn check_session(
    db: &mut Db,
    game: &Game,
    winner: &str,
    bets: &[NewBet],
    penalties: &[NewPenalty],
) -> Result<std::result::Result<(), Rejected>> {
    if !game.outcomes.contains(&winner) {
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
        if !game.payout.valid_amount(bet.amount, bet.choice == winner) {
            return Ok(Err(Rejected::Invalid(match game.payout {
                Payout::DoubleBet => "Bets must be between 1 and 99.",
                Payout::Pot => "Invalid pot.",
                Payout::Given => "Invalid number of sips.",
            })));
        }
    }
    if !bets_fit(game, winner, bets) {
        return Ok(Err(Rejected::Invalid(
            "A decided round has exactly one bus rider.",
        )));
    }
    if penalties.len() > MAX_PENALTIES_PER_SESSION {
        return Ok(Err(Rejected::Invalid("Too many penalties.")));
    }
    for p in penalties {
        if !bets.iter().any(|b| b.player_id == p.player_id) {
            return Ok(Err(Rejected::Invalid(
                "Penalties can only go to players in the game.",
            )));
        }
        if !(1..=MAX_POT).contains(&p.sips) {
            return Ok(Err(Rejected::Invalid("Invalid penalty.")));
        }
    }
    Ok(Ok(()))
}

/// Writes the bets and penalties of a session.
async fn write_details(
    tx: &mut Transaction<'_>,
    session_id: u64,
    winner: &str,
    bets: &[NewBet],
    penalties: &[NewPenalty],
) -> Result<()> {
    for bet in bets {
        toasty::create!(Bet {
            session_id,
            player_id: bet.player_id,
            choice: bet.choice.clone(),
            amount: bet.amount,
            won: bet.choice == winner,
        })
        .exec(&mut *tx)
        .await?;
    }
    for p in penalties {
        toasty::create!(Penalty {
            session_id,
            player_id: p.player_id,
            sips: p.sips,
        })
        .exec(&mut *tx)
        .await?;
    }
    Ok(())
}

/// Stores a game with its bets and penalties and returns the session id.
pub async fn record_session(
    db: &mut Db,
    game_slug: &str,
    winner: &str,
    bets: &[NewBet],
    penalties: &[NewPenalty],
) -> Result<std::result::Result<u64, Rejected>> {
    let Some(game) = game(game_slug) else {
        return Ok(Err(Rejected::Invalid("Unknown game.")));
    };
    if let Err(r) = check_session(db, game, winner, bets, penalties).await? {
        return Ok(Err(r));
    }

    let mut tx = db.transaction().await?;
    let session = toasty::create!(GameSession {
        game: game.slug.to_string(),
        winner: winner.to_string(),
    })
    .exec(&mut tx)
    .await?;
    write_details(&mut tx, session.id, winner, bets, penalties).await?;
    tx.commit().await?;
    Ok(Ok(session.id))
}

/// Replaces the winner, bets and penalties of a stored session. A game that
/// saves while it is still going, like a turn in Higher or Lower, sends its
/// latest state here. Drinks already given out must still fit the new result.
pub async fn update_session(
    db: &mut Db,
    session_id: u64,
    game_slug: &str,
    winner: &str,
    bets: &[NewBet],
    penalties: &[NewPenalty],
) -> Result<std::result::Result<(), Rejected>> {
    let Some(mut session) = GameSession::filter_by_id(session_id)
        .first()
        .exec(db)
        .await?
    else {
        return Ok(Err(Rejected::Invalid("Unknown session.")));
    };
    let Some(game) = game(&session.game) else {
        return Ok(Err(Rejected::Invalid("Unknown game.")));
    };
    if game.slug != game_slug {
        return Ok(Err(Rejected::Invalid("A session cannot change game.")));
    }
    if let Err(r) = check_session(db, game, winner, bets, penalties).await? {
        return Ok(Err(r));
    }
    let stakes: Vec<Stake> = bets
        .iter()
        .map(|b| Stake {
            player_id: b.player_id,
            won: b.choice == winner,
            amount: b.amount,
        })
        .collect();
    let drinks: Vec<NewDrink> = Drink::filter_by_session_id(session_id)
        .exec(db)
        .await?
        .into_iter()
        .map(|d| NewDrink {
            giver_id: d.giver_id,
            receiver_id: d.receiver_id,
            sips: d.sips,
        })
        .collect();
    if let Err(r) = check_drinks(db, game, &stakes, &drinks).await? {
        return Ok(Err(r));
    }

    let mut tx = db.transaction().await?;
    session
        .update()
        .winner(winner.to_string())
        .exec(&mut tx)
        .await?;
    Bet::filter_by_session_id(session_id)
        .delete()
        .exec(&mut tx)
        .await?;
    Penalty::filter_by_session_id(session_id)
        .delete()
        .exec(&mut tx)
        .await?;
    write_details(&mut tx, session_id, winner, bets, penalties).await?;
    tx.commit().await?;
    Ok(Ok(()))
}

pub struct NewDrink {
    pub giver_id: u64,
    pub receiver_id: u64,
    pub sips: u32,
}

/// What a bet means for the give-out.
struct Stake {
    player_id: u64,
    won: bool,
    amount: u32,
}

/// Checks a give-out against the bets of its session.
async fn check_drinks(
    db: &mut Db,
    game: &Game,
    stakes: &[Stake],
    drinks: &[NewDrink],
) -> Result<std::result::Result<(), Rejected>> {
    // In a game where everyone bets, drinks go to the other bettors. In a game
    // with one player per session, they go to anyone else at the table, so
    // any active player may receive them.
    let active: Vec<u64> = match game.payout {
        Payout::DoubleBet | Payout::Given => Vec::new(),
        Payout::Pot => active_players(db).await?.iter().map(|p| p.id).collect(),
    };

    // A winner may give out at most what they won, and never to themselves.
    // Where everyone gives out, every player has what they got to give.
    let mut left: HashMap<u64, u32> = stakes
        .iter()
        .filter(|b| b.won || game.payout == Payout::Given)
        .map(|b| (b.player_id, game.payout.gives_out(b.amount)))
        .collect();
    for d in drinks {
        if d.sips == 0 || d.giver_id == d.receiver_id {
            return Ok(Err(Rejected::Invalid("Invalid drink.")));
        }
        let receiver_ok = match game.payout {
            Payout::DoubleBet | Payout::Given => {
                stakes.iter().any(|b| b.player_id == d.receiver_id)
            }
            Payout::Pot => active.contains(&d.receiver_id),
        };
        if !receiver_ok {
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
    Ok(Ok(()))
}

/// Replaces every drink in a session. Saving again after the give-out is
/// changed overwrites the earlier result instead of adding to it.
pub async fn replace_drinks(
    db: &mut Db,
    session_id: u64,
    drinks: &[NewDrink],
) -> Result<std::result::Result<(), Rejected>> {
    let Some(session) = GameSession::filter_by_id(session_id)
        .first()
        .exec(db)
        .await?
    else {
        return Ok(Err(Rejected::Invalid("Unknown session.")));
    };
    let Some(game) = game(&session.game) else {
        return Ok(Err(Rejected::Invalid("Unknown game.")));
    };
    let stakes: Vec<Stake> = Bet::filter_by_session_id(session_id)
        .exec(db)
        .await?
        .into_iter()
        .map(|b| Stake {
            player_id: b.player_id,
            won: b.won,
            amount: b.amount,
        })
        .collect();
    if let Err(r) = check_drinks(db, game, &stakes, drinks).await? {
        return Ok(Err(r));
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

/// What an active player owes on the tab.
pub struct TabLine {
    pub player_id: u64,
    pub name: String,
    pub owed: u32,
}

fn owed(entries: &[TabEntry]) -> u32 {
    let (added, drunk) = entries.iter().fold((0u32, 0u32), |(a, d), e| {
        if e.kind == TAB_ADD {
            (a.saturating_add(e.sips), d)
        } else {
            (a, d.saturating_add(e.sips))
        }
    });
    added.saturating_sub(drunk)
}

/// Every active player and what they owe, most owed first.
pub async fn tab(db: &mut Db) -> Result<Vec<TabLine>> {
    let players = active_players(db).await?;
    let entries = TabEntry::all().exec(db).await?;
    let mut by_player: HashMap<u64, Vec<TabEntry>> = HashMap::new();
    for e in entries {
        by_player.entry(e.player_id).or_default().push(e);
    }
    let mut lines: Vec<TabLine> = players
        .into_iter()
        .map(|p| TabLine {
            owed: by_player.get(&p.id).map_or(0, |e| owed(e)),
            player_id: p.id,
            name: p.name,
        })
        .collect();
    lines.sort_by(|a, b| {
        b.owed
            .cmp(&a.owed)
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    Ok(lines)
}

/// Puts sips on a player's tab or drinks them off it. Returns what the
/// player owes afterwards.
pub async fn change_tab(
    db: &mut Db,
    player_id: u64,
    kind: &str,
    sips: u32,
) -> Result<std::result::Result<u32, Rejected>> {
    if kind != TAB_ADD && kind != TAB_DRINK {
        return Ok(Err(Rejected::Invalid("Unknown tab change.")));
    }
    if !(1..=MAX_TAB_SIPS).contains(&sips) {
        return Ok(Err(Rejected::Invalid("Sips must be between 1 and 999.")));
    }
    if active_player(db, player_id).await?.is_none() {
        return Ok(Err(Rejected::PlayerNotFound));
    }
    let before = owed(&TabEntry::filter_by_player_id(player_id).exec(db).await?);
    if kind == TAB_DRINK && sips > before {
        return Ok(Err(Rejected::Invalid("That is more than is on the tab.")));
    }
    toasty::create!(TabEntry {
        player_id,
        kind: kind.to_string(),
        sips,
    })
    .exec(db)
    .await?;
    Ok(Ok(if kind == TAB_ADD {
        before.saturating_add(sips)
    } else {
        before - sips
    }))
}

/// The tries in a session of a pot game, each one game won or lost. Every
/// miss is a lost try. Stopping is a won try, and giving up a try when the
/// game ends is a lost one. A try without either, such as a first try when
/// the game was ended, does not count.
///
/// Sessions stored before each try got its own hold a whole turn with
/// several misses; newer ones hold one try each. Both count the same way.
fn tries(won: bool, quit: bool, misses: u32) -> u32 {
    misses + u32::from(won) + u32::from(quit)
}

#[derive(Debug, Clone, Default)]
pub struct Line {
    pub player_id: u64,
    pub name: String,
    pub played: u32,
    pub wins: u32,
    pub sips_given: u32,
    /// Sips given by other players plus penalties.
    pub sips_drunk: u32,
    /// The most this player could give out from one win.
    pub best: u32,
}

impl Line {
    /// Whether the player took part at all: played, gave or drank.
    pub fn is_active(&self) -> bool {
        self.played > 0 || self.sips_given > 0 || self.sips_drunk > 0
    }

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
    /// Games played: races, or tries in a pot game.
    pub sessions: u32,
    /// Every sip drunk: given out and penalties.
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
    let penalties = Penalty::all().exec(db).await?;

    let game_of: HashMap<u64, &str> = sessions.iter().map(|s| (s.id, s.game.as_str())).collect();
    let payout_of = |session_id: u64| {
        game_of
            .get(&session_id)
            .and_then(|slug| game(slug))
            .map_or(Payout::DoubleBet, |g| g.payout)
    };
    let open: std::collections::HashSet<u64> = sessions
        .iter()
        .filter(|s| !decided(&s.game, &s.winner))
        .map(|s| s.id)
        .collect();
    let quit: std::collections::HashSet<u64> = sessions
        .iter()
        .filter(|s| s.winner == QUIT)
        .map(|s| s.id)
        .collect();
    let mut misses_of: HashMap<(u64, u64), u32> = HashMap::new();
    for p in &penalties {
        *misses_of.entry((p.session_id, p.player_id)).or_default() += 1;
    }
    // How many games a bet stands for: one, or every try in a pot game, or
    // none in a round that was never finished.
    let played_of = |b: &Bet| match payout_of(b.session_id) {
        Payout::DoubleBet => 1,
        Payout::Given => u32::from(!open.contains(&b.session_id)),
        Payout::Pot => tries(
            b.won,
            quit.contains(&b.session_id),
            misses_of
                .get(&(b.session_id, b.player_id))
                .copied()
                .unwrap_or(0),
        ),
    };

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
                lines[i].played += played_of(b);
                if b.won {
                    lines[i].wins += 1;
                    let gives = payout_of(b.session_id).gives_out(b.amount);
                    lines[i].best = lines[i].best.max(gives);
                }
            }
        }
        let mut sips = 0u32;
        for d in drinks.iter().filter(|d| in_scope(d.session_id)) {
            sips = sips.saturating_add(d.sips);
            if let Some(&i) = index.get(&d.giver_id) {
                lines[i].sips_given = lines[i].sips_given.saturating_add(d.sips);
            }
            if let Some(&i) = index.get(&d.receiver_id) {
                lines[i].sips_drunk = lines[i].sips_drunk.saturating_add(d.sips);
            }
        }
        for p in penalties.iter().filter(|p| in_scope(p.session_id)) {
            sips = sips.saturating_add(p.sips);
            if let Some(&i) = index.get(&p.player_id) {
                lines[i].sips_drunk = lines[i].sips_drunk.saturating_add(p.sips);
            }
        }
        lines.sort_by(|a, b| {
            b.wins
                .cmp(&a.wins)
                .then(b.sips_given.cmp(&a.sips_given))
                .then(a.played.cmp(&b.played))
                .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        // A race or a finished round is one game. In a pot game every try is one.
        let played = sessions
            .iter()
            .filter(|s| only.is_none_or(|g| s.game == g))
            .map(|s| match payout_of(s.id) {
                Payout::DoubleBet => 1,
                Payout::Given => u32::from(!open.contains(&s.id)),
                Payout::Pot => bets
                    .iter()
                    .filter(|b| b.session_id == s.id)
                    .map(played_of)
                    .sum(),
            })
            .sum();
        Table {
            sessions: played,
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
    fn pots_are_at_least_two_and_lost_turns_have_none() {
        let pot = Payout::Pot;
        for ok in [2, 4, 8, 60, 1024, MAX_POT] {
            assert!(pot.valid_amount(ok, true), "{ok}");
        }
        for bad in [0, 1, MAX_POT + 1] {
            assert!(!pot.valid_amount(bad, true), "{bad}");
        }
        assert!(pot.valid_amount(0, false));
        assert!(!pot.valid_amount(2, false));
        assert_eq!(pot.gives_out(8), 8);
    }

    #[test]
    fn every_try_counts() {
        assert_eq!(tries(true, false, 0), 1); // stopped
        assert_eq!(tries(false, false, 1), 1); // missed
        assert_eq!(tries(false, true, 0), 1); // given up when the game ended
        assert_eq!(tries(false, false, 0), 0); // first try when the game ended
        assert_eq!(tries(true, false, 2), 3); // older turn: two misses, then stopped
        assert_eq!(tries(false, false, 3), 3); // older turn that ended on a miss
    }

    #[test]
    fn everyone_can_give_out_what_they_put_down() {
        let given = Payout::Given;
        for won in [true, false] {
            assert!(given.valid_amount(0, won) && given.valid_amount(20, won));
            assert!(!given.valid_amount(MAX_POT + 1, won));
        }
        assert_eq!(given.gives_out(6), 6);
    }

    #[test]
    fn a_decided_round_has_one_rider() {
        let bus = game(BUSSRUTA).unwrap();
        let bet = |id, choice: &str| NewBet {
            player_id: id,
            choice: choice.to_string(),
            amount: 0,
        };
        let one = [bet(1, SAFE), bet(2, RIDES)];
        let none = [bet(1, SAFE), bet(2, SAFE)];
        let two = [bet(1, RIDES), bet(2, RIDES)];
        assert!(bets_fit(bus, SAFE, &one));
        assert!(!bets_fit(bus, SAFE, &none) && !bets_fit(bus, SAFE, &two));
        assert!(bets_fit(bus, OPEN, &none) && !bets_fit(bus, OPEN, &one));
        assert!(!decided(BUSSRUTA, OPEN) && decided(BUSSRUTA, SAFE));
    }

    #[test]
    fn bets_give_out_double() {
        let bet = Payout::DoubleBet;
        assert!(bet.valid_amount(1, true) && bet.valid_amount(99, false));
        assert!(!bet.valid_amount(0, false) && !bet.valid_amount(100, true));
        assert_eq!(bet.gives_out(5), 10);
    }

    #[test]
    fn deleted_keys_never_match_a_name() {
        let key = deleted_key(7);
        assert!(clean_name(&key).map(|(_, k)| k != key).unwrap_or(true));
    }
}
