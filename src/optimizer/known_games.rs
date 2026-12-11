//! Built-in list of common games and the executable each one runs as (what Task Manager shows),
//! so Kestrel picks the right exe, finds standalone installs and, with automatic Game Mode on,
//! recognises a game the user never added. Ships in the exe; no network.
//!
//! Only the game's own process, never its launcher, and no generic names (game.exe, client.exe,
//! javaw.exe) that other programs also use. A wrong entry does nothing: it only matches files that exist.

/// (name as Windows' installed-apps list shows it, lower-case exe file names).
pub const KNOWN: &[(&str, &[&str])] = &[
    ("Age of Empires II: Definitive Edition", &["aoe2de_s.exe"]),
    ("Alan Wake 2", &["alanwake2.exe"]),
    ("Among Us", &["among us.exe"]),
    ("Apex Legends", &["r5apex.exe", "r5apex_dx12.exe"]),
    ("Arma 3", &["arma3_x64.exe"]),
    ("Assetto Corsa Competizione", &["ac2-win64-shipping.exe"]),
    ("Baldur's Gate 3", &["bg3.exe", "bg3_dx11.exe"]),
    ("Battlefield 1", &["bf1.exe"]),
    ("Battlefield V", &["bfv.exe"]),
    ("Battlefield 2042", &["bf2042.exe"]),
    ("Battlefield 6", &["bf6.exe"]),
    ("Black Myth: Wukong", &["b1-win64-shipping.exe"]),
    ("Brawlhalla", &["brawlhalla.exe"]),
    ("Call of Duty", &["cod.exe"]),
    ("Call of Duty: Modern Warfare", &["modernwarfare.exe"]),
    ("Counter-Strike 2", &["cs2.exe"]),
    ("Cyberpunk 2077", &["cyberpunk2077.exe"]),
    ("Dark Souls III", &["darksoulsiii.exe"]),
    ("DayZ", &["dayz_x64.exe"]),
    ("Dead by Daylight", &["deadbydaylight-win64-shipping.exe"]),
    ("Deadlock", &["deadlock.exe"]),
    ("Destiny 2", &["destiny2.exe"]),
    ("Diablo IV", &["diablo iv.exe"]),
    ("DOOM Eternal", &["doometernalx64vk.exe"]),
    ("Dota 2", &["dota2.exe"]),
    ("EA SPORTS FC 25", &["fc25.exe"]),
    ("EA SPORTS FC 26", &["fc26.exe"]),
    ("ELDEN RING", &["eldenring.exe"]),
    ("ELDEN RING NIGHTREIGN", &["nightreign.exe"]),
    ("Escape from Tarkov", &["escapefromtarkov.exe"]),
    ("Euro Truck Simulator 2", &["eurotrucks2.exe"]),
    ("FINAL FANTASY XIV Online", &["ffxiv_dx11.exe"]),
    ("Forza Horizon 5", &["forzahorizon5.exe"]),
    ("Fortnite", &["fortniteclient-win64-shipping.exe"]),
    ("Genshin Impact", &["genshinimpact.exe"]),
    ("God of War", &["gow.exe"]),
    ("Grand Theft Auto V", &["gta5.exe", "gta5_enhanced.exe"]),
    ("Halo Infinite", &["haloinfinite.exe"]),
    ("Hearthstone", &["hearthstone.exe"]),
    ("HELLDIVERS 2", &["helldivers2.exe"]),
    ("Hogwarts Legacy", &["hogwartslegacy.exe"]),
    ("Honkai: Star Rail", &["starrail.exe"]),
    ("iRacing", &["iracingsim64dx11.exe"]),
    ("Kingdom Come: Deliverance II", &["kingdomcome.exe"]),
    ("League of Legends", &["league of legends.exe"]),
    ("Lethal Company", &["lethal company.exe"]),
    ("Lost Ark", &["lostark.exe"]),
    ("Marvel Rivals", &["marvel-win64-shipping.exe"]),
    ("Minecraft", &["minecraft.windows.exe"]),
    ("Monster Hunter Wilds", &["monsterhunterwilds.exe"]),
    ("Mortal Kombat 1", &["mk12.exe"]),
    ("NARAKA: BLADEPOINT", &["narakabladepoint.exe"]),
    ("osu!", &["osu!.exe"]),
    ("Overwatch", &["overwatch.exe"]),
    ("Palworld", &["palworld-win64-shipping.exe"]),
    ("Path of Exile", &["pathofexile_x64.exe", "pathofexile_x64steam.exe"]),
    ("Phasmophobia", &["phasmophobia.exe"]),
    ("PUBG: BATTLEGROUNDS", &["tslgame.exe"]),
    ("Ready or Not", &["readyornot-win64-shipping.exe"]),
    ("Red Dead Redemption 2", &["rdr2.exe"]),
    ("Roblox", &["robloxplayerbeta.exe"]),
    ("Rocket League", &["rocketleague.exe"]),
    ("Rust", &["rustclient.exe"]),
    ("Sea of Thieves", &["sotgame.exe"]),
    ("Sekiro: Shadows Die Twice", &["sekiro.exe"]),
    ("Sid Meier's Civilization VI", &["civilizationvi.exe", "civilizationvi_dx12.exe"]),
    ("Squad", &["squadgame.exe"]),
    ("StarCraft II", &["sc2_x64.exe"]),
    ("Starfield", &["starfield.exe"]),
    ("S.T.A.L.K.E.R. 2: Heart of Chornobyl", &["stalker2-win64-shipping.exe"]),
    ("Stardew Valley", &["stardew valley.exe"]),
    ("Street Fighter 6", &["streetfighter6.exe"]),
    ("TEKKEN 8", &["polaris-win64-shipping.exe"]),
    ("Team Fortress 2", &["tf_win64.exe"]),
    ("Terraria", &["terraria.exe"]),
    ("The Witcher 3: Wild Hunt", &["witcher3.exe"]),
    ("Tom Clancy's Rainbow Six Siege", &["rainbowsix.exe"]),
    ("Total War: WARHAMMER III", &["warhammer3.exe"]),
    ("Valheim", &["valheim.exe"]),
    ("VALORANT", &["valorant-win64-shipping.exe"]),
    ("Warframe", &["warframe.x64.exe"]),
    ("World of Tanks", &["worldoftanks.exe"]),
    ("World of Warcraft", &["wow.exe"]),
    ("Zenless Zone Zero", &["zenlesszonezero.exe"]),
];

