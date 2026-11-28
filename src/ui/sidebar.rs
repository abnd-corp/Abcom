use super::i18n;
use eframe::egui;

use crate::app::AppState;
use crate::message::{ReadReceipt, ReadReceiptRequest};
use crate::util::MutexExt;

use super::AbcomApp;

impl AbcomApp {
    /// Panneau gauche : pairs et groupes
    pub(crate) fn show_sidebar_panel(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("peers_panel")
            .resizable(false)
            .exact_size(220.0)
            .show(ui, |ui| {
                // Instantané depuis le cache dérivé : pairs, compteurs
                // non-lus et alias ne sont recalculés qu'au changement de
                // génération, pas à chaque frame.
                let peers = self.sidebar_cache.peers.clone();
                let selected_conv = self.sidebar_cache.selected_conversation.clone();
                let unread_counts = self.sidebar_cache.unread.clone();
                let display_names = self.sidebar_cache.display_names.clone();
                let peer_pinned = self.sidebar_cache.peer_pinned.clone();
                let groups = self.sidebar_cache.groups.clone();
                let group_unread = self.sidebar_cache.group_unread.clone();
                let group_pinned = self.sidebar_cache.group_pinned.clone();

                // Disposition bas-vers-haut : la barre de paramètres est
                // peinte en premier et reste fixe en bas du panneau ; la
                // zone défilante prend ensuite tout l'espace restant
                // au-dessus, avec un seul ascenseur pour conversations +
                // groupes.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let my_name = super::profile::name_with_session(
                        &self.sidebar_cache.my_display_name,
                        &self.sidebar_cache.my_username,
                    );
                    let settings_tip = self.t(i18n::PARAMETRES);
                    let you_label = self.t(i18n::VOUS_2);
                    ui.add_space(4.0);
                    // « Vous : <instance> » à gauche, engrenage Paramètres à droite
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(format!("{}: {}", you_label, my_name)).small(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if gear_button(ui).on_hover_text(settings_tip).clicked() {
                                self.modals.settings_tab = super::SettingsTab::General;
                                self.modals.settings_open = true;
                            }
                        });
                    });
                    ui.separator();

                    egui::ScrollArea::vertical()
                        .id_salt("sidebar_scroll")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                                self.show_sidebar_list(
                                    ui,
                                    &peers,
                                    &selected_conv,
                                    &unread_counts,
                                    &display_names,
                                    &peer_pinned,
                                    &groups,
                                    &group_unread,
                                    &group_pinned,
                                );
                            });
                        });
                });
            });
    }

    /// Contenu défilant du panneau gauche : conversations, groupes, « Tous ».
    #[allow(clippy::too_many_arguments)]
    fn show_sidebar_list(
        &mut self,
        ui: &mut egui::Ui,
        peers: &[crate::app::Peer],
        selected_conv: &Option<String>,
        unread_counts: &[usize],
        display_names: &[String],
        peer_pinned: &[bool],
        groups: &[crate::message::Group],
        group_unread: &[usize],
        group_pinned: &[bool],
    ) {
        ui.add_space(6.0);

        // Section conversations
        ui.heading(self.t(i18n::CONVERSATIONS));
        ui.add_space(4.0);
        if peers.is_empty() {
            ui.weak(self.t(i18n::EN_ATTENTE_DE_PAIRS));
        } else {
            for (idx, peer) in peers.iter().enumerate() {
                let is_selected = selected_conv
                    .as_ref()
                    .map(|c| c == &peer.username)
                    .unwrap_or(false);
                let unread = unread_counts[idx];

                let display_name = display_names
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| peer.username.clone());
                // Nom de session en petit dès qu'il diffère : personne ne prend le nom d'un autre.
                let session = (display_name != peer.username).then_some(peer.username.as_str());
                let desired = egui::vec2(ui.available_width(), row_height(ui, session.is_some()));
                let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
                resp.context_menu(|ui| self.conversation_menu(ui, Some(peer.username.clone())));
                let visuals = ui.style().interact(&resp);
                let fill = if is_selected {
                    ui.visuals().selection.bg_fill
                } else {
                    visuals.bg_fill
                };
                let stroke = if is_selected {
                    ui.visuals().selection.stroke
                } else {
                    visuals.bg_stroke
                };

                ui.painter().rect_filled(rect, 8.0, fill);
                ui.painter()
                    .rect_stroke(rect, 8.0, stroke, egui::StrokeKind::Outside);

                let presence = if peer.online {
                    crate::ui::theme::palette(ui).success
                } else {
                    crate::ui::theme::palette(ui).danger
                };
                let is_pinned = peer_pinned.get(idx).copied().unwrap_or(false);
                let pin_tip = if is_pinned {
                    self.t(i18n::DESEPINGLER)
                } else {
                    self.t(i18n::EPINGLER_EN_HAUT)
                };
                let pin = RowPin {
                    id: ui.scope_id().with(("pin_peer", &peer.username)),
                    pinned: is_pinned,
                    tooltip: pin_tip,
                };
                let row = RowContent {
                    title: &display_name,
                    subtitle: session,
                    presence: Some(presence),
                    unread,
                };
                let pin_resp = paint_row(ui, rect, &row, Some(&pin), resp.hovered())
                    .expect("épingle demandée");
                if pin_resp.clicked() {
                    self.state.lock_safe().toggle_pinned(&peer.username);
                } else if resp.clicked() {
                    let (is_selected_now, peer_name, peer_addr_for_receipt) = {
                        let s = self.state.lock_safe();
                        let is_sel = s
                            .selected_conversation
                            .as_ref()
                            .map(|c| c == &peer.username)
                            .unwrap_or(false);
                        let peer_name = peer.username.clone();
                        let peer_addr = peer.addr;
                        (is_sel, peer_name, peer_addr)
                    };

                    if is_selected_now {
                        self.switch_conversation(None);
                    } else {
                        self.switch_conversation(Some(peer_name.clone()));
                        let mut s = self.state.lock_safe();
                        s.mark_conversation_read(&peer_name);
                        let my_name = s.my_username.clone();
                        let msgs_to_read: Vec<_> = s
                            .messages
                            .iter()
                            .filter(|m| {
                                m.from == peer_name && m.to_user == Some(s.my_username.clone())
                            })
                            .cloned()
                            .collect();
                        drop(s);
                        for msg in msgs_to_read {
                            let msg_hash = AppState::message_hash(&msg);
                            let receipt = ReadReceipt {
                                from: my_name.clone(),
                                to: msg.from.clone(),
                                message_hash: msg_hash,
                                timestamp: jiff::ZonedDateTime::now().strftime("%H:%M").to_string(),
                            };
                            let req = ReadReceiptRequest {
                                to_peer: peer_name.clone(),
                                to_addr: peer_addr_for_receipt,
                                receipt,
                            };
                            self.net.try_send(req);
                        }
                    }
                }
                ui.add_space(4.0);
            }
        }

        ui.separator();
        ui.add_space(4.0);

        // Section groupes
        ui.horizontal(|ui| {
            ui.heading(self.t(i18n::GROUPES));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .small_button("+")
                    .on_hover_text(self.t(i18n::CREER_UN_GROUPE))
                    .clicked()
                {
                    self.modals.group_modal_open = true;
                    self.modals.group_name_input.clear();
                    self.modals.group_members_selected.clear();
                }
            });
        });
        ui.add_space(4.0);

        // « Tous » en tête de la pile des groupes : toujours la première
        // entrée, avant les groupes eux-mêmes.
        let is_global = selected_conv.is_none();
        {
            let desired = egui::vec2(ui.available_width(), row_height(ui, false));
            let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
            let visuals = ui.style().interact(&resp);
            let fill = if is_global {
                ui.visuals().selection.bg_fill
            } else {
                visuals.bg_fill
            };
            let stroke = if is_global {
                ui.visuals().selection.stroke
            } else {
                visuals.bg_stroke
            };
            ui.painter().rect_filled(rect, 8.0, fill);
            ui.painter()
                .rect_stroke(rect, 8.0, stroke, egui::StrokeKind::Outside);
            let row = RowContent {
                title: self.t(i18n::TOUS),
                subtitle: None,
                presence: None,
                unread: 0,
            };
            paint_row(ui, rect, &row, None, resp.hovered());
            resp.context_menu(|ui| self.conversation_menu(ui, None));
            if resp.clicked() {
                self.switch_conversation(None);
            }
        }
        ui.add_space(4.0);

        if groups.is_empty() {
            ui.weak(self.t(i18n::AUCUN_GROUPE));
        } else {
            for (gidx, group) in groups.iter().enumerate() {
                // Clé de conversation : l'identifiant. Le `#nom` affiché plus
                // bas n'est qu'un libellé.
                let conv_key = crate::app::AppState::group_conv_key(&group.id);
                let is_selected = selected_conv.as_deref() == Some(conv_key.as_str());
                let desired = egui::vec2(ui.available_width(), row_height(ui, true));
                let (rect, resp) = ui.allocate_exact_size(desired, egui::Sense::click());
                resp.context_menu(|ui| self.conversation_menu(ui, Some(conv_key.clone())));
                let visuals = ui.style().interact(&resp);
                let fill = if is_selected {
                    ui.visuals().selection.bg_fill
                } else {
                    visuals.bg_fill
                };
                let stroke = if is_selected {
                    ui.visuals().selection.stroke
                } else {
                    visuals.bg_stroke
                };
                ui.painter().rect_filled(rect, 8.0, fill);
                ui.painter()
                    .rect_stroke(rect, 8.0, stroke, egui::StrokeKind::Outside);
                let n = group.members.len();
                let members_label = if n > 1 {
                    format!("{} {}", n, self.t(i18n::MEMBRES_2))
                } else {
                    format!("{} {}", n, self.t(i18n::MEMBRE))
                };
                let title = format!("#{}", group.name);
                let is_pinned = group_pinned.get(gidx).copied().unwrap_or(false);
                let pin_tip = if is_pinned {
                    self.t(i18n::DESEPINGLER)
                } else {
                    self.t(i18n::EPINGLER_EN_HAUT)
                };
                let pin = RowPin {
                    id: ui.scope_id().with(("pin_group", &conv_key)),
                    pinned: is_pinned,
                    tooltip: pin_tip,
                };
                let row = RowContent {
                    title: &title,
                    subtitle: Some(&members_label),
                    presence: None,
                    unread: group_unread.get(gidx).copied().unwrap_or(0),
                };
                let pin_resp = paint_row(ui, rect, &row, Some(&pin), resp.hovered())
                    .expect("épingle demandée");
                if pin_resp.clicked() {
                    self.state.lock_safe().toggle_pinned(&conv_key);
                } else if resp.clicked() {
                    if is_selected {
                        self.switch_conversation(None);
                    } else {
                        self.switch_conversation(Some(conv_key.clone()));
                        self.state.lock_safe().mark_conversation_read(&conv_key);
                    }
                }
                ui.add_space(4.0);
            }
        }
    }
}

