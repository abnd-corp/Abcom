use serde::{Deserialize, Serialize};
use std::net::SocketAddr;

/// Annonce réseau du nom affiché choisi par un utilisateur. Le nom de session (`from`)
/// reste l'identité ; une chaîne vide revient à ce nom de session.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct ProfileAnnounce {
    pub from: String,
    pub display_name: String,
}

/// Demande d'envoi d'une annonce de profil à une adresse TCP.
#[derive(Clone, Debug)]
pub struct ProfileRequest {
    pub to_peer: String,
    pub to_addr: SocketAddr,
    pub announce: ProfileAnnounce,
}
