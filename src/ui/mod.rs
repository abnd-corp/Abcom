use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui;
use tokio::sync::mpsc;

use crate::app::AppState;
use crate::message::{
    AppEvent, MediaAttachment, MediaProgress, MediaSendJob, MediaStreamOffer, NetworkSendRequest,
    ReadReceipt, ReadReceiptRequest,
};
use crate::platform::tray;
use crate::util::MutexExt;

pub use updates::UPDATE_AUTO_PREF;

mod appearance;
mod appearance_tab;
mod avatar;
mod chat_panel;
mod close_button;
mod colors;
pub mod composer;
mod credits;
mod custom_themes;
mod dialog;
mod emoji_picker;
mod events;
mod fonts;
mod gif_picker;
mod group_modal;
mod i18n;
mod input_bar;
mod markdown;
mod media;
mod notifications;
mod online_fonts;
mod outbound;
mod picker;
mod profile;
mod reactions;
mod search;
mod settings;
mod sidebar;
mod snapshot;
mod sound;
mod theme;
mod themes;
mod updates;

/// Nombre de messages affichés au départ et pas de chargement du fenêtrage
/// façon Discord (le fil charge 100 messages de plus en remontant).
pub(crate) const CHAT_WINDOW_STEP: usize = 100;

#[cfg(windows)]
/// Durée après laquelle le backend graphique est jugé sain. Un pilote fautif plante à
/// l'initialisation ou aux premières images : au-delà, un arrêt (fermeture de session
/// Windows, gestionnaire des tâches) n'est plus pris pour un plantage du backend.
const GPU_HEALTHY_AFTER: Duration = Duration::from_secs(5);

/// Emojis de réaction par défaut proposés avant tout historique d'usage,
/// façon Discord.
const DEFAULT_RECENT_EMOJIS: [&str; 6] = ["👍", "❤️", "😂", "😮", "😢", "🙏"];

/// Aperçu figé du message ciblé par une réponse en cours de composition.
/// Capturé au clic sur « répondre » pour ne pas re-verrouiller/rechercher
/// l'état à chaque frame pendant que le composeur est affiché.
pub(crate) struct ReplyTarget {
    pub(crate) message_hash: u64,
    pub(crate) author: String,
    pub(crate) content_snippet: String,
    pub(crate) media_thumb: Option<MediaAttachment>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum UiLanguage {
    French,
    English,
}

/// Onglet actif de la fenêtre Paramètres.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SettingsTab {
    Profile,
    General,
    Notifications,
    Appearance,
    Storage,
    Credits,
    License,
}

/// Onglet actif du sélecteur de contenu Klipy (GIF / Mèmes / Stickers).
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum GifPickerTab {
    #[default]
    Gif,
    Meme,
    Sticker,
}

/// Canaux vers les tâches réseau : les paquets courts partagent une commande
/// typée, le streaming média reste séparé.
pub(crate) struct NetworkChannels {
    pub(crate) event_rx: mpsc::Receiver<AppEvent>,
    /// Émetteur d'événements pour le travail lourd déporté hors du thread UI
    /// (copie d'un média vers Téléchargements), qui doit rendre son verdict.
    pub(crate) event_tx: mpsc::Sender<AppEvent>,
    pub(crate) send_tx: mpsc::Sender<NetworkSendRequest>,
    pub(crate) send_media_tx: mpsc::Sender<MediaSendJob>,
}

impl NetworkChannels {
    fn try_send(&self, request: impl Into<NetworkSendRequest>) -> bool {
        match self.send_tx.try_send(request.into()) {
            Ok(()) => true,
            Err(mpsc::error::TrySendError::Full(_)) => {
                crate::metrics::record_packet_dropped();
                tracing::warn!("commande réseau ignorée : file pleine");
                false
            }
            Err(mpsc::error::TrySendError::Closed(_)) => {
                crate::metrics::record_packet_dropped();
                tracing::warn!("commande réseau ignorée : canal fermé");
                false
            }
        }
    }

    /// Signaux non critiques : perte acceptable, mais comptée pour le diagnostic.
    fn try_send_best_effort(&self, request: impl Into<NetworkSendRequest>) {
        match self.send_tx.try_send(request.into()) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Closed(_)) => {
                crate::metrics::record_packet_dropped();
                tracing::debug!("signal réseau abandonné : canal fermé");
            }
            Err(mpsc::error::TrySendError::Full(_)) => {
                crate::metrics::record_packet_dropped();
                tracing::debug!("signal réseau abandonné : file pleine");
            }
        }
    }
}

/// Canaux créés par le runtime et transférés en bloc à l'interface.
pub struct UiRuntimeChannels {
    pub event_rx: mpsc::Receiver<AppEvent>,
    pub event_tx: mpsc::Sender<AppEvent>,
    pub send_tx: mpsc::Sender<NetworkSendRequest>,
    pub send_media_tx: mpsc::Sender<MediaSendJob>,
    pub media_offer_rx: mpsc::Receiver<MediaStreamOffer>,
    /// Magasin TOFU partagé : l'UI n'y touche que pour le ré-appairage explicite.
    pub trust: Arc<crate::network::secure::TrustStore>,
    /// Runtime des tâches de fond (pastille du lanceur Linux) ; absent dans les tests.
    pub runtime: Option<tokio::runtime::Handle>,
    /// Mise à jour automatique ; absente en développement, pour une instance secondaire et en test.
    pub update: Option<crate::update::UpdateHandle>,
}

/// Textures emoji décodées à la demande, indexées comme `emoji_registry::EMOJI_DATA`.
///
/// Les 323 PNG étaient décodés et téléversés en GPU au lancement même si le
/// sélecteur n'était jamais ouvert. La mutabilité intérieure permet de garder
/// les emprunts partagés du code de rendu.
#[derive(Default)]
pub struct EmojiTextures {
    cache: std::cell::RefCell<std::collections::HashMap<usize, Option<egui::TextureHandle>>>,
}

impl EmojiTextures {
    /// Texture d'un emoji, décodée au premier affichage puis mémorisée.
    pub fn get(&self, ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
        if let Some(cached) = self.cache.borrow().get(&index) {
            return cached.clone();
        }
        let decoded = crate::emoji_registry::EMOJI_DATA
            .get(index)
            .and_then(|(ch, bytes)| {
                let rgba = image::load_from_memory(bytes).ok()?.to_rgba8();
                let (w, h) = rgba.dimensions();
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [w as usize, h as usize],
                    rgba.as_raw(),
                );
                Some(ctx.load_texture(format!("emoji_{ch}"), image, egui::TextureOptions::LINEAR))
            });
        self.cache.borrow_mut().insert(index, decoded.clone());
        decoded
    }

    pub fn clear(&self) {
        self.cache.borrow_mut().clear();
    }
}

/// Index de recherche emoji et état de navigation du picker.
pub(crate) struct EmojiPickerState {
    pub(crate) textures: EmojiTextures,
    pub(crate) category: usize,
    pub(crate) map: std::collections::HashMap<String, usize>,
    pub(crate) alias_to_char: std::collections::HashMap<String, String>,
    pub(crate) aliases: Vec<String>,
    /// Suggestion sélectionnée dans le menu de complétion `:shortcode`.
    pub(crate) shortcode_selected: usize,
}

/// État du sélecteur de contenu Klipy (GIF / Mèmes / Stickers) : trois feeds
/// indépendants, l'onglet actif et la recherche partagée.
pub(crate) struct GifPickerState {
    pub(crate) show: bool,
    pub(crate) tab: GifPickerTab,
    /// Texte courant de la barre de recherche du sélecteur.
    pub(crate) query: String,
    /// Feed GIF — tendances et recherche Klipy /gifs/*.
    pub(crate) feed: crate::services::klipy::GifFeed,
    /// Feed Mèmes — tendances et recherche Klipy /static-memes/*.
    pub(crate) meme_feed: crate::services::klipy::GifFeed,
    /// Feed Stickers — tendances et recherche Klipy /stickers/*.
    pub(crate) sticker_feed: crate::services::klipy::GifFeed,
    /// Dernière frappe dans la recherche (anti-rebond avant requête).
    pub(crate) last_input: std::time::Instant,
    /// Le picker était ouvert à la frame précédente (détection de la
    /// fermeture pour libérer les aperçus du cache d'images egui).
    pub(crate) was_open: bool,
}

/// État de la zone de saisie : texte courant, position du curseur/sélection,
/// brouillons par conversation et pièces jointes en attente d'envoi.
pub(crate) struct ComposerState {
    pub(crate) text: String,
    pub(crate) cursor_char: usize,
    pub(crate) selection_anchor: Option<usize>,
    pub(crate) has_focus: bool,
    pub(crate) scroll_lines: f32,
    /// Texte non envoyé par conversation, restauré au changement d'onglet.
    pub(crate) drafts: std::collections::HashMap<Option<String>, String>,
    pub(crate) pending_attachments: Vec<PathBuf>,
    /// Combinaison d'envoi, persistée (`send_shortcut`).
    pub(crate) send_shortcut: composer::SendShortcut,
    /// Zone de la barre de saisie à la passe précédente.
    pub(crate) panel_rect: egui::Rect,
}

/// Recherche plein texte dans l'historique (Cmd/Ctrl+F).
#[derive(Default)]
pub(crate) struct SearchState {
    pub(crate) open: bool,
    pub(crate) query: String,
    /// Le champ doit prendre le focus au prochain rendu.
    pub(crate) focus_requested: bool,
    /// Requête déjà envoyée au stockage (évite de la relancer par frame).
    pub(crate) submitted: String,
    pub(crate) results: Vec<crate::message::ChatMessage>,
}