impl AbcomApp {
    /// Menu du clic droit d'une conversation : `None` = « Tous », `#id` = salon, sinon un pair.
    fn conversation_menu(&mut self, ui: &mut egui::Ui, conv: Option<String>) {
        let group_id = conv
            .as_deref()
            .and_then(|c| c.strip_prefix('#'))
            .map(str::to_string);
        let peer = conv
            .as_deref()
            .filter(|c| !c.starts_with('#'))
            .map(str::to_string);

        let sound_text = if self.notifications.sound {
            self.t(i18n::DESACTIVER_TOUS_LES_SONS)
        } else {
            self.t(i18n::ACTIVER_TOUS_LES_SONS)
        };
        if ui.button(sound_text).clicked() {
            self.notifications.sound = !self.notifications.sound;
            self.notifications.save(&mut self.state.lock_safe());
            ui.close();
        }
        let is_muted = self.muted_conversations.contains(&conv);
        let mute_text = if is_muted {
            self.t(i18n::REACTIVER_LES_SONS_DE_CE_SALON)
        } else {
            self.t(i18n::MUET_POUR_CE_SALON)
        };
        if ui.button(mute_text).clicked() {
            if is_muted {
                self.muted_conversations.remove(&conv);
            } else {
                self.muted_conversations.insert(conv.clone());
            }
            super::notifications::save_muted(
                &mut self.state.lock_safe(),
                &self.muted_conversations,
            );
            ui.close();
        }
        if ui.button(self.t(i18n::VOIR_LES_PARTICIPANTS)).clicked() {
            self.switch_conversation(conv.clone());
            self.modals.participants_open = true;
            ui.close();
        }
        if let Some(gid) = &group_id {
            if ui.button(self.t(i18n::GERER_LE_GROUPE)).clicked() {
                self.modals.group_manage_target = Some(gid.clone());
                self.modals.group_manage_confirm = None;
                ui.close();
            }
        }
        if let Some(user) = &peer {
            if ui.button(self.t(i18n::RENOMMER_CE_CONTACT)).clicked() {
                self.modals.rename_input = self
                    .state
                    .lock_safe()
                    .peer_records
                    .iter()
                    .find(|r| &r.username == user)
                    .and_then(|r| r.alias.clone())
                    .unwrap_or_default();
                self.modals.rename_target = Some(user.clone());
                ui.close();
            }
        }
        if ui.button(self.t(i18n::EFFACER_L_HISTORIQUE)).clicked() {
            self.switch_conversation(conv.clone());
            self.state.lock_safe().clear_conversation_history();
            ui.close();
        }
        if let Some(user) = &peer {
            if ui.button(self.t(i18n::SUPPRIMER_LA_CONVERSATION)).clicked() {
                self.modals.delete_conversation_target = Some(user.clone());
                ui.close();
            }
        }
    }
}

