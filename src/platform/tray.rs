//! Icône résidente (barre de menus macOS, zone de notification Windows,
//! StatusNotifier Linux) : l'application vit fenêtre cachée, le tray permet
//! de la rouvrir ou de quitter réellement, et porte le badge non-lus.
//!
//! Réveil sans rendu : les callbacks tray/menu poussent l'événement dans une
//! file statique puis réveillent egui via le `UiContext` partagé — le même
//! mécanisme que le réveil réseau. L'`update()` suivant dépile via `poll()`.

#[cfg(feature = "tray")]
use std::sync::Mutex;

#[cfg(feature = "tray")]
use tray_icon::menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem};
#[cfg(feature = "tray")]
use tray_icon::{Icon, TrayIcon, TrayIconBuilder, TrayIconEvent};

#[cfg(feature = "tray")]
use crate::util::MutexExt;

/// Délai laissé à l'hôte de tray en démarrage réduit : à l'ouverture de session, il peut
/// apparaître quelques secondes après le lancement des applications (extension GNOME).
pub const LOGIN_HOST_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

/// Un hôte peut-il afficher notre icône ? Sous Linux, `tray-icon` lance KSNI avec
/// `assume_sni_available(true)` : l'icône se crée même sans aucun hôte (GNOME standard)
/// et la fenêtre repliée deviendrait injoignable. On exige donc un `StatusNotifierWatcher`
/// avec un hôte enregistré, en l'attendant au plus `wait`. Ailleurs, le système en fournit un.
pub async fn host_available(wait: std::time::Duration) -> bool {
    #[cfg(all(feature = "tray", target_os = "linux"))]
    {
        let deadline = std::time::Instant::now() + wait;
        loop {
            if linux_sni_host_registered().await {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        }
    }
    #[cfg(not(all(feature = "tray", target_os = "linux")))]
    {
        let _ = wait;
        true
    }
}

#[cfg(all(feature = "tray", target_os = "linux"))]
async fn linux_sni_host_registered() -> bool {
    let Ok(connection) = zbus::Connection::session().await else {
        return false;
    };
    let watcher = zbus::proxy::Builder::<zbus::Proxy>::new(&connection)
        .destination("org.kde.StatusNotifierWatcher")
        .path("/StatusNotifierWatcher")
        .interface("org.kde.StatusNotifierWatcher")
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await;
    match watcher {
        Ok(proxy) => proxy
            .get_property::<bool>("IsStatusNotifierHostRegistered")
            .await
            .unwrap_or(false),
        Err(_) => false,
    }
}

/// Action utilisateur issue du tray, consommée par `AbcomApp::update`.
///
/// Le type reste défini sans la feature `tray` — les appelants s'en servent
/// dans un `match` que `poll()` ne peuplera simplement jamais.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(feature = "tray"), allow(dead_code))]
pub(crate) enum TrayAction {
    Open,
    Quit,
    RestartToUpdate,
}

/// File d'événements bruts remplie par les callbacks (threads variés) et
/// drainée sur le thread UI.
#[cfg(feature = "tray")]
enum RawEvent {
    Menu(MenuId),
    /// Clic gauche sur l'icône (convention Windows/Linux : ouvrir).
    Click,
}

/// Événements en attente, avec l'instant où le système nous les a remis :
/// l'écart jusqu'au `poll()` mesure le délai de réveil de l'interface.
#[cfg(feature = "tray")]
static PENDING: Mutex<Vec<(RawEvent, std::time::Instant)>> = Mutex::new(Vec::new());

/// Installe les handlers globaux tray/menu : chaque événement est mis en
/// file puis réveille l'UI. À appeler une seule fois, avant la création.
#[cfg(feature = "tray")]
pub(crate) fn install_event_handlers(ui_ctx: crate::platform::notify::UiContext) {
    let wake = ui_ctx.clone();
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        PENDING
            .lock_safe()
            .push((RawEvent::Menu(event.id), std::time::Instant::now()));
        match wake.get() {
            Some(ctx) => ctx.request_repaint(),
            // Menu utilisable avant que l'interface n'existe : l'événement
            // attendra la première frame.
            None => tracing::warn!("menu tray : interface pas encore prête, réveil impossible"),
        }
        wake_native_event_loop();
    })));
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click {
            button: tray_icon::MouseButton::Left,
            button_state: tray_icon::MouseButtonState::Up,
            ..
        } = event
        {
            PENDING
                .lock_safe()
                .push((RawEvent::Click, std::time::Instant::now()));
        }
        if let Some(ctx) = ui_ctx.get() {
            ctx.request_repaint();
        }
        wake_native_event_loop();
    }));
}