/// État des modales et panneaux superposés : création/gestion de salon,
/// renommage de contact, paramètres, liste des participants.
pub(crate) struct ModalsState {
    pub(crate) participants_open: bool,
    pub(crate) group_modal_open: bool,
    pub(crate) group_name_input: String,
    pub(crate) group_members_selected: std::collections::HashSet<String>,
    /// Salon ciblé par le modal de gestion (membres, départ…) ; None = fermé.
    pub(crate) group_manage_target: Option<String>,
    /// Action destructrice du modal de gestion en attente de confirmation.
    pub(crate) group_manage_confirm: Option<group_modal::GroupConfirmAction>,
    /// Renommage de contact : pair ciblé par la modale (None = fermée).
    pub(crate) rename_target: Option<String>,
    pub(crate) rename_input: String,
    /// Suppression de conversation : pair ciblé par la confirmation (None = fermée).
    pub(crate) delete_conversation_target: Option<String>,
    pub(crate) settings_open: bool,
    pub(crate) settings_tab: SettingsTab,
    /// Fiche d'un utilisateur ouverte (nom de session).
    pub(crate) profile_card: Option<String>,
    /// L'autorisation système des notifications est à relire (onglet ouvert, retour d'une
    /// autre application comme Réglages Système).
    pub(crate) notification_permission_stale: bool,
    /// Pair dont la clé a changé (TOFU `Mismatch`) et clé qu'il a présentée :
    /// la modale propose de ré-épingler **celle-ci**. None = aucune alerte.
    pub(crate) key_mismatch: Option<(String, Vec<u8>)>,
}

/// État des médias du fil : caches de textures (éviction LRU), visionneuse
/// plein écran, et réception/décision des offres de transfert volumineux.
pub(crate) struct MediaState {
    /// Textures des médias image, indexées par identifiant (None = échec/non-image).
    pub(crate) textures: std::collections::HashMap<String, Option<egui::TextureHandle>>,
    /// Identifiant du média affiché en grand dans la visionneuse (None = fermée).
    pub(crate) viewer: Option<String>,
    /// Réception des offres de médias volumineux (au-delà du seuil d'accord) à accepter/refuser.
    pub(crate) offer_rx: mpsc::Receiver<MediaStreamOffer>,
    /// Offres de médias volumineux en attente de décision (bandeau).
    pub(crate) pending_offers: Vec<MediaStreamOffer>,
    /// Progression des transferts média en cours, par identifiant.
    pub(crate) progress: std::collections::HashMap<String, MediaProgress>,
    /// URLs des GIFs actuellement dans le fil rendu : celles qui en sortent
    /// (changement de conversation, drain) sont retirées du cache d'images.
    pub(crate) known_gif_urls: std::collections::HashSet<String>,
    /// Ordre d'accès des textures médias (éviction LRU, cf. `media_texture`).
    pub(crate) texture_lru: Vec<String>,
    /// Texture pleine résolution de la visionneuse, libérée à sa fermeture
    /// (le fil n'affiche que des textures réduites).
    pub(crate) viewer_texture: Option<(String, egui::TextureHandle)>,
    /// La copie locale de ce média existe-t-elle ? Mémorisé pour ne pas
    /// interroger le disque à chaque frame (cf. `media_presence`).
    pub(crate) presence: std::collections::HashMap<String, bool>,
}

/// État de l'application UI
pub(crate) struct AbcomApp {
    pub(crate) state: Arc<Mutex<AppState>>,
    /// Empreinte de notre clé publique (identité Noise), affichée dans les
    /// Paramètres pour vérification hors-bande entre utilisateurs.
    pub(crate) identity_fingerprint: String,
    /// Une passphrase de salon est active (handshake XXpsk3).
    pub(crate) psk_active: bool,
    /// Icône résidente (barre de menus / zone de notification). `None` si le
    /// système n'a pas de tray : la croix quitte alors comme avant.
    pub(crate) tray: Option<tray::Tray>,
    /// La création du tray a échoué : ne pas réessayer à chaque frame.
    pub(crate) tray_init_failed: bool,
    /// Lancement à l'ouverture de session : se replier dans le tray dès qu'il existe.
    pub(crate) start_minimized: bool,
    /// Un hôte peut afficher l'icône (cf. `tray::host_available`) ; sinon pas de tray.
    pub(crate) tray_host: bool,
    /// Fenêtre repliée dans le tray : aucun rendu, aucun repaint programmé,
    /// les événements réseau mettent l'état à jour et notifient nativement.
    pub(crate) window_hidden: bool,
    /// Fermeture réelle demandée (menu tray « Quitter ») : laisse passer le
    /// close_requested au lieu de cacher.
    pub(crate) really_quit: bool,
    /// Réglages de l'onglet Notifications (persistés).
    pub(crate) notifications: notifications::NotificationSettings,
    /// Non-lus sur l'icône de l'application (Dock, barre des tâches, lanceur Linux).
    pub(crate) app_badge: crate::platform::attention::AppBadge,
    /// Total des non-lus et ce dont il dépend : recalculé seulement au changement.
    pub(crate) unread_total: usize,
    pub(crate) unread_total_key: Option<(u64, Option<String>, bool)>,
    /// Clignotement demandé par un événement, émis à la passe suivante.
    pub(crate) pending_attention: bool,
    /// Lancement au démarrage de session activé (persisté + état système).
    pub(crate) autostart_enabled: bool,
    pub(crate) update: Option<crate::update::UpdateHandle>,
    /// Mise à jour automatique activée (persisté).
    pub(crate) update_auto: bool,
    /// Moment où cette version sera déclarée saine (mise à jour confirmée, copie de secours retirée).
    pub(crate) update_health_due: Option<std::time::Instant>,
    pub(crate) net: NetworkChannels,
    pub(crate) composer: ComposerState,
    pub(crate) show_attachment_menu: bool,
    pub(crate) show_emoji_picker: bool,
    /// Bouton emoji de la barre de saisie : ancre de la popup, qui s'affiche
    /// juste au-dessus de lui comme celle des réactions au-dessus de leur « + ».
    pub(crate) emoji_btn_rect: egui::Rect,
    pub(crate) gif_picker: GifPickerState,
    pub(crate) last_notification: Option<String>,
    pub(crate) notification_time: std::time::Instant,
    pub(crate) has_unread: bool,
    pub(crate) window_focused: bool,
    pub(crate) emoji: EmojiPickerState,
    pub(crate) modals: ModalsState,
    pub(crate) last_typing_broadcast: std::time::Instant,
    /// Accusés prêts mais retenus jusqu'au commit du message correspondant
    /// (cf. `AppEvent::MessagesPersisted`), par hash.
    pub(crate) pending_acks: std::collections::HashMap<u64, Vec<NetworkSendRequest>>,
    pub(crate) last_retry_time: std::time::Instant,
    pub(crate) muted_conversations: notifications::MutedConversations,
    /// 0 = none, 1 = pick files, 2 = pick folder (deferred to next frame to avoid AppKit conflict)
    pub(crate) pending_picker: u8,
    pub(crate) ui_language: UiLanguage,
    /// Préférence de thème : egui suit le système et détecte ses changements
    /// en cours d'exécution, ce que notre détection au démarrage ne faisait pas.
    /// Apparence choisie, appliquée au contexte à chaque changement.
    pub(crate) appearance: appearance::Appearance,
    /// Dernière apparence appliquée au contexte (`None` avant la première image).
    applied_appearance: Option<(
        appearance::Appearance,
        u64,
        u64,
        bool,
        Option<crate::platform::system_theme::SystemTheme>,
    )>,
    /// Polices importées par l'utilisateur.
    pub(crate) fonts: fonts::FontStore,
    /// Remplace le sélecteur natif de fichier de police (tests) : `None` ouvre la feuille native.
    pub(crate) font_picker: Option<Box<dyn FnMut() -> Option<PathBuf>>>,
    /// Zone qui attend un fichier de police : sélecteur à ouvrir à la frame suivante.
    pub(crate) pending_font_pick: Option<appearance_tab::FontPick>,
    /// Zone pour laquelle un sélecteur est ouvert.
    font_pick_zone: Option<appearance_tab::FontPick>,
    /// Catalogue de polices en ligne (désactivé tant que l'utilisateur ne l'a pas autorisé).
    pub(crate) online: online_fonts::OnlineFonts,
    /// État de l'onglet Apparence des Paramètres.
    pub(crate) appearance_ui: appearance_tab::AppearanceUi,
    /// Thèmes personnels, lus dans le dossier des données.
    pub(crate) themes: custom_themes::ThemeStore,
    /// Dernière apparence écrite dans les préférences.
    persisted_appearance: appearance::Appearance,
    /// Dernière ventilation de l'occupation disque (onglet Stockage).
    /// `None` tant que le calcul, qui parcourt des dossiers, n'a pas répondu.
    pub(crate) storage_usage: Option<crate::app::usage::Usage>,
    /// Aperçu de la purge : ce qu'une passe libérerait aux réglages courants.
    /// Recalculé à chaque changement de réglage, invalidé par la purge réelle.
    pub(crate) purge_preview: Option<crate::app::media::GcReport>,
    /// Un calcul est déjà en vol. Sans ces verrous, l'onglet redemandait le
    /// parcours à chaque frame tant que la réponse n'était pas arrivée — et
    /// chaque demande ouvre un thread qui relit tout le dossier `media/`.
    pub(crate) storage_scan_pending: bool,
    pub(crate) purge_preview_pending: bool,
    /// Réglages de conservation en cours d'édition. Copiés depuis les
    /// préférences à l'ouverture : un `DragValue` a besoin d'une cible
    /// mutable, et écrire en base à chaque pixel de glissement est exclu.
    pub(crate) retention_days: u32,
    /// La purge doit-elle emporter aussi les images du fil ? Faux par défaut.
    pub(crate) purge_includes_images: bool,
    /// Début de la session, pour juger le backend graphique sur sa tenue.
    /// Windows seulement, comme le repli D3D12/Vulkan qu'il sert à valider.
    #[cfg(windows)]
    pub(crate) started_at: std::time::Instant,
    /// Le backend a déjà été validé : on n'y revient plus de la session.
    #[cfg(windows)]
    pub(crate) gpu_backend_confirmed: bool,
    /// Textures d'avatars, indexées par nom d'utilisateur (cache de rendu).
    pub(crate) avatar_textures: std::collections::HashMap<String, egui::TextureHandle>,
    /// Pairs auxquels notre avatar a déjà été envoyé (évite les répétitions).
    pub(crate) avatar_sent_to: std::collections::HashSet<String>,
    /// Pairs qui ont reçu notre nom affiché depuis leur dernière découverte.
    pub(crate) profile_sent_to: std::collections::HashSet<String>,
    /// Saisie du nom affiché (Paramètres → Profil) et son dernier refus.
    pub(crate) profile_name_input: String,
    pub(crate) profile_name_invalid: bool,
    /// Sélection d'image de profil différée (sélecteur natif, voir `update`).
    pub(crate) pending_avatar_pick: bool,
    /// Export de conversation demandé : sélecteur natif ouvert à la frame suivante.
    pub(crate) pending_export: bool,
    pub(crate) media: MediaState,
    /// Ligne dont la barre d'actions au survol est affichée : (index absolu
    /// dans le fil, hash du message). L'index désambiguïse les messages au
    /// hash identique (anciens messages sans nonce) : une seule barre à la fois.
    pub(crate) hover_toolbar_target: Option<(usize, u64)>,
    /// Message ciblé par le picker de réaction ouvert (None = fermé), avec le
    /// rectangle d'ancrage du bouton "+" pour positionner la popup.
    pub(crate) reaction_picker_open: Option<(u64, egui::Rect)>,
    /// Emojis récemment utilisés en réaction (MRU, la plus récente en tête).
    pub(crate) recent_reaction_emojis: Vec<String>,
    /// Message ciblé par une réponse en cours de composition (None = aucune).
    pub(crate) replying_to: Option<ReplyTarget>,
    /// Message vers lequel faire défiler le fil au prochain rendu (clic sur
    /// une citation de réponse, façon Discord).
    pub(crate) scroll_to_message: Option<u64>,
    /// Message brièvement surligné après un saut (flash qui s'estompe).
    pub(crate) highlight_message: Option<(u64, std::time::Instant)>,
    /// Messages très longs dépliés par l'utilisateur (« Afficher la suite »),
    /// par hash — les autres restent repliés en aperçu.
    pub(crate) expanded_messages: std::collections::HashSet<u64>,
    /// Des pairs sont en train d'écrire (instantané mis à jour par
    /// `process_events`) : impose un repaint de repli court pour faire
    /// expirer l'indicateur même sans nouvel événement réseau.
    pub(crate) typing_active: bool,
    /// Cache dérivé du fil (lignes pré-calculées, markdown memoïsé).
    pub(crate) chat_cache: snapshot::ChatCache,
    /// Cache dérivé de la barre latérale et de la barre de saisie.
    pub(crate) sidebar_cache: snapshot::SidebarCache,
    /// Fenêtrage du fil : nombre de messages rendus (les plus récents).
    pub(crate) chat_visible_count: usize,
    /// Hauteur de contenu avant extension de la fenêtre : sert à compenser
    /// l'offset de scroll à la frame suivante (pas de saut visuel).
    pub(crate) chat_prepend_fix: Option<f32>,
    /// Une page d'historique plus ancienne est en cours de chargement
    /// (évite les demandes répétées pendant le vol de la requête).
    pub(crate) loading_older: bool,
    pub(crate) search: SearchState,
    /// Magasin TOFU, pour le seul ré-appairage explicite (cf. `modals.key_mismatch`).
    pub(crate) trust: Arc<crate::network::secure::TrustStore>,
    /// Accusés déjà émis par destinataire : sans ce mémo, chaque ouverture rediffusait toute la fenêtre.
    pub(crate) read_receipts_sent:
        std::collections::HashMap<String, std::collections::HashSet<u64>>,
    /// Verdicts des sélecteurs de fichiers natifs, qui vivent hors du thread
    /// de rendu (cf. `picker`).
    pub(crate) picker_tx: std::sync::mpsc::Sender<picker::PickerOutcome>,
    picker_rx: std::sync::mpsc::Receiver<picker::PickerOutcome>,
}

