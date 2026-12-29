use super::{AppState, ConversationId};
use crate::message::TypingIndicator;
use std::time::SystemTime;

impl AppState {
    /// Retient qui écrit et dans quelle conversation.
    ///
    /// Sans conversation (version antérieure), l'indicateur est ignoré : mieux vaut ne rien
    /// afficher que l'afficher au mauvais endroit. Idem pour un salon inconnu ou dont
    /// l'expéditeur n'est pas membre.
    pub fn set_user_typing(&mut self, indicator: &TypingIndicator) {
        let Some(conversation) = indicator.received_in() else {
            return;
        };
        if let ConversationId::Group(id) = &conversation {
            let member = self
                .get_group(id)
                .is_some_and(|group| group.members.contains(&indicator.from));
            if !member {
                return;
            }
        }
        self.typing_users
            .insert(indicator.from.clone(), (conversation, SystemTime::now()));
        self.bump_presence();
    }

    pub fn clear_typing_if_old(&mut self) {
        let now = SystemTime::now();
        let before = self.typing_users.len();
        self.typing_users.retain(|_, (_, time)| {
            now.duration_since(*time)
                .map(|d| d.as_secs() < 3)
                .unwrap_or(false)
        });
        if self.typing_users.len() != before {
            self.bump_presence();
        }
    }

    /// Qui écrit dans la conversation ouverte, par ordre alphabétique.
    pub fn typing_users_list(&self) -> Vec<String> {
        let open = self.selected_conversation_id();
        let mut names: Vec<String> = self
            .typing_users
            .iter()
            .filter(|(_, (conversation, _))| *conversation == open)
            .map(|(name, _)| name.clone())
            .collect();
        names.sort();
        names
    }
}

#[cfg(test)]
#[path = "../tests/test_app_typing.rs"]
mod tests;
