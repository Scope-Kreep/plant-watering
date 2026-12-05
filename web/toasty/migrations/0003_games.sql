CREATE TABLE "game_sessions" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "game" TEXT NOT NULL,
    "winner" TEXT NOT NULL,
    "created_at" TEXT NOT NULL
);
-- #[toasty::breakpoint]
CREATE INDEX "index_game_sessions_by_game" ON "game_sessions" ("game");
-- #[toasty::breakpoint]
CREATE TABLE "bets" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "session_id" INTEGER NOT NULL,
    "player_id" INTEGER NOT NULL,
    "choice" TEXT NOT NULL,
    "amount" INTEGER NOT NULL,
    "won" BOOLEAN NOT NULL
);
-- #[toasty::breakpoint]
CREATE INDEX "index_bets_by_session_id" ON "bets" ("session_id");
-- #[toasty::breakpoint]
CREATE INDEX "index_bets_by_player_id" ON "bets" ("player_id");
-- #[toasty::breakpoint]
CREATE TABLE "drinks" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "session_id" INTEGER NOT NULL,
    "giver_id" INTEGER NOT NULL,
    "receiver_id" INTEGER NOT NULL,
    "sips" INTEGER NOT NULL
);
-- #[toasty::breakpoint]
CREATE INDEX "index_drinks_by_session_id" ON "drinks" ("session_id");
-- #[toasty::breakpoint]
CREATE TABLE "players" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "name" TEXT NOT NULL,
    "name_key" TEXT NOT NULL,
    "created_at" TEXT NOT NULL,
    "deleted_at" TEXT
);
-- #[toasty::breakpoint]
CREATE UNIQUE INDEX "index_players_by_name_key" ON "players" ("name_key");