impl AbcomApp {
    pub(crate) fn new(
        state: Arc<Mutex<AppState>>,
        identity_fingerprint: String,
        psk_active: bool,
        channels: UiRuntimeChannels,
    ) -> Self {
        // Index emoji construit sur le registre statique : aucun décodage ici.
        let characters: Vec<String> = crate::emoji_registry::EMOJI_DATA
            .iter()
            .map(|(ch, _)| (*ch).to_string())
            .collect();
        let emoji_map: std::collections::HashMap<String, usize> = characters
            .iter()
            .enumerate()
            .map(|(i, ch)| (ch.clone(), i))
            .collect();
        let (alias_to_char, aliases) = emoji_picker::build_emoji_shortcode_index(&characters);
        let (picker_tx, picker_rx) = std::sync::mpsc::channel();
        let profile_name_input = state
            .lock_safe()
            .my_display_name
            .clone()
            .unwrap_or_default();
        // Préférences persistées (table kv).
        let (
            notifications,
            muted_conversations,
            autostart_enabled,
            update_auto,
            retention_days,
            purge_includes_images,
            saved_appearance,
            themes_dir,
            send_shortcut,
        ) = {
            let s = state.lock_safe();
            (
                notifications::NotificationSettings::load(&s),
                notifications::load_muted(&s),
                s.pref_bool("autostart", false) && crate::platform::autostart::is_supported(),
                s.pref_bool(UPDATE_AUTO_PREF, true),
                s.retention_days(),
                s.purge_includes_images(),
                appearance::Appearance::from_pref(s.pref_str(appearance::Appearance::PREF_KEY)),
                s.media_dir()
                    .parent()
                    .map(|data| data.join("themes"))
                    .unwrap_or_else(|| PathBuf::from("themes")),
                composer::SendShortcut::from_pref(s.pref_str(composer::SendShortcut::PREF_KEY)),
            )
        };
        let themes = custom_themes::ThemeStore::load(&themes_dir);
        let fonts = fonts::FontStore::load(&themes_dir.with_file_name("fonts"));
        let mut saved_appearance = saved_appearance;
        let theme_missing = saved_appearance.drop_missing_custom(&themes);

        let mut app = Self {
            state,
            identity_fingerprint,
            psk_active,
            net: NetworkChannels {
                event_rx: channels.event_rx,
                event_tx: channels.event_tx,
                send_tx: channels.send_tx,
                send_media_tx: channels.send_media_tx,
            },
            media: MediaState {
                textures: std::collections::HashMap::new(),
                viewer: None,
                offer_rx: channels.media_offer_rx,
                pending_offers: Vec::new(),
                progress: std::collections::HashMap::new(),
                known_gif_urls: std::collections::HashSet::new(),
                texture_lru: Vec::new(),
                viewer_texture: None,
                presence: std::collections::HashMap::new(),
            },
            composer: ComposerState {
                text: String::new(),
                cursor_char: 0,
                selection_anchor: None,
                has_focus: false,
                scroll_lines: 0.0,
                drafts: std::collections::HashMap::new(),
                pending_attachments: Vec::new(),
                send_shortcut,
                panel_rect: egui::Rect::NOTHING,
            },
            show_attachment_menu: false,
            show_emoji_picker: false,
            emoji_btn_rect: egui::Rect::NOTHING,
            gif_picker: GifPickerState {
                show: false,
                tab: GifPickerTab::Gif,
                query: String::new(),
                feed: crate::services::klipy::GifFeed::new(
                    crate::services::klipy::ContentKind::Gif,
                ),
                meme_feed: crate::services::klipy::GifFeed::new(
                    crate::services::klipy::ContentKind::Meme,
                ),
                sticker_feed: crate::services::klipy::GifFeed::new(
                    crate::services::klipy::ContentKind::Sticker,
                ),
                last_input: std::time::Instant::now(),
                was_open: false,
            },
            last_notification: None,
            notification_time: std::time::Instant::now(),
            has_unread: false,
            window_focused: true,
            emoji: EmojiPickerState {
                textures: EmojiTextures::default(),
                category: 0,
                map: emoji_map,
                alias_to_char,
                aliases,
                shortcode_selected: 0,
            },
            modals: ModalsState {
                profile_card: None,
                notification_permission_stale: true,
                participants_open: false,
                group_modal_open: false,
                group_name_input: String::new(),
                group_members_selected: std::collections::HashSet::new(),
                group_manage_target: None,
                group_manage_confirm: None,
                rename_target: None,
                delete_conversation_target: None,
                rename_input: String::new(),
                settings_open: false,
                settings_tab: SettingsTab::General,
                key_mismatch: None,
            },
            last_typing_broadcast: std::time::Instant::now(),
            pending_acks: std::collections::HashMap::new(),
            last_retry_time: std::time::Instant::now(),
            muted_conversations,
            pending_picker: 0,
            ui_language: UiLanguage::French,
            appearance: saved_appearance.clone(),
            applied_appearance: None,
            fonts,
            font_picker: None,
            pending_font_pick: None,
            font_pick_zone: None,
            online: online_fonts::OnlineFonts::real(),
            themes,
            appearance_ui: appearance_tab::AppearanceUi::default(),
            persisted_appearance: saved_appearance,
            storage_usage: None,
            purge_preview: None,
            storage_scan_pending: false,
            purge_preview_pending: false,
            retention_days,
            purge_includes_images,
            #[cfg(windows)]
            started_at: std::time::Instant::now(),
            #[cfg(windows)]
            gpu_backend_confirmed: false,
            avatar_textures: std::collections::HashMap::new(),
            avatar_sent_to: std::collections::HashSet::new(),
            profile_sent_to: std::collections::HashSet::new(),
            profile_name_input,
            profile_name_invalid: false,
            pending_avatar_pick: false,
            pending_export: false,
            hover_toolbar_target: None,
            reaction_picker_open: None,
            recent_reaction_emojis: DEFAULT_RECENT_EMOJIS
                .iter()
                .map(|s| s.to_string())
                .collect(),
            replying_to: None,
            scroll_to_message: None,
            highlight_message: None,
            expanded_messages: std::collections::HashSet::new(),
            typing_active: false,
            tray: None,
            tray_init_failed: false,
            start_minimized: false,
            tray_host: true,
            window_hidden: false,
            really_quit: false,
            notifications,
            app_badge: crate::platform::attention::AppBadge::new(channels.runtime.as_ref()),
            unread_total: 0,
            unread_total_key: None,
            pending_attention: false,
            autostart_enabled,
            update_health_due: channels
                .update
                .is_some()
                .then(|| std::time::Instant::now() + crate::update::apply::HEALTHY_AFTER),
            update: channels.update,
            update_auto,
            chat_cache: snapshot::ChatCache::default(),
            sidebar_cache: snapshot::SidebarCache::default(),
            chat_visible_count: CHAT_WINDOW_STEP,
            chat_prepend_fix: None,
            loading_older: false,
            search: SearchState::default(),
            trust: channels.trust,
            read_receipts_sent: std::collections::HashMap::new(),
            picker_tx,
            picker_rx,
        };
        if theme_missing {
            app.notify(app.t(i18n::THEME_PERSONNEL_INTROUVABLE));
        }
        app
    }

