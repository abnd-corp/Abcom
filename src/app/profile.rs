//! Noms affichés : celui qu'on choisit pour soi, et ceux annoncés par les pairs. Le nom de
//! session reste l'identité ; il s'affiche à côté dès qu'il diffère, pour qu'on ne puisse pas
//! se faire passer pour un autre en prenant son nom.

use std::collections::HashMap;

use super::AppState;
use crate::message::ProfileAnnounce;
use crate::protocol::normalize_display_name;

const MY_DISPLAY_NAME: &str = "display_name";
const PEER_DISPLAY_NAMES: &str = "peer_display_names";

/// Noms enregistrés (table kv) : le sien, puis ceux des pairs.
pub(super) fn load_display_names(
    kv: &HashMap<String, String>,
) -> (Option<String>, HashMap<String, String>) {
    let mine = kv
        .get(MY_DISPLAY_NAME)
        .and_then(|name| normalize_display_name(name));
    let peers = kv
        .get(PEER_DISPLAY_NAMES)
        .and_then(|json| serde_json::from_str::<HashMap<String, String>>(json).ok())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(user, name)| Some((user, normalize_display_name(&name)?)))
        .collect();
    (mine, peers)
}

/// Un nom égal au nom de session n'apporte rien : il revient à « pas de nom choisi ».
fn chosen_name(raw: &str, session: &str) -> Option<String> {
    normalize_display_name(raw).filter(|name| name != session)
}

impl AppState {
    /// Nom sous lequel on apparaît : celui choisi, sinon le nom de session.
    pub fn my_display_name(&self) -> &str {
        self.my_display_name.as_deref().unwrap_or(&self.my_username)
    }

    /// Change son nom affiché ; vide ou égal au nom de session, il y revient.
    /// Renvoie `false` si le nom est invalide (rien n'est changé).
    pub fn set_my_display_name(&mut self, raw: &str) -> bool {
        let chosen = if raw.trim().is_empty() {
            None
        } else {
            match normalize_display_name(raw) {
                Some(_) => chosen_name(raw, &self.my_username),
                None => return false,
            }
        };
        if chosen != self.my_display_name {
            self.set_pref(MY_DISPLAY_NAME, chosen.as_deref().unwrap_or(""));
            self.my_display_name = chosen;
            self.bump_content();
        }
        true
    }

    /// Nom choisi, s'il y en a un.
    pub fn my_display_name_raw(&self) -> Option<&str> {
        self.my_display_name.as_deref()
    }

    /// Annonce de notre nom pour les pairs (vide : nom de session).
    pub fn profile_announce(&self) -> ProfileAnnounce {
        ProfileAnnounce {
            from: self.my_username.clone(),
            display_name: self.my_display_name.clone().unwrap_or_default(),
        }
    }

    /// Nom annoncé par un pair ; un nom invalide est ignoré, vide il est retiré.
    pub fn apply_profile(&mut self, announce: &ProfileAnnounce) {
        let chosen = chosen_name(&announce.display_name, &announce.from);
        if announce.display_name.trim().is_empty() || chosen.is_some() {
            let previous = match &chosen {
                Some(name) => self
                    .peer_display_names
                    .insert(announce.from.clone(), name.clone()),
                None => self.peer_display_names.remove(&announce.from),
            };
            if previous != chosen {
                if let Ok(json) = serde_json::to_string(&self.peer_display_names) {
                    self.set_pref(PEER_DISPLAY_NAMES, &json);
                }
                self.bump_content();
            }
        }
    }

    /// Nom de session à montrer en petit à côté du nom affiché, quand ils diffèrent.
    pub fn session_name_if_different<'a>(&self, username: &'a str) -> Option<&'a str> {
        (self.peer_display_name(username) != username).then_some(username)
    }
}

#[cfg(test)]
#[path = "../tests/test_app_profile.rs"]
mod tests;