/// Second réveil, au niveau du système : `request_repaint` seul ne suffit pas
/// dans tous les états de la fenêtre (voir `win::wake_event_loop`). Sans effet
/// hors Windows, où le problème n'a pas été observé.
#[cfg(feature = "tray")]
pub(crate) fn wake_native_event_loop() {
    #[cfg(windows)]
    win::wake_event_loop();
}

#[cfg(feature = "tray")]
pub(crate) struct Tray {
    // Conservée en vie : sa destruction retire l'icône et arrête le worker KSNI.
    icon: TrayIcon,
    normal: Icon,
    /// Hors macOS, où la pastille est dessinée selon la barre des menus.
    #[cfg(not(target_os = "macos"))]
    badge: Icon,
    menu: Menu,
    /// « Redémarrer pour mettre à jour », inséré en tête du menu seulement quand c'est utile.
    update_item: MenuItem,
    update_shown: bool,
    open_id: MenuId,
    quit_id: MenuId,
    badge_shown: bool,
    /// Barre des menus sombre au dernier dessin de la pastille (macOS).
    badge_dark: bool,
    #[cfg(windows)]
    pixel_size: u32,
}

#[cfg(feature = "tray")]
impl Tray {
    /// Crée l'icône résidente. macOS : doit être appelé sur le thread
    /// principal, event loop démarrée (premier `update()`). Renvoie `None`
    /// si le système n'offre pas de tray (l'appelant retombe alors sur le
    /// comportement « la croix quitte »).
    pub(crate) fn new(open_label: &str, quit_label: &str) -> Option<Self> {
        let pixel_size = tray_pixel_size();
        let (normal, badge) = build_icons(pixel_size)?;
        #[cfg(target_os = "macos")]
        let _ = badge;

        let menu = Menu::new();
        let open_item = MenuItem::new(open_label, true, None);
        let quit_item = MenuItem::new(quit_label, true, None);
        menu.append(&open_item).ok()?;
        menu.append(&PredefinedMenuItem::separator()).ok()?;
        menu.append(&quit_item).ok()?;
        let open_id = open_item.id().clone();
        let quit_id = quit_item.id().clone();
        let update_item = MenuItem::new("", true, None);

        let builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip("Abcom");
        // macOS : le clic gauche ouvre le menu (convention barre de menus) ;
        // ailleurs, le clic gauche ouvre la fenêtre (géré via TrayIconEvent).
        #[cfg(target_os = "macos")]
        let builder = builder
            .with_icon_templated(normal.clone())
            .with_menu_on_left_click(true);
        #[cfg(not(target_os = "macos"))]
        let builder = builder
            .with_icon(normal.clone())
            .with_menu_on_left_click(false);

        let icon = builder.build().ok()?;
        #[cfg(target_os = "macos")]
        configure_macos_image(&icon, true);
        Some(Self {
            icon,
            normal,
            #[cfg(not(target_os = "macos"))]
            badge,
            menu,
            update_item,
            update_shown: false,
            open_id,
            quit_id,
            badge_shown: false,
            badge_dark: false,
            #[cfg(windows)]
            pixel_size,
        })
    }

    /// Dépile les événements tray reçus depuis la dernière frame.
    pub(crate) fn poll(&self) -> Vec<TrayAction> {
        PENDING
            .lock_safe()
            .drain(..)
            .filter_map(|(raw, queued_at)| {
                let ids = MenuIds {
                    open: &self.open_id,
                    quit: &self.quit_id,
                    update: self.update_item.id(),
                };
                let action = action_for(raw, &ids);
                // Doit être de l'ordre de la milliseconde : au-delà, c'est que
                // le réveil de l'interface n'a pas eu lieu et que l'action a
                // attendu un autre événement pour être vue.
                if let Some(action) = action {
                    tracing::info!(
                        ?action,
                        attente_ms = queued_at.elapsed().as_millis(),
                        "action tray dépilée"
                    );
                }
                action
            })
            .collect()
    }