    /// Libellé du catalogue dans la langue active.
    pub(crate) fn t(&self, entry: i18n::Entry) -> &'static str {
        entry.get(self.ui_language)
    }

    /// Rafraîchit les caches dérivés si l'état a changé (génération) — sinon la
    /// frame se rend sans reprendre le verrou ni rien re-dériver.
    pub(crate) fn refresh_caches(&mut self, ctx: &egui::Context) {
        {
            let theme = theme::current(ctx);
            let s = self.state.lock_safe();
            self.sidebar_cache.refresh(&s);
            let rebuilt = self.chat_cache.refresh(
                &s,
                self.ui_language,
                &self.emoji.map,
                ctx.theme() == egui::Theme::Dark,
                &theme,
            );
            drop(s);
            if let Some(conv_changed) = rebuilt {
                if conv_changed {
                    self.chat_visible_count = CHAT_WINDOW_STEP;
                    self.chat_prepend_fix = None;
                }
                // Les GIFs sortis du fil (changement de conversation ou
                // expiration du ring-buffer) libèrent leurs frames décodées.
                for url in self
                    .media
                    .known_gif_urls
                    .difference(&self.chat_cache.gif_urls)
                {
                    ctx.forget_image(url);
                }
                self.media.known_gif_urls = self.chat_cache.gif_urls.clone();
            }
        }
    }

    /// Panneaux, fenêtres et surcouches de l'application, dans l'ordre imposé par egui.
    pub(crate) fn show_app(&mut self, root: &mut egui::Ui) {
        let ctx = root.ctx().clone();
        let ctx = &ctx;

        // Avant les panneaux : une combinaison consommée ici ne sera pas
        // réinterprétée par un widget dans la même frame.
        self.handle_shortcuts(ctx);
        self.submit_search();

        // Ordre imposé par egui : panneaux latéraux, puis bas, puis central.
        self.show_sidebar_panel(root);
        let (emoji_btn_clicked, gif_btn_clicked) = self.show_input_bar(root);
        self.show_notification(ctx);
        self.show_emoji_picker_window(ctx, emoji_btn_clicked);
        self.show_gif_picker_window(ctx, gif_btn_clicked);
        self.render_group_modal(ctx);
        self.render_group_manage_modal(ctx);
        self.show_central_panel(root);
        self.show_reaction_emoji_picker(ctx);
        self.render_settings(ctx);
        self.show_media_viewer(ctx);
        self.show_search(ctx);

        // Repaint de repli : les événements réseau réveillent déjà l'UI
        // (cf. notify.rs), il ne reste à couvrir que les états transitoires
        // à expiration temporelle. Au repos : une frame toutes les 5 s
        // (nettoyage des pairs inactifs), soit un CPU/GPU quasi nul.
        let fallback = if self.last_notification.is_some() || self.highlight_message.is_some() {
            Duration::from_millis(500) // expiration notification / flash de surlignage
        } else if self.typing_active {
            Duration::from_secs(1) // expiration de l'indicateur « écrit… »
        } else if !self.window_focused {
            Duration::from_secs(30) // visible en arrière-plan : quasi dormant
        } else {
            Duration::from_secs(5) // tick periodic_tasks
        };
        ctx.request_repaint_after(fallback);
    }

    /// Applique l'apparence au contexte quand elle a changé, puis l'enregistre.
    ///
    /// L'écriture attend que le bouton de la souris soit relâché : un curseur
    /// qu'on fait glisser change l'apparence à chaque image, et la base n'a pas
    /// à garder chaque valeur intermédiaire.
    pub(crate) fn sync_appearance(&mut self, ctx: &egui::Context) {
        self.online_poll();
        if !self.appearance.online_fonts_allowed && self.online.download.is_some() {
            self.online_cancel();
        }
        if self.appearance.drop_missing_custom(&self.themes) {
            self.notify(self.t(i18n::THEME_PERSONNEL_INTROUVABLE));
        }
        let previews = self.appearance_ui.previews;
        let key = (
            self.appearance.clone(),
            self.themes.revision,
            self.fonts.revision,
            previews,
            crate::platform::system_theme::current(),
        );
        if self.applied_appearance.as_ref() != Some(&key) {
            let failed = appearance::apply_appearance(
                ctx,
                &self.appearance,
                &self.themes,
                &self.fonts,
                previews,
            );
            if failed > 0 {
                self.notify(self.t(i18n::POLICE_INDISPONIBLE));
            }
            self.applied_appearance = Some(key);
            // Les styles posés en cours d'image ne valent qu'à la suivante.
            ctx.request_repaint();
        }
        let dragging = ctx.input(|input| input.pointer.any_down());
        if !dragging && self.themes.has_unsaved() {
            if let Err(err) = self.themes.flush() {
                tracing::warn!("thèmes non enregistrés : {err}");
                self.notify(self.t(i18n::THEME_NON_ENREGISTRE));
            }
        }
        if !dragging && self.persisted_appearance != self.appearance {
            self.state
                .lock_safe()
                .set_pref(appearance::Appearance::PREF_KEY, &self.appearance.to_pref());
            self.persisted_appearance = self.appearance.clone();
        }
    }

    /// Le clavier appartient à une boîte ouverte ou à un autre champ de texte, pas à la zone de saisie.
    ///
    /// Les boîtes sont lues dans l'état de l'application autant que dans egui : à leur première
    /// image, la zone de saisie est rendue avant elles et egui ne les connaît pas encore.
    pub(crate) fn keyboard_elsewhere(&self, ctx: &egui::Context) -> bool {
        self.search.open
            || self.media.viewer.is_some()
            || self.modals.settings_open
            || self.modals.group_modal_open
            || self.modals.group_manage_target.is_some()
            || self.modals.participants_open
            || self.modals.profile_card.is_some()
            || self.modals.rename_target.is_some()
            || self.modals.delete_conversation_target.is_some()
            || self.modals.key_mismatch.is_some()
            || ctx.memory(|m| m.top_modal_layer().is_some())
            || ctx.text_edit_focused()
    }

    /// Sauvegarde le texte courant dans les drafts pour la conversation active
    pub(crate) fn save_draft(&mut self) {
        let selected_conv = self.state.lock_safe().selected_conversation.clone();
        self.composer
            .drafts
            .insert(selected_conv, self.composer.text.clone());
    }

    /// Charge le texte pour une conversation donnée et met à jour l'input
    pub(crate) fn load_draft(&mut self, conversation: Option<String>) {
        let draft = self
            .composer
            .drafts
            .get(&conversation)
            .cloned()
            .unwrap_or_default();
        self.composer.text = draft;
        self.composer.cursor_char = 0;
        self.composer.selection_anchor = None;
        self.composer.has_focus = false;
        self.composer.scroll_lines = 0.0;
    }

    /// Change vers une nouvelle conversation, sauvegardant le draft actuel et chargeant celui de la nouvelle
    pub(crate) fn switch_conversation(&mut self, new_conversation: Option<String>) {
        self.save_draft();
        self.state.lock_safe().selected_conversation = new_conversation.clone();
        self.load_draft(new_conversation.clone());

        // ReadReceipts différés pour tous les messages reçus dans cette
        // conversation (privée, salon #… ou « Tous »).
        self.send_read_receipts_for_conversation(new_conversation);
    }

    /// Applique les raccourcis globaux. Appelé avant le rendu des panneaux
    /// pour que la combinaison soit consommée avant qu'un widget la voie.
    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::SETTINGS)) {
            self.modals.settings_open = !self.modals.settings_open;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::SEARCH)) {
            self.search.open = true;
            self.search.focus_requested = true;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::CLOSE_OVERLAY)) {
            self.close_topmost_overlay();
        }

        let step = if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::NEXT_CONVERSATION)) {
            1
        } else if ctx.input_mut(|i| i.consume_shortcut(&shortcuts::PREV_CONVERSATION)) {
            -1
        } else {
            0
        };
        if step != 0 {
            self.cycle_conversation(step);
        }
    }

    /// Ferme la surcouche visible la plus haute, dans l'ordre où l'utilisateur
    /// s'attend à les voir disparaître.
    fn close_topmost_overlay(&mut self) {
        if self.media.viewer.take().is_some() {
            return;
        }
        for open in [
            &mut self.gif_picker.show,
            &mut self.show_emoji_picker,
            &mut self.modals.settings_open,
            &mut self.modals.group_modal_open,
            &mut self.search.open,
            &mut self.modals.participants_open,
        ] {
            if *open {
                *open = false;
                return;
            }
        }
        self.modals.rename_target = None;
        self.modals.delete_conversation_target = None;
        self.modals.group_manage_target = None;
        self.modals.profile_card = None;
    }

    /// Passe à la conversation suivante ou précédente de la barre latérale.
    fn cycle_conversation(&mut self, step: isize) {
        // Même ordre que la sidebar : « Tous », puis les pairs, puis les salons.
        let mut keys: Vec<Option<String>> = vec![None];
        keys.extend(
            self.sidebar_cache
                .peers
                .iter()
                .map(|peer| Some(peer.username.clone())),
        );
        keys.extend(
            self.sidebar_cache
                .groups
                .iter()
                .map(|group| Some(format!("#{}", group.name))),
        );
        if keys.len() < 2 {
            return;
        }

        let current = self.state.lock_safe().selected_conversation.clone();
        let index = keys.iter().position(|k| *k == current).unwrap_or(0) as isize;
        let next = (index + step).rem_euclid(keys.len() as isize) as usize;
        let target = keys[next].clone();
        self.switch_conversation(target.clone());
        if let Some(conv) = target {
            self.state.lock_safe().mark_conversation_read(&conv);
        }
    }

    /// Envoie un ReadReceipt pour chaque message reçu d'un autre pair dans la
    /// conversation donnée : pair (privé), `#nom` (salon) ou `None` (« Tous »).
    /// En salon/« Tous », l'accusé est diffusé à tous les membres en ligne
    /// pour que chacun voie le même détail « … » reçu/lu.
    pub(crate) fn send_read_receipts_for_conversation(&mut self, conv: Option<String>) {
        let s = self.state.lock_safe();
        let my_name = s.my_username.clone();
        let now = jiff::ZonedDateTime::now().strftime("%H:%M").to_string();

        let mut receipts: Vec<ReadReceiptRequest> = Vec::new();
        for m in s.messages.iter().filter(|m| m.from != my_name) {
            let in_conv = match (conv.as_deref(), m.to_user.as_deref()) {
                (None, None) => true,
                (Some(c), Some(t)) if c.starts_with('#') => t == c,
                (Some(c), Some(t)) => m.from == c && t == my_name,
                _ => false,
            };
            if !in_conv {
                continue;
            }
            let hash = crate::app::AppState::message_hash(m);
            for (recipient, addr) in s.receipt_recipients(m) {
                // Delta : ce destinataire a-t-il déjà reçu cet accusé ?
                if self
                    .read_receipts_sent
                    .get(&recipient)
                    .is_some_and(|sent| sent.contains(&hash))
                {
                    continue;
                }
                receipts.push(ReadReceiptRequest {
                    to_peer: recipient.clone(),
                    to_addr: addr,
                    receipt: ReadReceipt {
                        from: my_name.clone(),
                        to: recipient,
                        message_hash: hash,
                        timestamp: now.clone(),
                    },
                });
            }
        }
        drop(s);

        for req in receipts {
            let recipient = req.to_peer.clone();
            let hash = req.receipt.message_hash;
            // Marqué envoyé seulement si l'émission aboutit : l'inscrire avant
            // condamnait l'accusé à ne jamais partir dès que la file d'envoi
            // était pleine, puisqu'il était alors considéré comme déjà remis.
            if self.net.try_send(req) {
                self.read_receipts_sent
                    .entry(recipient)
                    .or_default()
                    .insert(hash);
            }
        }
    }
}

