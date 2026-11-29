//! Signaux hors de la fenêtre : notifications système au nom d'Abcom et pastille de non-lus
//! sur l'icône de l'application (Dock macOS, barre des tâches Windows, lanceurs Linux).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use crate::util::MutexExt;

/// Identifiant de l'application : AppUserModelID Windows (le bundle macOS porte le même).
#[cfg(windows)]
pub(crate) const APP_ID: &str = "corp.abnd.abcom";

/// Au-delà, la pastille affiche « 99+ » : un compteur plus long déborde du Dock.
#[cfg(any(target_os = "macos", test))]
const BADGE_MAX: usize = 99;

/// Texte de la pastille du Dock ; `None` quand il n'y a rien à signaler.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn badge_label(count: usize) -> Option<String> {
    match count {
        0 => None,
        n if n > BADGE_MAX => Some(format!("{BADGE_MAX}+")),
        n => Some(n.to_string()),
    }
}

/// Pastille ronde rouge en RGBA, lissée sur le bord : superposition de la barre des tâches.
#[cfg(any(windows, test))]
pub(crate) fn badge_dot_rgba(size: u32) -> Vec<u8> {
    const RED: [u8; 3] = [229, 72, 77];
    let radius = size as f32 / 2.0;
    let mut pixels = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let dx = x as f32 + 0.5 - radius;
            let dy = y as f32 + 0.5 - radius;
            // Couverture du pixel par le disque, sur un pixel de transition.
            let coverage = (radius - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            pixels.extend_from_slice(&RED);
            pixels.push((coverage * 255.0).round() as u8);
        }
    }
    pixels
}

/// Conversation d'une notification système : `None` désigne « Tous ».
pub(crate) type Conversation = Option<String>;

/// Conversations des notifications affichées, par identifiant, pour ouvrir la bonne au clic.
static TARGETS: Mutex<Vec<(String, Conversation)>> = Mutex::new(Vec::new());
/// Conversation d'une notification cliquée, en attente de l'interface.
static CLICKED: Mutex<Option<Conversation>> = Mutex::new(None);
/// Réveil de l'interface au clic sur une notification.
static UI: OnceLock<crate::platform::notify::UiContext> = OnceLock::new();
/// Au-delà, les plus anciennes notifications ne mènent plus nulle part : le système les a
/// retirées depuis longtemps.
const MAX_TARGETS: usize = 64;

