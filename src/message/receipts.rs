use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

use crate::app::ConversationId;

/// Indicateur: quelqu'un est en train d'écrire
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct TypingIndicator {
    pub from: String,
    /// Conversation visée : `#` pour « Tous », `#<id>` pour un salon, sinon le nom du
    /// destinataire. Absent chez les versions antérieures à la 1.0.0-beta.4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<String>,
}

impl TypingIndicator {
    /// « Tous » : aucun nom de pair ne commence par `#`, aucun identifiant de salon n'est vide.
    const EVERYONE: &str = "#";

    pub fn new(from: String, conversation: &ConversationId) -> Self {
        let target = conversation.message_target();
        Self {
            from,
            conversation: Some(target.unwrap_or_else(|| Self::EVERYONE.to_string())),
        }
    }

    /// Conversation où afficher l'indicateur **chez le destinataire** : un échange privé y porte
    /// le nom de l'expéditeur. `None` si l'expéditeur ne l'a pas dit.
    pub fn received_in(&self) -> Option<ConversationId> {
        let target = self.conversation.as_deref()?;
        Some(match target.strip_prefix('#') {
            Some("") => ConversationId::Broadcast,
            Some(group) => ConversationId::Group(group.to_string()),
            None => ConversationId::Peer(self.from.clone()),
        })
    }
}

/// Demande d'envoi d'un indicateur de frappe
#[derive(Clone, Debug)]
pub struct TypingRequest {
    pub to_peer: String,
    pub to_addr: SocketAddr,
    pub indicator: TypingIndicator,
}

/// Accusé de lecture d'un message
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ReadReceipt {
    pub from: String,
    pub to: String,
    pub message_hash: u64,
    pub timestamp: String,
}

/// Demande d'envoi d'un accusé de lecture
#[derive(Clone, Debug)]
pub struct ReadReceiptRequest {
    pub to_peer: String,
    pub to_addr: SocketAddr,
    pub receipt: ReadReceipt,
}

/// Accusé de réception d'un message (delivery ACK)
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct MessageAck {
    pub from: String,
    pub to: String,
    pub message_hash: u64,
    pub timestamp: String,
}

/// Demande d'envoi d'un ACK de livraison
#[derive(Clone, Debug)]
pub struct MessageAckRequest {
    pub to_peer: String,
    pub to_addr: SocketAddr,
    pub ack: MessageAck,
}

#[cfg(test)]
#[path = "../tests/test_message_receipts.rs"]
mod tests;