/// Marge intérieure verticale d'une ligne, et hauteur minimale (celle d'origine au réglage
/// par défaut) : au-delà, la ligne grandit avec le texte et le zoom.
const ROW_PADDING: f32 = 10.0;
const MIN_ROW_HEIGHT: f32 = 56.0;

/// Hauteur d'une ligne de conversation, déduite des polices.
fn row_height(ui: &egui::Ui, with_subtitle: bool) -> f32 {
    let title = ui.text_style_height(&egui::TextStyle::Button);
    let subtitle = if with_subtitle {
        ui.text_style_height(&egui::TextStyle::Small) + 2.0
    } else {
        0.0
    };
    (title + subtitle + 2.0 * ROW_PADDING).max(MIN_ROW_HEIGHT)
}

/// Ce qu'affiche une ligne de conversation.
struct RowContent<'a> {
    title: &'a str,
    /// Seconde ligne, plus petite et discrète.
    subtitle: Option<&'a str>,
    /// Pastille de présence à gauche (pairs).
    presence: Option<egui::Color32>,
    unread: usize,
}

/// Bouton « épingler en tête de liste ».
struct RowPin<'a> {
    id: egui::Id,
    pinned: bool,
    tooltip: &'a str,
}

/// Texte, pastille de non-lus et épingle d'une ligne. À droite, côte à côte et centrées : la
/// pastille (pilule à la taille du texte), puis l'épingle, visible si épinglée ou au survol.
/// Les noms trop longs s'arrêtent avant elles, sur « … ». Renvoie la réponse de l'épingle.
fn paint_row(
    ui: &egui::Ui,
    rect: egui::Rect,
    row: &RowContent,
    pin: Option<&RowPin>,
    row_hovered: bool,
) -> Option<egui::Response> {
    let palette = crate::ui::theme::palette(ui);
    let badge = (row.unread > 0).then(|| {
        let text = if row.unread > 99 {
            "99+".to_string()
        } else {
            row.unread.to_string()
        };
        let font = egui::TextStyle::Small.resolve(ui.style());
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), egui::Color32::WHITE);
        let height = (galley.size().y + font.size * 0.4).round();
        let size = egui::vec2((galley.size().x + font.size * 0.9).max(height), height);
        (galley, size)
    });
    let pin_size = ui.text_style_height(&egui::TextStyle::Small) * 1.3;
    // L'épingle n'occupe de place que visible ; sa zone de clic existe toujours.
    let pin_visible = pin.is_some_and(|pin| pin.pinned) || (pin.is_some() && row_hovered);
    let layout = trailing_layout(
        rect,
        badge.as_ref().map(|(_, size)| *size),
        pin.map(|_| (pin_size, pin_visible)),
    );
    if let (Some((galley, _)), Some(badge_rect)) = (badge, layout.badge) {
        let radius = badge_rect.height() / 2.0;
        ui.painter().rect_filled(badge_rect, radius, palette.danger);
        ui.painter().galley(
            badge_rect.center() - galley.size() / 2.0,
            galley,
            egui::Color32::WHITE,
        );
    }

    let pin_response = pin.zip(layout.pin).map(|(pin, pin_rect)| {
        let response = ui
            .interact(pin_rect, pin.id, egui::Sense::click())
            .on_hover_text(pin.tooltip);
        if pin_visible || response.hovered() {
            let color = if pin.pinned {
                palette.accent_soft
            } else if response.hovered() {
                ui.visuals().text_color()
            } else {
                ui.visuals().weak_text_color()
            };
            ui.painter().text(
                pin_rect.center(),
                egui::Align2::CENTER_CENTER,
                "📌",
                egui::TextStyle::Small.resolve(ui.style()),
                color,
            );
        }
        response
    });
    let right = layout.text_right;

    let mut left = rect.left() + 10.0;
    if let Some(color) = row.presence {
        ui.painter()
            .circle_filled(egui::pos2(left, rect.center().y), 5.0, color);
        left += 14.0;
    }
    let width = (right - left).max(0.0);
    let title = elided(
        ui,
        row.title,
        egui::TextStyle::Button,
        ui.visuals().text_color(),
        width,
    );
    let subtitle = row.subtitle.map(|text| {
        elided(
            ui,
            text,
            egui::TextStyle::Small,
            ui.visuals().weak_text_color(),
            width,
        )
    });
    let spacing = 2.0;
    let total = title.size().y + subtitle.as_ref().map_or(0.0, |g| g.size().y + spacing);
    let mut y = rect.center().y - total / 2.0;
    let title_height = title.size().y;
    ui.painter()
        .galley(egui::pos2(left, y), title, ui.visuals().text_color());
    if let Some(subtitle) = subtitle {
        y += title_height + spacing;
        ui.painter().galley(
            egui::pos2(left, y),
            subtitle,
            ui.visuals().weak_text_color(),
        );
    }
    pin_response
}

