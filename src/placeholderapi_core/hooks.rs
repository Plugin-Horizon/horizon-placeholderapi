//! Written for this port after the placeholder names of the `vault`, `luckperms`, `essentials` and `discordsrv`
//! expansions (no code copied). They answer from what the glue read each tick: the groups a permission provider
//! published, the vault economy's balance, the player's abilities and DiscordSRV's linked-accounts file.
//! A name this module cannot answer stays unanswered, so the text keeps `%identifier_params%` as in PlaceholderAPI.

use super::expansion::Expansion;
use super::snapshot::{Live, PlayerSnap, Snapshot};
use super::{BUILTIN_AUTHOR, VERSION};

/// Which of the provider-backed expansions an [`Hook`] is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Vault,
    LuckPerms,
    Essentials,
    /// `discord` and `discordsrv` are the same expansion under two identifiers.
    Discord(&'static str),
    /// An expansion another mod owns (`skinsrestorer`, `citizens`, `voicechat`): every request goes to its
    /// `<id>:placeholder` service (key `<id>:<params>`); only the identifier and the names are known here.
    Mod(&'static str),
}

pub struct Hook {
    live: Live,
    kind: Kind,
}

impl Hook {
    pub fn new(live: Live, kind: Kind) -> Hook {
        Hook { live, kind }
    }
}

impl Expansion for Hook {
    fn identifier(&self) -> &str {
        match self.kind {
            Kind::Vault => "vault",
            Kind::LuckPerms => "luckperms",
            Kind::Essentials => "essentials",
            Kind::Discord(id) | Kind::Mod(id) => id,
        }
    }
    fn author(&self) -> &str {
        match self.kind {
            Kind::Mod("skinsrestorer") => "knat, AlexProgrammerDE, Th3Tr0LLeR, McLive, DoNotSpamPls",
            Kind::Mod("citizens") => "fullwall",
            Kind::Mod("voicechat") => "henkelmax",
            _ => BUILTIN_AUTHOR,
        }
    }
    fn version(&self) -> &str {
        match self.kind {
            Kind::Mod("skinsrestorer") => "15.12.7-SNAPSHOT",
            Kind::Mod("citizens") => "1.0.0",
            Kind::Mod("voicechat") => "2.6.27",
            _ => VERSION,
        }
    }
    fn placeholders(&self) -> Vec<String> {
        let names: &[&str] = match self.kind {
            Kind::Vault => &[
                "eco_balance", "eco_balance_fixed", "eco_balance_formatted", "eco_balance_commas", "group", "rank", "groups",
                "prefix", "suffix", "groupprefix", "groupsuffix", "rankprefix", "ranksuffix",
            ],
            Kind::LuckPerms => &["primary_group_name", "groups", "inherited_groups", "prefix", "suffix", "context_server"],
            Kind::Essentials => &["nickname", "fly", "godmode", "safe_online_players", "afk", "afk_reason", "vanished", "vanished_players", "homes_count", "kit_is_available_<kit>", "kit_last_use_<kit>", "kit_time_until_available_<kit>"],
            Kind::Discord(_) => &["linked", "user_id", "linked_count", "user_name", "user_roles"],
            Kind::Mod("skinsrestorer") => &[
                "skin_name", "skin_name_or_empty", "skin_name_or_player_name", "texture_url", "texture_url_or_empty",
                "texture_url_or_steve", "texture_url_or_alex", "texture_id", "texture_id_or_empty", "texture_id_or_steve",
                "texture_id_or_alex",
            ],
            Kind::Mod("citizens") => &["selected_npc_name", "selected_npc_id", "selected_npc_uuid", "nearest_npc_id"],
            Kind::Mod("voicechat") => &["installed", "not_installed", "disabled"],
            Kind::Mod(_) => &[],
        };
        names.iter().map(|n| format!("%{}_{n}%", self.identifier())).collect()
    }
    fn on_request(&self, player: Option<u128>, params: &str) -> Option<String> {
        let mut snap = self.live.lock().unwrap_or_else(|e| e.into_inner());
        // `%discordsrv_*%` goes to the DiscordSRV mod (every placeholder of the original); the linked-accounts
        // file answers while it is absent. `%discord_user_name%`/`_roles%` come from its member cache, and the
        // `%essentials_*%` values of afk, vanish, kits and homes from the Essentials mod (key `essentials:<name>`).
        let forward = match self.kind {
            Kind::Discord("discordsrv") => Some(params.to_owned()),
            Kind::Discord(_) if matches!(params, "user_name" | "user_roles") => Some(params.to_owned()),
            Kind::Essentials if is_essentials_state(params) => Some(format!("essentials:{params}")),
            Kind::Mod(id) => Some(format!("{id}:{params}")),
            _ => None,
        };
        if let Some(key) = forward
            && let Some(v) = snap.forwarded_answer(player, &key)
        {
            return Some(v);
        }
        answer(&snap, self.kind, player, params)
    }
}

/// The `%essentials_*%` values only the owning mod knows: afk, vanish, kits and homes.
pub fn is_essentials_state(params: &str) -> bool {
    matches!(params, "afk" | "afk_reason" | "afk_players_count" | "vanished" | "vanished_players" | "homes_count" | "homes_set" | "homes_max")
        || ["kit_", "home_"].iter().any(|p| params.starts_with(p))
}

fn answer(snap: &Snapshot, kind: Kind, player: Option<u128>, params: &str) -> Option<String> {
    // Server-wide values first: they need no player.
    match (kind, params) {
        (Kind::Essentials, "safe_online_players") => return Some(snap.players.len().to_string()),
        (Kind::Discord(_), "linked_count") => return Some(snap.discord_linked.to_string()),
        (Kind::LuckPerms, "context_server") => return Some("horizon".to_owned()),
        _ => {}
    }
    let p = snap.player(player?)?;
    match kind {
        Kind::Vault => vault(p, params),
        Kind::LuckPerms => luckperms(p, params),
        Kind::Essentials => essentials(p, params),
        Kind::Discord(_) => discord(p, params),
        Kind::Mod(_) => None,
    }
}

/// `1234567.891` -> `1,234,567.89` (a two-digit fraction; the sign is kept).
pub fn commas(v: f64) -> String {
    let text = format!("{:.2}", v.abs());
    let (int, frac) = text.split_once('.').unwrap_or((&text, "00"));
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}{out}.{frac}", if v < 0.0 { "-" } else { "" })
}

