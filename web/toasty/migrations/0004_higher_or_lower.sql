CREATE TABLE "penalties" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "session_id" INTEGER NOT NULL,
    "player_id" INTEGER NOT NULL,
    "sips" INTEGER NOT NULL
);
-- #[toasty::breakpoint]
CREATE INDEX "index_penalties_by_session_id" ON "penalties" ("session_id");