    /// Ajoute ou retire l'entrée « Redémarrer pour mettre à jour » (`None` la retire).
    pub(crate) fn set_update_ready(&mut self, label: Option<&str>) {
        if let Some(label) = label {
            self.update_item.set_text(label);
        }
        let show = label.is_some();
        if show == self.update_shown {
            return;
        }
        let changed = if show {
            self.menu.insert(&self.update_item, 0)
        } else {
            self.menu.remove(&self.update_item)
        };
        if let Err(error) = changed {
            tracing::warn!(%error, "menu du tray non modifié");
            return;
        }
        self.update_shown = show;
        // KSNI publie le menu à sa pose : il est reposé pour que Linux voie le changement.
        self.icon.set_menu(Some(Box::new(self.menu.clone())));
    }

    /// Affiche/retire la pastille non-lus sans boucle de scrutation.
    pub(crate) fn set_unread(&mut self, unread: bool) {
        #[cfg(windows)]
        let pixel_size = tray_pixel_size();
        #[cfg(windows)]
        let resized = self.refresh_pixel_size(pixel_size);
        #[cfg(not(windows))]
        let resized = false;
        #[cfg(target_os = "macos")]
        let dark = unread && menu_bar_is_dark(&self.icon);
        #[cfg(not(target_os = "macos"))]
        let dark = false;
        if unread == self.badge_shown && dark == self.badge_dark && !resized {
            return;
        }
        // macOS : template monochrome au repos, icône colorée avec pastille rouge sinon.
        #[cfg(target_os = "macos")]
        let result = if unread {
            match macos_unread_image(dark)
                .and_then(|image| Icon::from_rgba(image.into_raw(), 36, 36).ok())
            {
                Some(icon) => self.icon.set_icon(Some(icon)),
                None => return,
            }
        } else {
            self.icon.set_icon_templated(Some(self.normal.clone()))
        };
        #[cfg(not(target_os = "macos"))]
        let result = self.icon.set_icon(Some(if unread {
            self.badge.clone()
        } else {
            self.normal.clone()
        }));
        match result {
            Ok(()) => {
                self.badge_shown = unread;
                self.badge_dark = dark;
                #[cfg(windows)]
                if resized {
                    self.pixel_size = pixel_size;
                }
                #[cfg(target_os = "macos")]
                configure_macos_image(&self.icon, !unread);
            }
            Err(error) => tracing::warn!(%error, "mise à jour du badge tray impossible"),
        }
    }

    #[cfg(windows)]
    fn refresh_pixel_size(&mut self, size: u32) -> bool {
        if size == self.pixel_size {
            return false;
        }
        if let Some((normal, badge)) = build_icons(size) {
            self.normal = normal;
            self.badge = badge;
            return true;
        }
        false
    }
}

#[cfg(all(feature = "tray", target_os = "macos"))]
const MACOS_TRAY_POINTS: f64 = 18.0;

#[cfg(all(feature = "tray", target_os = "macos"))]
pub(crate) fn configure_macos_image(icon: &TrayIcon, template: bool) {
    use objc2_foundation::NSCopying;
    let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
        return;
    };
    if let Some(item) = icon.ns_status_item() {
        if let Some(button) = item.button(mtm) {
            if let Some(original) = button.image() {
                let image = original.copy();
                // Le bitmap 36 px reste Retina ; sa taille AppKit est explicitement de 18 pt.
                image.setSize(objc2_foundation::NSSize::new(
                    MACOS_TRAY_POINTS,
                    MACOS_TRAY_POINTS,
                ));
                image.setTemplate(template);
                button.setImage(Some(&image));
                item.setLength(objc2_app_kit::NSSquareStatusItemLength);
                debug_assert_eq!(image.size().width, MACOS_TRAY_POINTS);
                debug_assert_eq!(image.size().height, MACOS_TRAY_POINTS);
            }
        }
    }
    debug_assert_eq!(icon.icon_is_template(), template);
}

