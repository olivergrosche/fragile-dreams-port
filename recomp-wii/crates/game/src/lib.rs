//! What a recomp says of its game to the rest of the runtime: its names and the versions it plays. [`set`] comes first in
//! `main`; without it, everything runs all the same, under the name [`UNNAMED`] has.

use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Game {
    /// The game's own name.
    pub title: &'static str,
    /// The recomp's, as in a crash report's first line.
    pub program: &'static str,
    /// The window's class: the name of the recomp's `.desktop` file.
    pub app_id: &'static str,
    /// The game IDs of the versions it plays, the first one the version that a texture pack that names none is for.
    pub versions: &'static [&'static str],
    /// Its application on Discord, if it has one: without it, nothing is shown there.
    pub discord: Option<&'static str>,
}

pub const UNNAMED: Game = Game { title: "Wii game", program: "wii-game", app_id: "wii-game", versions: &[], discord: None };

static GAME: OnceLock<Game> = OnceLock::new();

/// Says what the game is. The first one said stays.
pub fn set(game: Game) {
    let _ = GAME.set(game);
}

pub fn get() -> &'static Game {
    GAME.get().unwrap_or(if cfg!(feature = "galaxy2") { &GALAXY_2 } else { &UNNAMED })
}

/// Super Mario Galaxy 2, whose recomp, FaceShip, all of this comes from.
pub const GALAXY_2: Game = Game {
    title: "Super Mario Galaxy 2",
    program: "FaceShip",
    app_id: "sb4-game",
    versions: &["SB4E01", "SB4P01", "SB4J01", "SB4W01"],
    discord: Some("1582909150076084306"),
};

#[cfg(test)]
mod tests {
    #[test]
    fn the_first_one_said_stays() {
        assert_eq!(super::get().program, if cfg!(feature = "galaxy2") { "FaceShip" } else { "wii-game" });
        super::set(super::Game { program: "mine", ..super::UNNAMED });
        super::set(super::GALAXY_2);
        assert_eq!(super::get().program, "mine");
    }
}