impl AbcomApp {
    /// Replie la fenêtre dans le tray : rendu stoppé, textures libérées
    /// (elles seront rechargées paresseusement à la réouverture). Sur macOS,
    /// l'application quitte aussi le Dock (politique Accessory) : elle ne
    /// vit plus que dans la barre de menus.
    pub(crate) fn hide_to_tray(&mut self, ctx: &egui::Context) {
        // Windows : on garde la fenêtre « visible » pour l'OS mais hors écran
        // et hors barre des tâches, sinon (SW_HIDE) egui cesse d'être appelé
        // et le menu du tray devient inerte. Ailleurs, masquage classique.
        #[cfg(windows)]
        tray::win::hide_offscreen();
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));

        set_dock_visible(false);
        self.window_hidden = true;
        self.window_focused = false;

        // Purge mémoire : textures GPU et caches d'images.
        self.media.textures.clear();
        self.media.texture_lru.clear();
        self.avatar_textures.clear();
        self.media.viewer_texture = None;
        self.media.viewer = None;
        for url in &self.media.known_gif_urls {
            ctx.forget_image(url);
        }
        self.forget_gif_previews(ctx);
        // Emojis : libérés aussi, re-décodés en arrière-plan au retour.
        self.emoji.textures.clear();
        self.chat_cache.invalidate();
        // Images du chargeur egui_extras (GIF, aperçus Klipy) : elles survivaient
        // au repli parce que seules les nôtres étaient libérées.
        ctx.forget_all_images();
        // Libérer ne suffit pas : sans ceci le RSS ne bouge pas.
        release_memory_to_os();
    }

    /// Une seule fois, après la tentative de création du tray : sans tray, la fenêtre
    /// reste affichée pour que l'application ne soit jamais invisible et injoignable.
    pub(crate) fn apply_start_minimized(&mut self, ctx: &egui::Context) {
        if !std::mem::take(&mut self.start_minimized) {
            return;
        }
        if self.tray.is_some() {
            tracing::info!("démarrage réduit dans le tray");
            self.hide_to_tray(ctx);
        } else {
            tracing::info!("démarrage réduit impossible sans tray : fenêtre affichée");
        }
    }

    /// Restaure la fenêtre depuis le tray et resynchronise l'affichage
    /// (l'état est déjà à jour : seuls les caches de rendu se reconstruisent).
    pub(crate) fn show_from_tray(&mut self, ctx: &egui::Context) {
        if !self.window_hidden {
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            return;
        }
        self.window_hidden = false;
        set_dock_visible(true);
        #[cfg(windows)]
        tray::win::restore_onscreen();
        #[cfg(not(windows))]
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        self.chat_cache.invalidate();
        ctx.request_repaint();
    }

    /// Applique ce que les sélecteurs natifs ont rendu depuis la dernière
    /// frame. Le décodage d'un avatar a lieu ici, sur le thread de l'UI :
    /// l'image est petite et l'état qu'elle met à jour n'est pas partagé.
    fn apply_picker_outcomes(&mut self) {
        while let Ok(outcome) = self.picker_rx.try_recv() {
            match outcome {
                picker::PickerOutcome::Attachments(paths) => {
                    let label = if paths.len() == 1 && paths[0].is_dir() {
                        self.t(i18n::DOSSIER_AJOUTE)
                    } else {
                        self.t(i18n::FICHIERS_AJOUTES)
                    };
                    for path in paths {
                        if !self.composer.pending_attachments.contains(&path) {
                            self.composer.pending_attachments.push(path);
                        }
                    }
                    // Le sélecteur a laissé le focus au bouton qui l'a ouvert :
                    // sans cela, la frappe suivante — un retour à la ligne, par
                    // exemple — ne va pas dans le composeur.
                    self.composer.has_focus = true;
                    self.last_notification = Some(label.to_string());
                    self.notification_time = std::time::Instant::now();
                }
                picker::PickerOutcome::Export(path) => {
                    // Pas de notification ici : l'écriture est asynchrone et son
                    // verdict revient par `AppEvent::ConversationExported`.
                    self.state.lock_safe().export_selected_conversation(path);
                }
                picker::PickerOutcome::Font(path) => {
                    if let Some(zone) = self.font_pick_zone.take() {
                        self.apply_font_file(zone, &path);
                    }
                }
                picker::PickerOutcome::Avatar(path) => {
                    match avatar::load_normalized_avatar(&path) {
                        Ok(png) => {
                            let my_name = self.state.lock_safe().my_username.clone();
                            self.state.lock_safe().set_my_avatar(png);
                            self.avatar_textures.remove(&my_name);
                            self.broadcast_my_avatar();
                        }
                        Err(e) => {
                            tracing::warn!("avatar non chargé : {}", e);
                            self.last_notification =
                                Some(self.t(i18n::IMAGE_DE_PROFIL_INVALIDE).to_string());
                            self.notification_time = std::time::Instant::now();
                        }
                    }
                }
            }
        }
    }

    /// État de la fenêtre à l'arrivée d'un événement : réduite compte comme arrière-plan.
    fn window_presence(&self) -> notifications::WindowPresence {
        if self.window_hidden {
            notifications::WindowPresence::Hidden
        } else if self.window_focused {
            notifications::WindowPresence::Focused
        } else {
            notifications::WindowPresence::Background
        }
    }

    /// Notification système, son et clignotement d'un événement entrant, selon les réglages.
    /// `conversation` est celle qu'ouvre un clic sur la notification ; l'appelant, qui tient
    /// déjà l'état, dit si elle est celle affichée.
    pub(crate) fn alert(
        &mut self,
        summary: String,
        body: String,
        conversation: Option<String>,
        conversation_open: bool,
        muted: bool,
    ) {
        let alert = notifications::alert_for(
            &self.notifications,
            self.window_presence(),
            conversation_open,
            muted,
        );
        if alert.system {
            crate::platform::attention::show_notification(summary, body, conversation);
        }
        if alert.sound {
            sound::play_notification_sound();
        }
        self.pending_attention |= alert.attention;
    }

    /// Corps de notification pour un message entrant, selon le réglage « aperçu ».
    pub(crate) fn notification_body(&self, content: &str) -> String {
        if self.notifications.preview {
            media::elide(content, 120)
        } else {
            self.t(i18n::NOUVEAU_MESSAGE).to_string()
        }
    }
}