/// Emplacements à droite d'une ligne : pastille contre le bord, épingle à sa gauche.
#[derive(Debug, PartialEq)]
struct TrailingLayout {
    badge: Option<egui::Rect>,
    pin: Option<egui::Rect>,
    /// Le texte s'arrête ici.
    text_right: f32,
}

/// `pin` : côté du carré de l'épingle, et si elle est visible (sinon, sa zone de clic ne
/// retire rien au texte).
fn trailing_layout(
    rect: egui::Rect,
    badge: Option<egui::Vec2>,
    pin: Option<(f32, bool)>,
) -> TrailingLayout {
    const MARGIN: f32 = 10.0;
    const GAP: f32 = 6.0;
    let mut right = rect.right() - MARGIN;
    let badge = badge.map(|size| {
        let badge = egui::Rect::from_min_size(
            egui::pos2(right - size.x, rect.center().y - size.y / 2.0),
            size,
        );
        right = badge.left() - GAP;
        badge
    });
    let mut text_right = right;
    let pin = pin.map(|(size, visible)| {
        let pin = egui::Rect::from_min_size(
            egui::pos2(right - size, rect.center().y - size / 2.0),
            egui::vec2(size, size),
        );
        if visible {
            text_right = pin.left() - GAP;
        }
        pin
    });
    TrailingLayout {
        badge,
        pin,
        text_right,
    }
}

