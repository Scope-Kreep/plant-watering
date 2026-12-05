CREATE TABLE "tab_entries" (
    "id" INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    "player_id" INTEGER NOT NULL,
    "kind" TEXT NOT NULL,
    "sips" INTEGER NOT NULL,
    "created_at" TEXT NOT NULL
);
-- #[toasty::breakpoint]
CREATE INDEX "index_tab_entries_by_player_id" ON "tab_entries" ("player_id");