impl AbcomApp {
    /// Pastilles de non-lus (icône de l'application et tray). Fenêtre au second plan, la
    /// conversation ouverte compte aussi : ses nouveaux messages n'ont pas été vus.
    fn refresh_unread_badges(&mut self) {
        let shown = if self.notifications.badge {
            let s = self.state.lock_safe();
            let count_selected = !self.window_focused;
            let key = (
                s.content_generation,
                s.selected_conversation.clone(),
                count_selected,
            );
            if self.unread_total_key.as_ref() != Some(&key) {
                self.unread_total = s.total_unread(count_selected);
                self.unread_total_key = Some(key);
            }
            self.unread_total
        } else {
            0
        };
        self.app_badge.set(shown, self.t(i18n::MESSAGES_NON_LUS));
        if let Some(tray) = &mut self.tray {
            tray.set_unread(shown > 0);
        }
    }
}

impl eframe::App for AbcomApp {
    /// État et notifications : appelé aussi quand la fenêtre est repliée, sans aucune passe egui.
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // HWND natif capté une fois : permet de replier/restaurer la fenêtre
        // au niveau OS sous Windows (voir tray::win).
        #[cfg(windows)]
        tray::capture_window_handle(frame);
        #[cfg(not(windows))]
        let _ = &frame;

        // Icône résidente, créée paresseusement (macOS impose le thread
        // principal avec l'event loop démarrée — c'est le cas ici).
        if self.tray.is_none() && !self.tray_init_failed {
            self.tray = if self.tray_host {
                tray::Tray::new(self.t(i18n::OUVRIR_ABCOM), self.t(i18n::QUITTER))
            } else {
                None
            };
            if self.tray.is_none() {
                self.tray_init_failed = true;
                tracing::warn!("icône résidente indisponible : la croix quittera l'application");
            }
        }

        self.apply_start_minimized(ctx);
        self.confirm_update_health(ctx);
        self.auto_restart_for_tests(ctx);

        // Actions tray (les callbacks ont déjà réveillé l'UI).
        if let Some(t) = &self.tray {
            for action in t.poll() {
                match action {
                    tray::TrayAction::Open => self.show_from_tray(ctx),
                    tray::TrayAction::Quit => {
                        tracing::info!(
                            fenetre_repliee = self.window_hidden,
                            "arrêt : demandé depuis le tray"
                        );
                        self.really_quit = true;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    tray::TrayAction::RestartToUpdate => self.restart_to_update(ctx),
                }
            }
        }
        let update_label = self
            .update_ready_version()
            .map(|_| self.t(i18n::MAJ_BOUTON));
        if let Some(t) = &mut self.tray {
            t.set_update_ready(update_label);
        }

        // Croix / Cmd-W : cacher au lieu de quitter — uniquement si un tray
        // existe pour rouvrir (sinon comportement historique).
        if ctx.input(|i| i.viewport().close_requested())
            && !self.really_quit
            && self.tray.is_some()
            && !self.window_hidden
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
        }

        let was_focused = self.window_focused;
        self.window_focused = !self.window_hidden && ctx.input(|i| i.focused);
        // Retour du focus : les messages arrivés pendant que la fenêtre était
        // en arrière-plan viennent d'être lus. Sans ce rattrapage, un message
        // reçu juste avant le clic ne recevait son accusé de lecture qu'après
        // avoir quitté la conversation et y être revenu — `switch_conversation`
        // était le seul déclencheur.
        if self.window_focused && !was_focused {
            self.modals.notification_permission_stale = true;
            let conv = self.state.lock_safe().selected_conversation.clone();
            self.send_read_receipts_for_conversation(conv.clone());
            if let Some(conv) = conv {
                self.state.lock_safe().mark_conversation_read(&conv);
            }
        }
        self.process_events();
        self.process_media_offers();
        self.periodic_tasks();

        if std::mem::take(&mut self.pending_attention) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Informational,
            ));
        }
        self.refresh_unread_badges();
        // Clic sur une notification système : la fenêtre revient sur sa conversation.
        if let Some(conversation) = crate::platform::attention::take_clicked_conversation() {
            self.show_from_tray(ctx);
            self.switch_conversation(conversation);
        }

        // Le backend graphique a tenu : la session compte comme saine, plus
        // rien à contourner au prochain lancement (cf.
        // `config::confirm_gpu_backend_healthy`).
        #[cfg(windows)]
        if !self.gpu_backend_confirmed {
            let elapsed = self.started_at.elapsed();
            if elapsed >= GPU_HEALTHY_AFTER {
                self.gpu_backend_confirmed = true;
                crate::config::confirm_gpu_backend_healthy();
            } else {
                // Au repos ou replié dans le tray, egui ne redessine rien : sans ce réveil,
                // la confirmation n'arrivait jamais et chaque arrêt de Windows passait pour
                // un plantage, faisant basculer le lancement suivant vers Vulkan.
                ctx.request_repaint_after(GPU_HEALTHY_AFTER - elapsed);
            }
        }
    }

    /// Rendu : jamais appelé fenêtre repliée, la logique vit dans [`Self::logic`].
    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let ctx = &ctx;

        // Minimisée : l'état est à jour, rien à peindre et aucun repaint programmé.
        let minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));
        if self.window_hidden || minimized {
            return;
        }

        self.sync_appearance(ctx);

        self.refresh_caches(ctx);

        // Flash barre des tâches si message non lu — réinitialisé une seule fois
        // quand la fenêtre reprend le focus (pas d'envoi répété en boucle).
        if self.has_unread && self.window_focused {
            self.has_unread = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestUserAttention(
                egui::UserAttentionType::Reset,
            ));
        }

        // Verdicts des sélecteurs natifs ouverts aux frames précédentes.
        self.apply_picker_outcomes();

        // Ouverture d'un sélecteur de fichiers ou de dossier. La fenêtre native
        // est présentée ici, sur le thread de l'UI ; l'attente, elle, part
        // ailleurs (cf. `picker`) — la bloquer ici tuait l'application.
        if self.pending_picker != 0 {
            let kind = self.pending_picker;
            self.pending_picker = 0;
            let (files_title, folder_title) = (
                self.t(i18n::AJOUTER_DES_FICHIERS),
                self.t(i18n::AJOUTER_UN_DOSSIER),
            );
            // Un sélecteur déjà ouvert : la demande est abandonnée plutôt
            // qu'empilée (cf. `picker::is_open`).
            let kind = if picker::is_open() { 0 } else { kind };
            match kind {
                1 => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(frame)
                        .set_title(files_title)
                        .pick_files();
                    picker::spawn(self.picker_tx.clone(), ctx.clone(), async move {
                        let files = dialog.await?;
                        Some(picker::PickerOutcome::Attachments(
                            files.iter().map(|f| f.path().to_path_buf()).collect(),
                        ))
                    });
                }
                2 => {
                    let dialog = rfd::AsyncFileDialog::new()
                        .set_parent(frame)
                        .set_title(folder_title)
                        .pick_folder();
                    picker::spawn(self.picker_tx.clone(), ctx.clone(), async move {
                        let folder = dialog.await?;
                        Some(picker::PickerOutcome::Attachments(vec![folder
                            .path()
                            .to_path_buf()]))
                    });
                }
                _ => {}
            }
        }

        // Fichiers déposés dans la fenêtre : egui les expose, il ne restait
        // qu'à les brancher sur le pipeline de pièces jointes existant.
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .collect()
        });
        if !dropped.is_empty() {
            let added = self.t(i18n::FICHIERS_AJOUTES);
            for path in dropped {
                if !self.composer.pending_attachments.contains(&path) {
                    self.composer.pending_attachments.push(path);
                }
            }
            self.composer.has_focus = true;
            self.last_notification = Some(added.to_string());
            self.notification_time = std::time::Instant::now();
        }

        // Export de conversation : même sélecteur asynchrone que les autres.
        if std::mem::take(&mut self.pending_export) && !picker::is_open() {
            let title = self.t(i18n::EXPORTER_LA_CONVERSATION);
            let name = {
                let state = self.state.lock_safe();
                match &state.selected_conversation {
                    Some(conv) => conv.trim_start_matches('#').to_string(),
                    None => "tous".to_string(),
                }
            };
            let dialog = rfd::AsyncFileDialog::new()
                .set_parent(frame)
                .set_title(title)
                .set_file_name(format!("abcom-{name}.txt"))
                .save_file();
            picker::spawn(self.picker_tx.clone(), ctx.clone(), async move {
                Some(picker::PickerOutcome::Export(
                    dialog.await?.path().to_path_buf(),
                ))
            });
        }

        // Sélection d'un fichier de police : même feuille asynchrone, jamais bloquante.
        if let Some(zone) = self.pending_font_pick.take() {
            if !picker::is_open() {
                self.font_pick_zone = Some(zone);
                let dialog = rfd::AsyncFileDialog::new()
                    .set_parent(frame)
                    .set_title(self.t(i18n::CHOISIR_UNE_POLICE))
                    .add_filter("Polices", &["ttf", "otf", "ttc", "woff", "woff2"])
                    .pick_file();
                picker::spawn(self.picker_tx.clone(), ctx.clone(), async move {
                    Some(picker::PickerOutcome::Font(
                        dialog.await?.path().to_path_buf(),
                    ))
                });
            }
        }

        // Sélection de l'image de profil.
        if std::mem::take(&mut self.pending_avatar_pick) && !picker::is_open() {
            let dialog = rfd::AsyncFileDialog::new()
                .set_parent(frame)
                .set_title(self.t(i18n::CHOISIR_UNE_IMAGE_DE_PROFIL))
                .add_filter("Images", &["png", "jpg", "jpeg", "svg"])
                .pick_file();
            picker::spawn(self.picker_tx.clone(), ctx.clone(), async move {
                Some(picker::PickerOutcome::Avatar(
                    dialog.await?.path().to_path_buf(),
                ))
            });
        }

        self.show_app(root);
    }

    /// Flush final du stockage : attend que toutes les écritures en file
    /// soient appliquées avant la fermeture.
    fn on_exit(&mut self) {
        let started = std::time::Instant::now();
        if let Err(error) = self.state.lock_safe().flush_storage() {
            // Dernier instant utile : la fenêtre se ferme, il n'y a plus d'UI
            // pour prévenir. Le journal garde la trace de ce qui n'a pas été
            // écrit, au lieu de laisser croire à une sauvegarde réussie.
            tracing::error!("historique non sauvegardé : {error}");
        }
        tracing::info!(
            duree_ms = started.elapsed().as_millis(),
            "arrêt : flush fait"
        );
        arm_shutdown_watchdog();
    }
}