/// Couleur du texte de la barre des menus : elle suit le fond d'écran, pas seulement le mode
/// sombre du système, d'où la lecture sur le bouton lui-même.
#[cfg(all(feature = "tray", target_os = "macos"))]
fn menu_bar_is_dark(icon: &TrayIcon) -> bool {
    use objc2_app_kit::NSAppearanceCustomization;
    let Some(mtm) = objc2_foundation::MainThreadMarker::new() else {
        return true;
    };
    icon.ns_status_item()
        .and_then(|item| item.button(mtm))
        .map(|button| {
            button
                .effectiveAppearance()
                .name()
                .to_string()
                .contains("Dark")
        })
        .unwrap_or(true)
}

#[cfg(all(feature = "tray", target_os = "macos"))]
fn tray_pixel_size() -> u32 {
    36
}

#[cfg(all(feature = "tray", windows))]
fn tray_pixel_size() -> u32 {
    use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi};
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, SM_CXSMICON};
    let class: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    // SAFETY : classe terminée par NUL ; les appels lisent uniquement les métriques système.
    unsafe {
        let taskbar = FindWindowW(class.as_ptr(), std::ptr::null());
        let dpi = if taskbar.is_null() {
            GetDpiForSystem()
        } else {
            GetDpiForWindow(taskbar)
        };
        GetSystemMetricsForDpi(SM_CXSMICON, dpi.max(96)).clamp(16, 128) as u32
    }
}

#[cfg(all(feature = "tray", not(any(windows, target_os = "macos"))))]
fn tray_pixel_size() -> u32 {
    64
}

// Sans la feature tray, fermer la fenêtre quitte réellement.

/// Sans tray, aucun handler global à poser.
#[cfg(not(feature = "tray"))]
pub(crate) fn install_event_handlers(_ui_ctx: crate::platform::notify::UiContext) {}

#[cfg(not(feature = "tray"))]
pub(crate) struct Tray;

#[cfg(not(feature = "tray"))]
pub(crate) fn wake_native_event_loop() {}

#[cfg(not(feature = "tray"))]
impl Tray {
    /// `None` : l'appelant retombe sur le comportement « pas de tray ».
    pub(crate) fn new(_open_label: &str, _quit_label: &str) -> Option<Self> {
        None
    }

    pub(crate) fn poll(&self) -> Vec<TrayAction> {
        Vec::new()
    }

    pub(crate) fn set_unread(&mut self, _unread: bool) {}

    pub(crate) fn set_update_ready(&mut self, _label: Option<&str>) {}
}

/// Capte une fois le HWND natif de la fenêtre depuis `eframe::Frame`, pour
/// pouvoir la replier/restaurer au niveau OS (Windows uniquement).
#[cfg(windows)]
pub(crate) fn capture_window_handle(frame: &eframe::Frame) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    if win::has_handle() {
        return;
    }
    if let Ok(handle) = frame.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            win::set_handle(win32.hwnd.get());
        }
    }
}

