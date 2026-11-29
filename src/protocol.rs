//! Limites partagées du protocole réseau.

/// Version du protocole filaire ; les versions incompatibles sont rejetées.
///
/// 2 : annonces de découverte signées (Ed25519 dérivé de l'identité Noise).
/// 3 : les salons sont désignés par un identifiant immuable — `to_user` porte
///     `#<id>` et non plus `#<nom>`. Comme cette clé entre dans le hash des
///     messages, un pair resté en v2 calculerait des hashs différents : ses
///     accusés ne correspondraient à rien. Les deux versions se refusent donc.
pub const PROTOCOL_VERSION: u16 = 3;

pub const MAX_USERNAME_CHARS: usize = 64;

/// Au-delà de ce seuil, un transfert média nécessite l'accord du destinataire.
///
/// 50 Mio couvre les documents et photos réels (un gros PDF ou Word tourne
/// autour de 5–50 Mo, une photo haute résolution de 5–25 Mo) tout en bornant
/// ce qu'un pair peut écrire sans confirmation : avec `MAX_CONCURRENT_RECEIVES`
/// réceptions simultanées, le pire cas silencieux reste de l'ordre de 200 Mio
/// au lieu de plusieurs Gio.
pub const MEDIA_ACK_THRESHOLD_BYTES: u64 = 50 * 1024 * 1024;

/// Taille maximale absolue d'un transfert média individuel (2 Gio).
pub const MAX_MEDIA_TRANSFER_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub fn media_requires_ack(size_bytes: u64) -> bool {
    size_bytes > MEDIA_ACK_THRESHOLD_BYTES
}

pub fn valid_username(username: &str) -> bool {
    !username.trim().is_empty()
        && username == username.trim()
        && !username.starts_with('#')
        && username.chars().count() <= MAX_USERNAME_CHARS
        && !username.chars().any(char::is_control)
}

/// Longueur maximale d'un nom affiché, en caractères.
pub const MAX_DISPLAY_NAME_CHARS: usize = 32;

/// Nom affiché valide, débarrassé des espaces extérieurs ; `None` pour un nom vide, trop
/// long ou contenant un caractère de contrôle (retour à la ligne, tabulation…).
pub fn normalize_display_name(raw: &str) -> Option<String> {
    let name = raw.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_DISPLAY_NAME_CHARS
        && !name.chars().any(char::is_control);
    valid.then(|| name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_names_are_trimmed_bounded_and_single_line() {
        assert_eq!(
            normalize_display_name("  Hugo L. "),
            Some("Hugo L.".to_string())
        );
        assert_eq!(normalize_display_name("   "), None);
        assert_eq!(normalize_display_name("a\nb"), None);
        assert_eq!(
            normalize_display_name(&"é".repeat(32)),
            Some("é".repeat(32))
        );
        assert_eq!(normalize_display_name(&"é".repeat(33)), None);
        // Le « # » n'est interdit qu'aux noms de session (clés de salon).
        assert_eq!(normalize_display_name("#1"), Some("#1".to_string()));
    }

    #[test]
    fn media_ack_threshold_is_strict() {
        assert!(!media_requires_ack(MEDIA_ACK_THRESHOLD_BYTES));
        assert!(media_requires_ack(MEDIA_ACK_THRESHOLD_BYTES + 1));
    }

    #[test]
    fn usernames_are_bounded_and_unambiguous() {
        assert!(valid_username("alice"));
        assert!(!valid_username(""));
        assert!(!valid_username(" alice"));
        assert!(!valid_username("#group"));
        assert!(!valid_username(&"a".repeat(MAX_USERNAME_CHARS + 1)));
    }
}