/// Texte sur une ligne, coupé sur « … » à la largeur donnée.
fn elided(
    ui: &egui::Ui,
    text: &str,
    style: egui::TextStyle,
    color: egui::Color32,
    width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(style.resolve(ui.style()), color),
    );
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.painter().layout_job(job)
}

/// Bouton « engrenage » peint (rendu fiable, sans dépendre d'un glyphe emoji).
fn gear_button(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let color = if resp.hovered() {
            ui.visuals().widgets.hovered.fg_stroke.color
        } else {
            ui.visuals().widgets.inactive.fg_stroke.color
        };
        let stroke = egui::Stroke::new(1.4, color);
        let painter = ui.painter();
        let c = rect.center();
        let (r_ring, r_teeth, r_hole) = (4.8, 7.5, 2.0);
        for k in 0..8 {
            let angle = k as f32 * std::f32::consts::TAU / 8.0;
            let dir = egui::vec2(angle.cos(), angle.sin());
            painter.line_segment([c + dir * r_ring, c + dir * r_teeth], stroke);
        }
        painter.circle_stroke(c, r_ring, stroke);
        painter.circle_stroke(c, r_hole, stroke);
    }
    resp
}

#[cfg(test)]
#[path = "../tests/test_ui_sidebar.rs"]
mod tests;