/// Repli/restauration natifs de la fenêtre sous Windows. On ne la cache PAS
/// (`SW_HIDE` couperait les `WM_PAINT` et donc la boucle egui) : on la sort de
/// l'écran et de la barre des tâches (style « outil ») en la gardant visible,
/// pour que le tray et les notifications continuent de fonctionner comme sur
/// macOS.
#[cfg(windows)]
pub(crate) mod win {
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};

    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{RedrawWindow, RDW_INTERNALPAINT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, GetWindowRect, PostMessageW, SetForegroundWindow, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, GWL_EXSTYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER, SW_HIDE, SW_SHOW, SW_SHOWNA, WM_NULL, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    /// Position hors du bureau visible où l'on parque la fenêtre repliée.
    const OFFSCREEN: i32 = -32000;

    static HANDLE: AtomicIsize = AtomicIsize::new(0);
    static SAVED_X: AtomicI32 = AtomicI32::new(0);
    static SAVED_Y: AtomicI32 = AtomicI32::new(0);

    pub(crate) fn set_handle(hwnd: isize) {
        HANDLE.store(hwnd, Ordering::Relaxed);
    }

    pub(crate) fn has_handle() -> bool {
        HANDLE.load(Ordering::Relaxed) != 0
    }

    pub(crate) fn handle() -> Option<HWND> {
        let raw = HANDLE.load(Ordering::Relaxed);
        (raw != 0).then_some(raw as HWND)
    }

    /// Réveille la boucle de messages de la fenêtre, sans rien redessiner.
    ///
    /// `Context::request_repaint` ne suffit pas dans tous les états : egui
    /// n'appelle le rappel de réveil que si le délai demandé est **plus court**
    /// que celui déjà en attente, et remet ce délai à l'infini à la fin de
    /// chaque passe. Or, fenêtre minimisée ou masquée, eframe ne fait plus
    /// aucune passe complète : le délai n'est jamais remis à zéro, toute
    /// demande suivante est donc jugée redondante et ignorée. L'application
    /// dort alors jusqu'au prochain événement système — 3 min 25 mesurées
    /// entre un clic sur « Quitter » et sa prise en compte.
    ///
    /// Poster un message à la fenêtre contourne entièrement cette
    /// comptabilité : winit sort de son attente et eframe refait une passe,
    /// qui dépile la file du tray.
    pub(crate) fn wake_event_loop() {
        let Some(hwnd) = handle() else {
            return;
        };
        // SAFETY : `hwnd` est la fenêtre vivante de l'application.
        //
        // `RDW_INTERNALPAINT` met un `WM_PAINT` en file sans invalider la
        // moindre région : winit le traduit en `RedrawRequested`, dont eframe
        // fait toujours une passe — c'est ce qui dépile le tray. Le `WM_NULL`
        // qui suit ne sert qu'à sortir la boucle de son attente dans les états
        // où Windows ne délivre pas de `WM_PAINT` (fenêtre minimisée).
        unsafe {
            RedrawWindow(
                hwnd,
                std::ptr::null(),
                std::ptr::null_mut(),
                RDW_INTERNALPAINT,
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
        }
    }

    /// Replie la fenêtre : mémorise sa position, la passe en style « outil »
    /// (hors barre des tâches / Alt+Tab) et la déplace hors écran. Elle reste
    /// visible au sens de Windows, donc egui continue de tourner.
    pub(crate) fn hide_offscreen() {
        let Some(hwnd) = handle() else {
            return;
        };
        unsafe {
            let mut rect = RECT {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            };
            if GetWindowRect(hwnd, &mut rect) != 0 && rect.left > OFFSCREEN {
                SAVED_X.store(rect.left, Ordering::Relaxed);
                SAVED_Y.store(rect.top, Ordering::Relaxed);
            }

            // Le passage en « outil » ne met à jour la barre des tâches
            // qu'après un cycle hide/show ; on le fait pendant que la fenêtre
            // part hors écran, puis on la ré-affiche SANS l'activer (SW_SHOWNA).
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let ex = (ex & !(WS_EX_APPWINDOW as isize)) | WS_EX_TOOLWINDOW as isize;
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                OFFSCREEN,
                OFFSCREEN,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            ShowWindow(hwnd, SW_SHOWNA);
        }
    }

    /// Restaure la fenêtre : retire le style « outil », la ramène à sa position
    /// mémorisée, l'affiche et lui donne le premier plan.
    pub(crate) fn restore_onscreen() {
        let Some(hwnd) = handle() else {
            return;
        };
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let ex = (ex & !(WS_EX_TOOLWINDOW as isize)) | WS_EX_APPWINDOW as isize;
            ShowWindow(hwnd, SW_HIDE);
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, ex);
            SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                SAVED_X.load(Ordering::Relaxed),
                SAVED_Y.load(Ordering::Relaxed),
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
            ShowWindow(hwnd, SW_SHOW);
            SetForegroundWindow(hwnd);
        }
    }
}

/// macOS reçoit un masque Retina ; les autres bureaux reçoivent l'icône couleur.
#[cfg(feature = "tray")]
fn build_icons(pixel_size: u32) -> Option<(Icon, Icon)> {
    let (normal, badge) = tray_images(cfg!(target_os = "macos"), pixel_size)?;
    Some((
        Icon::from_rgba(normal.as_raw().clone(), normal.width(), normal.height()).ok()?,
        Icon::from_rgba(badge.as_raw().clone(), badge.width(), badge.height()).ok()?,
    ))
}