/// Délai au-delà duquel l'arrêt est forcé. Large pour laisser le chemin propre
/// se dérouler (flush borné à 3 s, purge des tâches réseau à 2 s) : seul un
/// démontage qui traîne vraiment déclenche le garde-fou.
const SHUTDOWN_DEADLINE: Duration = Duration::from_secs(6);

/// Borne la durée d'un arrêt, armée une fois l'historique écrit sur disque.
///
/// Quitter depuis le tray pouvait prendre plus de 45 secondes, au point qu'il
/// fallait tuer le processus — le journal montre pourtant que l'action est
/// dépilée immédiatement, donc le temps part dans le démontage de la fenêtre
/// et du GPU, hors de notre code. Rien d'utile ne s'y joue une fois le flush
/// terminé : passé le délai, on rend la main à l'utilisateur.
fn arm_shutdown_watchdog() {
    let spawned = std::thread::Builder::new()
        .name("abcom-shutdown".into())
        .spawn(|| {
            std::thread::sleep(SHUTDOWN_DEADLINE);
            tracing::warn!(
                delai_s = SHUTDOWN_DEADLINE.as_secs(),
                "arrêt : démontage trop long, sortie forcée"
            );
            // Le journal fichier passe par un writer non bloquant : sans ce
            // souffle, la ligne ci-dessus part avec le processus.
            std::thread::sleep(Duration::from_millis(150));
            std::process::exit(0);
        });
    if spawned.is_err() {
        tracing::error!("arrêt : garde-fou indisponible, thread refusé");
    }
}

/// Nom de la famille grasse de l'interface enregistrée dans egui.
/// egui ne synthétise pas le gras : on charge une vraie police.
pub(crate) const BOLD_FAMILY: &str = "bold";

/// Noto Color Emoji est absente des chaînes de repli : ses glyphes sont des images CBDT qu'egui ne
/// sait pas rasteriser, elle captait les codets emoji sans en dessiner aucun. Les
/// emoji des messages passent de toute façon par le registre PNG (`EmojiTextures`).
/// Unifont ferme la marche : son rendu tramé ne sert que là où le choix est entre
/// « moche » et « rien », ce qui évite les carrés vides sur du texte non latin.
/// Polices de tête d'une famille : (normale, grasse, italique).
///
/// Noto Sans garde Inter Bold pour le gras droit et les flèches absentes.
fn font_cuts(
    kind: theme::FontKind,
) -> (
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
) {
    match kind {
        theme::FontKind::NotoSans => (
            "noto-sans",
            "inter-bold",
            Some("noto-italic"),
            Some("noto-bold-italic"),
        ),
        theme::FontKind::Inter => (
            "inter",
            "inter-semibold",
            Some("inter-italic"),
            Some("inter-bold-italic"),
        ),
    }
}

/// Chaîne d'une famille : sa police de tête, puis ce qu'elle ne sait pas dessiner.
///
/// Noto Sans ne dessine pas les flèches `→ ← ↑ ↓` : Inter Bold les prête, avant
/// qu'Unifont ne les trame. Inter les porte elle-même.
fn family_chain(head: &str, kind: theme::FontKind) -> Vec<String> {
    let names: &[&str] = match kind {
        theme::FontKind::NotoSans => &["noto-sans", "noto-symbols2", "inter-bold", "unifont"],
        theme::FontKind::Inter => &["inter", "noto-symbols2", "unifont"],
    };
    std::iter::once(head)
        .chain(match head {
            "noto-italic" => Some("noto-italic-ext"),
            "noto-bold-italic" => Some("noto-bold-italic-ext"),
            "inter-bold-italic" => Some("inter-bold-italic-ext"),
            _ => None,
        })
        .chain(names.iter().copied().filter(|name| *name != head))
        .map(str::to_owned)
        .collect()
}

/// Police d'aperçu : une famille egui à part, pour écrire un nom dans sa propre police.
pub(crate) struct PreviewFont {
    pub(crate) family: String,
    pub(crate) files: Vec<Arc<Vec<u8>>>,
}

/// Nom de la famille egui d'aperçu d'une police.
pub(crate) fn preview_family(key: &str) -> egui::FontFamily {
    egui::FontFamily::Name(format!("preview-{key}").into())
}

/// Chaînes (normale, grasse, italique) d'une zone ; les polices décodées y sont
/// enregistrées sous `zone`-r0, `zone`-b0…
fn zone_chains(
    plan: &fonts::FontPlan,
    zone: &str,
    definitions: &mut egui::FontDefinitions,
) -> (Vec<String>, Vec<String>, Vec<String>, Vec<String>) {
    match plan {
        fonts::FontPlan::Theme(kind) => {
            let (regular, bold, italic, bold_italic) = font_cuts(*kind);
            (
                family_chain(regular, *kind),
                family_chain(bold, *kind),
                family_chain(italic.unwrap_or(regular), *kind),
                family_chain(bold_italic.unwrap_or(bold), *kind),
            )
        }
        fonts::FontPlan::Files { font, .. } => {
            let mut register = |prefix: &str, files: &[Arc<Vec<u8>>]| -> Vec<String> {
                files
                    .iter()
                    .enumerate()
                    .map(|(n, bytes)| {
                        let name = format!("{zone}-{prefix}{n}");
                        definitions.font_data.insert(
                            name.clone(),
                            Arc::new(egui::FontData::from_owned(bytes.as_ref().clone())),
                        );
                        name
                    })
                    .collect()
            };
            let regular = register("r", &font.regular);
            let bold = register("b", &font.bold);
            let italic = register("i", &font.italic);
            let bold_italic = register("bi", &font.bold_italic);
            let fallback = family_chain("noto-sans", theme::FontKind::NotoSans);
            let join = |head: Vec<String>, tail: &[String]| -> Vec<String> {
                let mut chain = head;
                for name in tail {
                    if !chain.contains(name) {
                        chain.push(name.clone());
                    }
                }
                chain
            };
            let bold_head = if bold.is_empty() {
                vec!["inter-bold".to_owned()]
            } else {
                bold
            };
            let regular_chain = join(regular.clone(), &fallback);
            let bold_chain = join(join(bold_head, &regular), &fallback);
            (
                regular_chain.clone(),
                bold_chain.clone(),
                join(italic, &regular_chain),
                join(bold_italic, &bold_chain),
            )
        }
    }
}

/// Définitions de polices : une famille pour l'interface (la proportionnelle
/// d'egui, avec sa version grasse) et une pour les conversations (normale,
/// grasse, italique), chacune sur la police choisie pour sa zone.
fn build_fonts(plans: &fonts::FontPlans, previews: &[PreviewFont]) -> egui::FontDefinitions {
    let mut definitions = egui::FontDefinitions::default();
    let mut embed = |name: &str, bytes: &'static [u8]| {
        definitions.font_data.insert(
            name.to_owned(),
            Arc::new(egui::FontData::from_static(bytes)),
        );
    };
    embed(
        "inter",
        include_bytes!("../../assets/fonts/Inter-Regular.ttf"),
    );
    embed(
        "inter-semibold",
        include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"),
    );
    embed(
        "inter-italic",
        include_bytes!("../../assets/fonts/Inter-Italic.ttf"),
    );
    embed(
        "inter-bold",
        include_bytes!("../../assets/fonts/Inter-Bold.ttf"),
    );
    embed(
        "noto-sans",
        include_bytes!("../../assets/fonts/NotoSans-Regular.ttf"),
    );
    embed(
        "noto-symbols2",
        include_bytes!("../../assets/fonts/NotoSansSymbols2-Regular.ttf"),
    );
    embed("unifont", include_bytes!("../../assets/fonts/Unifont.otf"));

    static STYLES: std::sync::OnceLock<Vec<(String, Arc<egui::FontData>)>> =
        std::sync::OnceLock::new();
    let styles = STYLES.get_or_init(|| {
        let mut styles = Vec::new();
        macro_rules! style {
            ($name:literal, $dir:literal, $weight:literal) => {
                for (name, raw) in [
                    (
                        $name,
                        include_bytes!(concat!(
                            "../../assets/fonts/styles/",
                            $dir,
                            "/latin-",
                            $weight,
                            "-italic.woff2"
                        )) as &[u8],
                    ),
                    (
                        concat!($name, "-ext"),
                        include_bytes!(concat!(
                            "../../assets/fonts/styles/",
                            $dir,
                            "/latin-ext-",
                            $weight,
                            "-italic.woff2"
                        )) as &[u8],
                    ),
                ] {
                    let bytes = fonts::decode_font(raw).expect("embedded italic font");
                    styles.push((name.to_owned(), Arc::new(egui::FontData::from_owned(bytes))));
                }
            };
        }
        style!("noto-italic", "noto-sans", "400");
        style!("noto-bold-italic", "noto-sans", "700");
        style!("inter-bold-italic", "inter", "700");
        styles
    });
    definitions.font_data.extend(styles.iter().cloned());
    let named = |name: &str| egui::FontFamily::Name(name.into());
    let (ui_regular, ui_bold, ui_italic, ui_bold_italic) =
        zone_chains(&plans.ui, "ui", &mut definitions);
    let (msg_regular, msg_bold, msg_italic, msg_bold_italic) =
        zone_chains(&plans.msg, "msg", &mut definitions);
    definitions.families.insert(named(BOLD_FAMILY), ui_bold);
    definitions.families.insert(named("ui-italic"), ui_italic);
    definitions
        .families
        .insert(named("ui-bold-italic"), ui_bold_italic);
    definitions
        .families
        .insert(named(theme::MSG_BOLD_ITALIC_FAMILY), msg_bold_italic);
    definitions
        .families
        .insert(named(theme::MSG_FAMILY), msg_regular);
    definitions
        .families
        .insert(named(theme::MSG_BOLD_FAMILY), msg_bold);
    definitions
        .families
        .insert(named(theme::MSG_ITALIC_FAMILY), msg_italic);
    // Proportionnel : la police de l'interface passe en tête. Monospace : Hack
    // reste en tête, la chaîne ne sert qu'en repli.
    let proportional = definitions
        .families
        .entry(egui::FontFamily::Proportional)
        .or_default();
    let defaults = std::mem::take(proportional);
    proportional.extend(ui_regular.iter().cloned());
    proportional.extend(defaults);
    definitions
        .families
        .entry(egui::FontFamily::Monospace)
        .or_default()
        .extend(ui_regular);

    let fallback = family_chain("noto-sans", theme::FontKind::NotoSans);
    for preview in previews {
        let mut chain = Vec::new();
        for (n, bytes) in preview.files.iter().enumerate() {
            let name = format!("preview-{}-{n}", preview.family);
            definitions.font_data.insert(
                name.clone(),
                Arc::new(egui::FontData::from_owned(bytes.as_ref().clone())),
            );
            chain.push(name);
        }
        chain.extend(fallback.iter().cloned());
        definitions
            .families
            .insert(preview_family(&preview.family), chain);
    }
    definitions
}