fn vault(p: &PlayerSnap, params: &str) -> Option<String> {
    Some(match params {
        "eco_balance" => format!("{}", p.balance?),
        "eco_balance_fixed" => format!("{:.0}", p.balance?.trunc()),
        "eco_balance_formatted" => p.balance_text.clone(),
        "eco_balance_commas" => commas(p.balance?),
        "group" | "rank" => p.primary_group.clone().unwrap_or_default(),
        "groups" => p.groups.join(", "),
        "prefix" => meta(p, false, false),
        "suffix" => meta(p, true, false),
        "groupprefix" | "rankprefix" => meta(p, false, true),
        "groupsuffix" | "ranksuffix" => meta(p, true, true),
        _ => return None,
    })
}

fn luckperms(p: &PlayerSnap, params: &str) -> Option<String> {
    Some(match params {
        "primary_group_name" => p.primary_group.clone().unwrap_or_default(),
        "groups" | "inherited_groups" => p.groups.join(", "),
        "prefix" => meta(p, false, false),
        "suffix" => meta(p, true, false),
        _ => return None,
    })
}

/// The prefix or suffix a provider published (Vault's `getPlayerPrefix`, `getGroupPrefix`): the player's own,
/// falling back to the primary group's; `group_only` reads the primary group's alone.
fn meta(p: &PlayerSnap, suffix: bool, group_only: bool) -> String {
    let own = if suffix { &p.suffix } else { &p.prefix };
    let group = p.primary_group.as_deref().and_then(|g| {
        p.group_meta.iter().find(|(name, _, _)| name.eq_ignore_ascii_case(g)).and_then(|(_, pre, suf)| if suffix { suf.clone() } else { pre.clone() })
    });
    let value = if group_only { group } else { own.clone().or(group) };
    value.unwrap_or_default()
}