/// Whether this lower-case exe file name is a known game.
pub fn is_known(file: &str) -> bool {
    KNOWN.iter().any(|(_, exes)| exes.contains(&file))
}

/// The known game with this name (letters and digits compared, case ignored), for installs found by name only.
pub fn by_name(name: &str) -> Option<&'static [&'static str]> {
    let key = super::games::alnum(name);
    KNOWN.iter().find(|(n, _)| super::games::alnum(n) == key).map(|(_, exes)| *exes)
}

/// A known game's exe among the running processes (lower-case file names), if any.
pub fn running(processes: &std::collections::HashSet<String>) -> Option<String> {
    KNOWN.iter().flat_map(|(_, exes)| exes.iter()).find(|e| processes.contains(**e)).map(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_is_clean() {
        let mut seen = std::collections::HashSet::new();
        for (name, exes) in KNOWN {
            assert!(by_name(name).is_some(), "{name}");
            for e in *exes {
                assert!(e.ends_with(".exe") && *e == e.to_lowercase(), "{e}");
                assert!(seen.insert(*e), "{e} listed twice");
                // Nothing on the list may be a Windows component or anti-cheat that Game Mode protects.
                assert!(crate::gamemode::watch::protected(e).is_none(), "{e}");
            }
        }
        assert_eq!(by_name("Counter-Strike® 2"), Some(&["cs2.exe"][..]));
        assert!(is_known("cs2.exe") && !is_known("steam.exe"));
    }
}