fn app_icon_data() -> Option<egui::IconData> {
    crate::platform::icons::window_icon_data()
}

/// Point d'entrée de l'interface graphique.
pub fn run(
    state: Arc<Mutex<AppState>>,
    ui_ctx: crate::platform::notify::UiContext,
    identity_fingerprint: String,
    psk_active: bool,
    channels: UiRuntimeChannels,
    start_minimized: bool,
    tray_host: bool,
) -> anyhow::Result<()> {
    // Handlers tray/menu globaux : chaque événement réveille l'UI via le
    // contexte partagé (fonctionne même fenêtre cachée, sans rendu).
    tray::install_event_handlers(ui_ctx.clone());
    // Wayland : l'icône de fenêtre vient de l'entrée de menu dont le nom est l'app_id.
    crate::platform::desktop_entry::ensure();
    // Notifications au nom d'Abcom, autorisation macOS, clic vers la conversation.
    crate::platform::attention::init_notifications(ui_ctx.clone(), &crate::config::data_dir());

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Abcom")
        .with_app_id(crate::platform::icons::desktop_app_id(
            crate::platform::in_flatpak(),
        ))
        .with_inner_size([860.0, 600.0])
        // En dessous, la barre latérale seule occupe toute la fenêtre.
        .with_min_inner_size([560.0, 360.0]);

    // Windows : le glisser-déposer OLE de winit entre en conflit avec les
    // boîtes de dialogue COM de rfd. À revoir si rfd passe en asynchrone.
    #[cfg(windows)]
    {
        viewport = viewport.with_drag_and_drop(false);
    }

    if let Some(icon) = app_icon_data() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Wgpu,
        // Le défaut d'egui-wgpu est `HighPerformance`, ce qui réveille le GPU
        // dédié d'un portable pour peindre du texte et des rectangles.
        wgpu_options: low_power_wgpu(),
        ..Default::default()
    };

    eframe::run_native(
        "Abcom",
        options,
        Box::new(move |cc| {
            // Publie le contexte egui vers les tâches de fond : chaque
            // événement relayé peut désormais réveiller la boucle de rendu.
            let _ = ui_ctx.set(cc.egui_ctx.clone());
            appearance::apply(
                &cc.egui_ctx,
                themes::BuiltinTheme::Classic,
                &appearance::TextSettings::default(),
            );
            // Loaders d'images egui_extras : HTTP (récupération depuis le CDN
            // Klipy) + décodage GIF/WebP animés pour les vignettes et le fil.
            egui_extras::install_image_loaders(&cc.egui_ctx);
            // Libère la copie CPU des images une fois téléversées en GPU.
            cc.egui_ctx.options_mut(|options| {
                options.reduce_texture_memory = true;
                configure_passes(options);
            });
            #[cfg(target_os = "macos")]
            set_dock_visible(true);
            let mut app = AbcomApp::new(state, identity_fingerprint, psk_active, channels);
            app.start_minimized = start_minimized;
            app.tray_host = tray_host;
            Ok(Box::new(app))
        }),
    )
    .map_err(|e| {
        tracing::error!("erreur GUI : {}", e);
        tracing::error!("sur WSL sans GPU, utilisez make run-windows.");
        anyhow::anyhow!("Échec GUI : {}", e)
    })?;

    // Fermeture propre : le backend graphique de cette session n'est pas en
    // cause, rien à contourner au prochain lancement.
    #[cfg(windows)]
    crate::config::clear_gpu_backend_attempt();

    Ok(())
}

/// Raccourcis globaux de l'application, déclarés en un seul endroit.
///
/// `consume_shortcut` réserve la combinaison pour nous et empêche qu'un autre
/// widget la traite dans la même frame — ce que notre filtrage manuel de
/// touches, cantonné au composeur, ne savait pas faire.
pub mod shortcuts {
    use eframe::egui::{Key, KeyboardShortcut, Modifiers};

    pub const SETTINGS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Comma);
    pub const NEXT_CONVERSATION: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL, Key::Tab);
    pub const PREV_CONVERSATION: KeyboardShortcut =
        KeyboardShortcut::new(Modifiers::CTRL.plus(Modifiers::SHIFT), Key::Tab);
    pub const SEARCH: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::F);
    pub const CLOSE_OVERLAY: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Escape);
}

/// Configuration wgpu privilégiant le GPU intégré : le défaut d'egui-wgpu est
/// `HighPerformance`, ce qui réveille la carte dédiée pour une interface 2D.
fn low_power_wgpu() -> eframe::egui_wgpu::WgpuConfiguration {
    let mut options = eframe::egui_wgpu::WgpuConfiguration::default()
        // Une image en file au lieu de deux : la frappe s'affiche une image plus tôt.
        .with_surface_config(eframe::egui_wgpu::SurfaceConfig::LOW_LATENCY);
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut options.wgpu_setup {
        setup.power_preference = eframe::wgpu::PowerPreference::LowPower;

        // Windows : D3D12 ou Vulkan, jamais les deux à la fois.
        //
        // wgpu initialise tous les backends autorisés pour énumérer leurs
        // adaptateurs. Or le pilote Vulkan Intel peut planter l'application,
        // au lancement comme à la fermeture, par accès mémoire invalide —
        // observé une première fois avec le journal d'événements Windows
        // désignant `igvk64.dll` sans ambiguïté. Rien à corriger de notre
        // côté : c'est le pilote qui plante, pas notre appel.
        //
        // `WGPU_BACKEND` garde la priorité absolue (débogage). À défaut,
        // `resolve_gpu_backend` retient le contenu du fichier `gpu_backend`
        // du répertoire de données s'il existe (édité à la main, aucun
        // réglage dans l'interface), sinon D3D12 — sauf si ce choix est
        // justement celui que le lancement précédent a laissé en plan, auquel
        // cas l'autre backend est pris à sa place. Voir
        // `config::resolve_gpu_backend`.
        #[cfg(windows)]
        {
            setup.instance_descriptor.backends = match eframe::wgpu::Backends::from_env() {
                Some(forced) => forced,
                None => {
                    let backend = crate::config::resolve_gpu_backend();
                    crate::config::mark_gpu_backend_attempt(backend);
                    match backend {
                        crate::config::GpuBackend::Dx12 => eframe::wgpu::Backends::DX12,
                        crate::config::GpuBackend::Vulkan => eframe::wgpu::Backends::VULKAN,
                    }
                }
            };
        }
    }
    options
}

/// Rend à l'OS les pages libérées mais retenues par l'allocateur (sans effet hors mimalloc).
pub(crate) fn release_memory_to_os() {
    // SAFETY : mi_collect est thread-safe et sans précondition ; force = true rend les pages.
    unsafe {
        libmimalloc_sys::mi_collect(true);
    }
}

/// macOS : montre/retire l'icône du Dock. Repliée dans la barre de menus,
/// l'application passe en politique `Accessory` (plus de Dock ni de Cmd-Tab) ;
/// à la réouverture elle redevient `Regular` et revient au premier plan.
/// Doit être appelé sur le thread principal (c'est le cas dans `update`).
#[cfg(target_os = "macos")]
fn set_dock_visible(visible: bool) {
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
    let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let policy = if visible {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    app.setActivationPolicy(policy);
    if visible {
        // Revenir au premier plan après la sortie du mode Accessory.
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);
        crate::platform::icons::restore_dock_icon(mtm);
    }
}

#[cfg(not(target_os = "macos"))]
fn set_dock_visible(_visible: bool) {}

#[cfg(test)]
#[path = "../tests/test_ui_app.rs"]
mod app_tests;

#[cfg(test)]
#[path = "../tests/test_ui_fonts.rs"]
mod font_tests;

#[cfg(test)]
#[path = "../tests/test_ui_appearance_e2e.rs"]
mod appearance_e2e_tests;

#[cfg(test)]
#[path = "../tests/test_ui_appearance_matrix.rs"]
mod appearance_matrix_tests;

/// Une ligne ajoutée au composeur demande deux passes de plus : la sienne, puis celle de la
/// barre de saisie qui l'entoure. Avec les deux d'egui par défaut, la dernière était affichée.
pub(crate) fn configure_passes(options: &mut egui::Options) {
    options.max_passes = std::num::NonZeroUsize::new(3).expect("non nul");
}