fn essentials(p: &PlayerSnap, params: &str) -> Option<String> {
    Some(match params {
        "nickname" => p.nickname.clone().unwrap_or_else(|| p.name.clone()),
        "fly" => (p.may_fly || p.flying).to_string(),
        "godmode" => p.invulnerable.to_string(),
        _ => return None,
    })
}

fn discord(p: &PlayerSnap, params: &str) -> Option<String> {
    Some(match params {
        "linked" => p.discord_id.is_some().to_string(),
        "user_id" => p.discord_id.clone().unwrap_or_default(),
        _ => return None,
    })
}

/// DiscordSRV's `accounts.aof` (`<discord id> <uuid>` lines; `-<id>` / `-<uuid>` lines take a link away):
/// the player -> Discord id map.
pub fn discord_links(text: &str) -> std::collections::HashMap<u128, String> {
    let mut links: std::collections::HashMap<String, u128> = Default::default();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix('-') {
            for word in rest.split_whitespace().take(2) {
                if word.len() >= 17 && word.chars().all(|c| c.is_ascii_digit()) {
                    links.remove(word);
                } else if let Some(u) = uuid_of(word) {
                    links.retain(|_, v| *v != u);
                }
            }
            continue;
        }
        let mut parts = line.split_whitespace();
        if let (Some(id), Some(u)) = (parts.next(), parts.next().and_then(uuid_of))
            && id.chars().all(|c| c.is_ascii_digit())
        {
            links.retain(|_, v| *v != u);
            links.insert(id.to_owned(), u);
        }
    }
    links.into_iter().map(|(id, u)| (u, id)).collect()
}