/// À appeler une fois au démarrage, sur le thread principal, avant la première notification :
/// nom et icône d'Abcom (et non ceux de PowerShell), autorisation macOS, clic vers la
/// conversation.
pub(crate) fn init_notifications(
    ui: crate::platform::notify::UiContext,
    data_dir: &std::path::Path,
) {
    let _ = UI.set(ui);
    #[cfg(target_os = "macos")]
    {
        let _ = data_dir;
        macos::init_notifications();
    }
    #[cfg(windows)]
    if let Err(error) = windows::register_app_user_model_id(data_dir) {
        tracing::warn!(%error, "enregistrement de l'AppUserModelID");
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = data_dir;
}

/// Le système refuse les notifications d'Abcom (macOS : refus mémorisé, jamais redemandé).
pub(crate) fn notifications_blocked() -> bool {
    #[cfg(target_os = "macos")]
    return macos::blocked();
    #[cfg(not(target_os = "macos"))]
    false
}

/// Relit l'autorisation auprès du système ; la réponse arrive en arrière-plan et réveille
/// l'interface. À appeler quand on affiche le réglage, pas à chaque image.
pub(crate) fn refresh_notification_permission() {
    #[cfg(target_os = "macos")]
    macos::refresh_permission();
}

/// Réglage système des notifications d'Abcom, à ouvrir quand elles sont refusées.
pub(crate) const SYSTEM_NOTIFICATION_SETTINGS: Option<&str> = if cfg!(target_os = "macos") {
    Some("x-apple.systempreferences:com.apple.Notifications-Settings.extension?id=corp.abnd.abcom")
} else {
    None
};

/// Conversation de la dernière notification cliquée, une seule fois.
pub(crate) fn take_clicked_conversation() -> Option<Conversation> {
    CLICKED.lock_safe().take()
}

/// Identifiant unique d'une notification, retenu avec sa conversation.
fn remember_target(conversation: Conversation) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let id = format!(
        "abcom-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    );
    let mut targets = TARGETS.lock_safe();
    if targets.len() >= MAX_TARGETS {
        targets.remove(0);
    }
    targets.push((id.clone(), conversation));
    id
}

/// Clic sur une notification : l'interface ouvrira sa conversation.
#[cfg_attr(windows, allow(dead_code))]
fn notification_clicked(id: &str) {
    let conversation = TARGETS
        .lock_safe()
        .iter()
        .find(|(known, _)| known == id)
        .map(|(_, conversation)| conversation.clone());
    let Some(conversation) = conversation else {
        return;
    };
    *CLICKED.lock_safe() = Some(conversation);
    if let Some(ctx) = UI.get().and_then(|ui| ui.get()) {
        ctx.request_repaint();
    }
    crate::platform::tray::wake_native_event_loop();
}

/// Notification système, envoyée d'un fil détaché : l'appel peut bloquer selon l'OS.
/// Silencieuse partout : le son d'Abcom est réglé à part et joué par l'application.
pub(crate) fn show_notification(summary: String, body: String, conversation: Conversation) {
    let id = remember_target(conversation);
    #[cfg(target_os = "macos")]
    macos::show(&id, &summary, &body);
    #[cfg(not(target_os = "macos"))]
    {
        let spawned = std::thread::Builder::new()
            .name("abcom-notify".into())
            .spawn(move || show_with_notify_rust(&id, &summary, &body));
        if let Err(error) = spawned {
            tracing::warn!(%error, "fil de notification non créé");
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn show_with_notify_rust(id: &str, summary: &str, body: &str) {
    let mut notification = notify_rust::Notification::new();
    notification.appname("Abcom").summary(summary).body(body);
    #[cfg(windows)]
    {
        let _ = id;
        notification.app_id(APP_ID);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let desktop = super::icons::desktop_app_id(super::in_flatpak());
        notification
            .icon(desktop)
            .hint(notify_rust::Hint::DesktopEntry(desktop.to_string()))
            .hint(notify_rust::Hint::SuppressSound(true))
            // Action par défaut : un clic sur la bulle ouvre la conversation.
            .action("default", "Abcom");
    }
    match notification.show() {
        #[cfg(all(unix, not(target_os = "macos")))]
        Ok(handle) => handle.wait_for_action(|action| {
            if action == "default" {
                notification_clicked(id);
            }
        }),
        #[cfg(windows)]
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "notification système non affichée"),
    }
}

/// Pastille de non-lus sur l'icône de l'application. Ne touche au système qu'au changement.
pub(crate) struct AppBadge {
    shown: usize,
    #[cfg(target_os = "linux")]
    launcher: tokio::sync::watch::Sender<usize>,
}

impl AppBadge {
    /// Sous Linux, la pastille passe par D-Bus : la tâche d'émission vit dans le runtime.
    /// Sans runtime (tests), elle reste locale.
    pub(crate) fn new(runtime: Option<&tokio::runtime::Handle>) -> Self {
        #[cfg(target_os = "linux")]
        {
            let (launcher, updates) = tokio::sync::watch::channel(0);
            if let Some(runtime) = runtime {
                runtime.spawn(linux::publish_launcher_count(updates));
            }
            Self { shown: 0, launcher }
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = runtime;
            Self { shown: 0 }
        }
    }

    /// Affiche `count` non-lus (0 efface la pastille). Sur le thread principal : AppKit l'exige.
    pub(crate) fn set(&mut self, count: usize, description: &str) {
        if count == self.shown {
            return;
        }
        self.shown = count;
        #[cfg(target_os = "macos")]
        {
            let _ = description;
            macos::set_dock_badge(badge_label(count).as_deref());
        }
        #[cfg(windows)]
        windows::set_taskbar_overlay(count > 0, description);
        #[cfg(target_os = "linux")]
        {
            let _ = description;
            self.launcher.send_replace(count);
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{Bool, ProtocolObject};
    use objc2::{define_class, msg_send, AllocAnyThread};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{
        MainThreadMarker, NSBundle, NSError, NSObject, NSObjectProtocol, NSString,
    };
    use objc2_user_notifications::{
        UNAuthorizationOptions, UNAuthorizationStatus, UNMutableNotificationContent,
        UNNotification, UNNotificationPresentationOptions, UNNotificationRequest,
        UNNotificationResponse, UNNotificationSettings, UNUserNotificationCenter,
        UNUserNotificationCenterDelegate,
    };

    define_class!(
        // SAFETY : NSObject n'impose rien aux sous-classes ; pas de `Drop`.
        #[unsafe(super(NSObject))]
        #[name = "AbcomNotificationDelegate"]
        struct NotificationDelegate;

        unsafe impl NSObjectProtocol for NotificationDelegate {}

        // SAFETY : signatures conformes au protocole UNUserNotificationCenterDelegate.
        unsafe impl UNUserNotificationCenterDelegate for NotificationDelegate {
            /// Abcom au premier plan (notification d'essai) : bannière quand même, sans son.
            #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
            fn will_present(
                &self,
                _center: &UNUserNotificationCenter,
                _notification: &UNNotification,
                handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
            ) {
                handler.call((UNNotificationPresentationOptions::Banner
                    | UNNotificationPresentationOptions::List,));
            }

            /// Clic sur la notification : ouvrir sa conversation.
            #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
            fn did_receive(
                &self,
                _center: &UNUserNotificationCenter,
                response: &UNNotificationResponse,
                handler: &block2::DynBlock<dyn Fn()>,
            ) {
                let id = response.notification().request().identifier().to_string();
                super::notification_clicked(&id);
                handler.call(());
            }
        }
    );

    /// Le centre de notifications exige un bundle (`Abcom.app`) : un binaire nu le ferait
    /// lever une exception.
    fn center() -> Option<Retained<UNUserNotificationCenter>> {
        NSBundle::mainBundle().bundleIdentifier()?;
        Some(UNUserNotificationCenter::currentNotificationCenter())
    }

    /// Refus constaté du système : l'interface le signale, avec le chemin du réglage.
    static BLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub(super) fn blocked() -> bool {
        BLOCKED.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn set_blocked(blocked: bool) {
        let changed = BLOCKED.swap(blocked, std::sync::atomic::Ordering::Relaxed) != blocked;
        if changed {
            if let Some(ctx) = super::UI.get().and_then(|ui| ui.get()) {
                ctx.request_repaint();
            }
        }
    }

    pub(super) fn refresh_permission() {
        let Some(center) = center() else {
            return;
        };
        let done = RcBlock::new(|settings: std::ptr::NonNull<UNNotificationSettings>| {
            // SAFETY : réglages valides fournis par le système pour la durée de l'appel.
            let status = unsafe { settings.as_ref() }.authorizationStatus();
            set_blocked(status == UNAuthorizationStatus::Denied);
        });
        center.getNotificationSettingsWithCompletionHandler(&done);
    }

    pub(super) fn init_notifications() {
        let Some(center) = center() else {
            tracing::warn!("hors d'un bundle .app : pas de notification système sous macOS");
            return;
        };
        // SAFETY : objet neuf ; `init` de NSObject.
        let delegate: Retained<NotificationDelegate> =
            unsafe { msg_send![NotificationDelegate::alloc(), init] };
        center.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        // Le centre ne garde qu'une référence faible : le délégué vit autant que l'application.
        std::mem::forget(delegate);
        let done = RcBlock::new(|granted: Bool, error: *mut NSError| {
            set_blocked(!granted.as_bool());
            if granted.as_bool() {
                tracing::info!("notifications macOS autorisées");
            } else {
                // SAFETY : pointeur nul ou NSError valide fourni par le système.
                let reason =
                    unsafe { error.as_ref() }.map(|e| e.localizedDescription().to_string());
                tracing::warn!(
                    ?reason,
                    "notifications macOS refusées dans Réglages Système"
                );
            }
        });
        center.requestAuthorizationWithOptions_completionHandler(
            UNAuthorizationOptions::Alert | UNAuthorizationOptions::Badge,
            &done,
        );
    }

    pub(super) fn show(id: &str, title: &str, body: &str) {
        let Some(center) = center() else {
            return;
        };
        let content = UNMutableNotificationContent::new();
        content.setTitle(&NSString::from_str(title));
        content.setBody(&NSString::from_str(body));
        let request = UNNotificationRequest::requestWithIdentifier_content_trigger(
            &NSString::from_str(id),
            &content,
            None,
        );
        let done = RcBlock::new(|error: *mut NSError| {
            // SAFETY : pointeur nul ou NSError valide fourni par le système.
            if let Some(error) = unsafe { error.as_ref() } {
                tracing::warn!(erreur = %error.localizedDescription(), "notification non affichée");
            }
        });
        center.addNotificationRequest_withCompletionHandler(&request, Some(&done));
    }

    pub(super) fn set_dock_badge(label: Option<&str>) {
        let Some(mtm) = MainThreadMarker::new() else {
            tracing::warn!("pastille du Dock hors du thread principal");
            return;
        };
        let label = label.map(NSString::from_str);
        NSApplication::sharedApplication(mtm)
            .dockTile()
            .setBadgeLabel(label.as_deref());
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::collections::HashMap;

    use zbus::Variant;

    /// Interface lue par KDE Plasma, Ubuntu Dock, Dash to Dock et Plank, entre autres.
    const INTERFACE: &str = "com.canonical.Unity.LauncherEntry";

    pub(super) async fn publish_launcher_count(mut updates: tokio::sync::watch::Receiver<usize>) {
        let Ok(connection) = zbus::Connection::session().await else {
            tracing::debug!("pas de bus de session : pastille du lanceur indisponible");
            return;
        };
        let id = super::super::icons::desktop_app_id(super::super::in_flatpak());
        let app_uri = format!("application://{id}.desktop");
        while updates.changed().await.is_ok() {
            let count = *updates.borrow_and_update();
            let properties = HashMap::from([
                ("count", Variant::from(count as i64)),
                ("count-visible", Variant::from(count > 0)),
            ]);
            let sent = connection
                .emit_signal(
                    None::<&str>,
                    "/corp/abnd/abcom",
                    INTERFACE,
                    "Update",
                    &(app_uri.as_str(), properties),
                )
                .await;
            if let Err(error) = sent {
                tracing::debug!(%error, "pastille du lanceur non publiée");
            }
        }
    }
}

#[cfg(windows)]
mod windows {
    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows_sys::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIcon, DestroyIcon, GetSystemMetrics, HICON, SM_CXSMICON,
    };

    const CLSID_TASKBAR_LIST: GUID = GUID::from_u128(0x56fdf344_fd6d_11d0_958a_006097c9a090);
    const IID_ITASKBAR_LIST3: GUID = GUID::from_u128(0xea1afb91_9e28_4b86_90e9_9e9f8a5eefaf);

    /// Table virtuelle d'`ITaskbarList3`, jusqu'à `SetOverlayIcon` (emplacement 18).
    #[repr(C)]
    struct TaskbarListVtbl {
        _query_interface: usize,
        _add_ref: usize,
        release: unsafe extern "system" fn(*mut TaskbarList) -> u32,
        hr_init: unsafe extern "system" fn(*mut TaskbarList) -> i32,
        // AddTab … ThumbBarSetImageList : emplacements 4 à 17, inutilisés.
        _unused: [usize; 14],
        set_overlay_icon:
            unsafe extern "system" fn(*mut TaskbarList, HWND, HICON, *const u16) -> i32,
    }

    #[repr(C)]
    struct TaskbarList {
        vtbl: *const TaskbarListVtbl,
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Notifications d'une application non empaquetée : Windows lit son nom et son icône
    /// sous `HKCU\Software\Classes\AppUserModelId\<id>`, sans droits administrateur.
    pub(super) fn register_app_user_model_id(data_dir: &std::path::Path) -> std::io::Result<()> {
        let icon = data_dir.join("notification-icon.png");
        let png: &[u8] = include_bytes!("../../assets/app_icon.png");
        if std::fs::read(&icon).ok().as_deref() != Some(png) {
            std::fs::create_dir_all(data_dir)?;
            std::fs::write(&icon, png)?;
        }
        let key = wide(&format!(
            r"Software\Classes\AppUserModelId\{}",
            super::APP_ID
        ));
        for (name, value) in [
            ("DisplayName", "Abcom".to_string()),
            ("IconUri", icon.to_string_lossy().into_owned()),
        ] {
            let name = wide(name);
            let value = wide(&value);
            // SAFETY : chaînes UTF-16 terminées par NUL, taille en octets NUL compris.
            let status = unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    REG_SZ,
                    value.as_ptr().cast(),
                    (value.len() * 2) as u32,
                )
            };
            if status != 0 {
                return Err(std::io::Error::from_raw_os_error(status as i32));
            }
        }
        Ok(())
    }

    /// Pastille rouge en surimpression sur le bouton de la barre des tâches. COM vit dans un
    /// fil à part : son appartement ne doit pas interférer avec les sélecteurs de fichiers.
    pub(super) fn set_taskbar_overlay(shown: bool, description: &str) {
        let Some(hwnd) = crate::platform::tray::win::handle() else {
            return;
        };
        let hwnd = hwnd as isize;
        let description = wide(description);
        let spawned = std::thread::Builder::new()
            .name("abcom-taskbar".into())
            .spawn(move || apply_overlay(hwnd as HWND, shown, &description));
        if let Err(error) = spawned {
            tracing::debug!(%error, "fil de la barre des tâches non créé");
        }
    }

    fn apply_overlay(hwnd: HWND, shown: bool, description: &[u16]) {
        // SAFETY : COM est initialisé puis libéré dans ce fil ; l'objet obtenu est utilisé
        // selon la table d'ITaskbarList3 puis relâché ; la barre des tâches copie l'icône
        // avant qu'elle soit détruite.
        unsafe {
            let initialized = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
            let mut object: *mut TaskbarList = std::ptr::null_mut();
            let created = CoCreateInstance(
                &CLSID_TASKBAR_LIST,
                std::ptr::null_mut(),
                CLSCTX_INPROC_SERVER,
                &IID_ITASKBAR_LIST3,
                (&mut object as *mut *mut TaskbarList).cast(),
            );
            if created >= 0 && !object.is_null() {
                let vtbl = &*(*object).vtbl;
                if (vtbl.hr_init)(object) >= 0 {
                    let icon = if shown {
                        dot_icon()
                    } else {
                        std::ptr::null_mut()
                    };
                    let result = (vtbl.set_overlay_icon)(object, hwnd, icon, description.as_ptr());
                    if result < 0 {
                        tracing::debug!(result, "pastille de la barre des tâches refusée");
                    }
                    if !icon.is_null() {
                        DestroyIcon(icon);
                    }
                }
                (vtbl.release)(object);
            } else {
                tracing::debug!(created, "ITaskbarList3 indisponible");
            }
            if initialized >= 0 {
                CoUninitialize();
            }
        }
    }

    /// Icône 32 bits à la taille des petites icônes du système (DPI compris).
    fn dot_icon() -> HICON {
        // SAFETY : simple lecture d'une métrique système.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
        let mut bgra = super::badge_dot_rgba(size);
        for pixel in bgra.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        // Masque ET à zéro : l'alpha du bitmap couleur fait foi. Lignes alignées sur 16 bits.
        let mask = vec![0u8; size.div_ceil(16) as usize * 2 * size as usize];
        // SAFETY : tampons aux dimensions annoncées (32 bits par pixel, masque 1 bit aligné).
        unsafe {
            CreateIcon(
                std::ptr::null_mut(),
                size as i32,
                size as i32,
                1,
                32,
                mask.as_ptr(),
                bgra.as_ptr(),
            )
        }
    }
}

#[cfg(test)]
#[path = "../tests/test_platform_attention.rs"]
mod tests;