#[cfg(feature = "tray")]
pub(crate) fn tray_images(
    templated: bool,
    pixel_size: u32,
) -> Option<(image::RgbaImage, image::RgbaImage)> {
    let data: &[u8] = if templated {
        include_bytes!("../../assets/branding/png/abcom-tray-template-36.png")
    } else {
        match pixel_size {
            16 => include_bytes!("../../assets/branding/png/abcom-app-light-16.png"),
            20 => include_bytes!("../../assets/branding/png/abcom-app-light-20.png"),
            24 => include_bytes!("../../assets/branding/png/abcom-app-light-24.png"),
            32 => include_bytes!("../../assets/branding/png/abcom-app-light-32.png"),
            40 => include_bytes!("../../assets/branding/png/abcom-app-light-40.png"),
            48 => include_bytes!("../../assets/branding/png/abcom-app-light-48.png"),
            64 => include_bytes!("../../assets/branding/png/abcom-app-light-64.png"),
            96 => include_bytes!("../../assets/branding/png/abcom-app-light-96.png"),
            _ => include_bytes!("../../assets/branding/png/abcom-app-light-128.png"),
        }
    };
    let source = image::load_from_memory(data).ok()?;
    let normal = source
        .resize_exact(
            pixel_size,
            pixel_size,
            image::imageops::FilterType::Lanczos3,
        )
        .to_rgba8();
    let mut badged = normal.clone();
    // Un template n'a qu'une couleur : sa pastille reste noire (macOS affiche alors l'icône
    // colorée de `macos_unread_image`). Ailleurs, le rouge des pastilles.
    let color = if templated { [0, 0, 0] } else { BADGE_RED };
    paint_badge_dot(&mut badged, color);
    Some((normal, badged))
}

/// Rouge des pastilles de non-lus, le même que sur le Dock et la barre des tâches.
#[cfg(feature = "tray")]
pub(crate) const BADGE_RED: [u8; 3] = [229, 72, 77];

/// Pastille ronde en haut à droite, un tiers de l'icône, détachée du logo par un liseré
/// transparent et lissée sur son bord.
#[cfg(feature = "tray")]
fn paint_badge_dot(image: &mut image::RgbaImage, color: [u8; 3]) {
    let size = image.width() as f32;
    let radius = (size * 0.21).max(3.0);
    let ring = (size / 18.0).max(1.0);
    let center = (size - radius - 0.5, radius + 0.5);
    for (x, y, pixel) in image.enumerate_pixels_mut() {
        let dx = x as f32 + 0.5 - center.0;
        let dy = y as f32 + 0.5 - center.1;
        let distance = (dx * dx + dy * dy).sqrt();
        let inside = (radius - distance + 0.5).clamp(0.0, 1.0);
        let in_ring = (radius + ring - distance + 0.5).clamp(0.0, 1.0);
        if inside > 0.0 {
            *pixel = image::Rgba([color[0], color[1], color[2], (inside * 255.0) as u8]);
        } else if in_ring > 0.0 {
            pixel[3] = (pixel[3] as f32 * (1.0 - in_ring)) as u8;
        }
    }
}

/// Barre des menus macOS avec non-lus : un template ne peut pas être rouge, donc une icône
/// colorée — logo de la couleur du texte de la barre (clair ou sombre) et pastille rouge.
#[cfg(all(feature = "tray", any(target_os = "macos", test)))]
pub(crate) fn macos_unread_image(dark_menu_bar: bool) -> Option<image::RgbaImage> {
    let (mut image, _) = tray_images(true, 36)?;
    let ink = if dark_menu_bar { 255 } else { 0 };
    for pixel in image.pixels_mut() {
        pixel[0] = ink;
        pixel[1] = ink;
        pixel[2] = ink;
    }
    paint_badge_dot(&mut image, BADGE_RED);
    Some(image)
}

/// Identifiants des entrées du menu.
#[cfg(feature = "tray")]
struct MenuIds<'a> {
    open: &'a MenuId,
    quit: &'a MenuId,
    update: &'a MenuId,
}

#[cfg(feature = "tray")]
fn action_for(raw: RawEvent, ids: &MenuIds) -> Option<TrayAction> {
    match raw {
        RawEvent::Menu(id) if id == *ids.open => Some(TrayAction::Open),
        RawEvent::Menu(id) if id == *ids.quit => Some(TrayAction::Quit),
        RawEvent::Menu(id) if id == *ids.update => Some(TrayAction::RestartToUpdate),
        RawEvent::Menu(_) => None,
        RawEvent::Click => Some(TrayAction::Open),
    }
}

#[cfg(test)]
#[path = "../tests/test_platform_tray.rs"]
mod tests;