fn uuid_of(word: &str) -> Option<u128> {
    let hex: String = word.chars().filter(|c| *c != '-').collect();
    (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    fn live() -> Live {
        let mut p = PlayerSnap::new(1, "Steve");
        p.primary_group = Some("admin".into());
        p.groups = vec!["admin".into(), "default".into()];
        p.suffix = Some("&7*".into());
        p.group_meta = vec![("admin".into(), Some("&c[Admin] ".into()), None)];
        p.balance = Some(1234567.891);
        p.balance_text = "$1,234,567.89".into();
        p.may_fly = true;
        p.discord_id = Some("123456789012345678".into());
        let mut s = Snapshot::default();
        s.players.push(p);
        s.discord_linked = 3;
        Arc::new(Mutex::new(s))
    }

    fn ask(kind: Kind, params: &str) -> Option<String> {
        Hook::new(live(), kind).on_request(Some(1), params)
    }

    #[test]
    fn vault_values() {
        assert_eq!(ask(Kind::Vault, "eco_balance_commas").unwrap(), "1,234,567.89");
        assert_eq!(ask(Kind::Vault, "eco_balance_fixed").unwrap(), "1234567");
        assert_eq!(ask(Kind::Vault, "eco_balance_formatted").unwrap(), "$1,234,567.89");
        assert_eq!(ask(Kind::Vault, "group").unwrap(), "admin");
        assert_eq!(ask(Kind::Vault, "groups").unwrap(), "admin, default");
        assert_eq!(ask(Kind::Vault, "prefix").unwrap(), "&c[Admin] ");
        assert_eq!(ask(Kind::Vault, "suffix").unwrap(), "&7*");
        assert_eq!(ask(Kind::Vault, "groupprefix").unwrap(), "&c[Admin] ");
        assert_eq!(ask(Kind::LuckPerms, "prefix").unwrap(), "&c[Admin] ");
        assert_eq!(ask(Kind::Vault, "groupsuffix").unwrap(), "");
        assert_eq!(ask(Kind::Vault, "nope"), None);
    }

    #[test]
    fn luckperms_essentials_discord() {
        assert_eq!(ask(Kind::LuckPerms, "primary_group_name").unwrap(), "admin");
        assert_eq!(ask(Kind::Essentials, "fly").unwrap(), "true");
        assert_eq!(ask(Kind::Essentials, "safe_online_players").unwrap(), "1");
        assert_eq!(ask(Kind::Discord("discord"), "user_id").unwrap(), "123456789012345678");
        assert_eq!(ask(Kind::Discord("discordsrv"), "linked_count").unwrap(), "3");
        assert_eq!(Hook::new(live(), Kind::Vault).on_request(None, "group"), None);
    }

    #[test]
    fn a_mods_expansion_is_listed_and_asks_the_mods_service() {
        // Paper (round 2): `/papi info <tab>` lists citizens, skinsrestorer, voicechat.
        let l = live();
        let hook = Hook::new(l.clone(), Kind::Mod("skinsrestorer"));
        assert_eq!(hook.identifier(), "skinsrestorer");
        assert!(hook.placeholders().contains(&"%skinsrestorer_skin_name%".to_owned()));
        assert_eq!(hook.on_request(Some(1), "skin_name"), None);
        assert_eq!(l.lock().unwrap().take_wanted(), vec![(Some(1), "skinsrestorer:skin_name".to_owned())]);
        l.lock().unwrap().store_forwarded((Some(1), "skinsrestorer:skin_name".into()), Some("Notch".into()));
        assert_eq!(hook.on_request(Some(1), "skin_name").as_deref(), Some("Notch"));
    }

    #[test]
    fn accounts_file() {
        let t = "111111111111111111 00000000-0000-0000-0000-000000000001\n222222222222222222 00000000-0000-0000-0000-000000000002\n-111111111111111111\n";
        let m = discord_links(t);
        assert_eq!(m.len(), 1);
        assert_eq!(m[&2].as_str(), "222222222222222222");
    }

    #[test]
    fn discordsrv_forwards_and_falls_back() {
        let l = live();
        let hook = Hook::new(l.clone(), Kind::Discord("discordsrv"));
        // Nothing forwarded yet: the file answers, and the request is queued.
        assert_eq!(hook.on_request(Some(1), "user_id").unwrap(), "123456789012345678");
        let wanted = l.lock().unwrap().take_wanted();
        assert_eq!(wanted, vec![(Some(1), "user_id".to_owned())]);
        // The service answers: its value wins.
        l.lock().unwrap().store_forwarded(wanted[0].clone(), Some("Steve#1".into()));
        assert_eq!(hook.on_request(Some(1), "user_id").unwrap(), "Steve#1");
        // `discord_*` never forwards.
        let old = Hook::new(l.clone(), Kind::Discord("discord"));
        assert_eq!(old.on_request(Some(1), "user_id").unwrap(), "123456789012345678");
        assert!(l.lock().unwrap().take_wanted().is_empty());
        // ... except the member cache values, which have no file fallback.
        assert_eq!(old.on_request(Some(1), "user_name"), None);
        assert_eq!(l.lock().unwrap().take_wanted(), vec![(Some(1), "user_name".to_owned())]);
        let ess = Hook::new(l.clone(), Kind::Essentials);
        assert_eq!(ess.on_request(Some(1), "afk"), None);
        assert_eq!(l.lock().unwrap().take_wanted(), vec![(Some(1), "essentials:afk".to_owned())]);
        assert_eq!(ess.on_request(Some(1), "fly").unwrap(), "true");
        // The service had no answer (mod absent): the file again.
        l.lock().unwrap().store_forwarded((Some(1), "linked".into()), None);
        assert_eq!(hook.on_request(Some(1), "linked").unwrap(), "true");
        // A stale answer is asked for again.
        l.lock().unwrap().ticks += super::super::snapshot::FORWARD_TTL_TICKS;
        hook.on_request(Some(1), "user_id");
        assert_eq!(l.lock().unwrap().take_wanted(), vec![(Some(1), "user_id".to_owned())]);
    }
}
