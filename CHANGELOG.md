# Changelog — Abcom

Toutes les modifications notables sont documentées ici.  
Format basé sur [Keep a Changelog](https://keepachangelog.com/fr/1.0.0/), versioning [SemVer](https://semver.org/lang/fr/).

---

## [Non publié]

### Corrigé
- Paramètres → Profil : la photo de profil reste affichée dans l'aperçu quand un nom affiché est choisi

## [1.0.0-beta.4]

### Ajouté
- Nom affiché personnalisable dans Paramètres → Profil. Le nom de session reste visible quand il diffère du nom affiché ; un clic sur le nom ou la photo d’un auteur ouvre sa fiche avec les deux noms
- Paramètres → Notifications : notifications système, aperçu du message, son, pastille de non-lus et clignotement se règlent chacun, avec une notification d'essai. Tout est actif par défaut
- Pastille du nombre de non-lus sur l'icône de l'application : Dock macOS, surimpression rouge sur la barre des tâches Windows, lanceurs Linux compatibles (KDE Plasma, Ubuntu Dock, Dash to Dock)
- La fenêtre clignote dans la barre des tâches (rebond dans le Dock sous macOS) à l'arrivée d'un message quand elle est au second plan ou réduite
- Windows ARM64 natif (archive et installateur), app macOS universelle (DMG et archive pour Apple silicon et Intel), paquets Linux ARM64. Les binaires Linux sont compilés sur Ubuntu 22.04 pour rester compatibles avec les distributions plus anciennes
- Recherche de mises à jour dans Paramètres → Général, téléchargement vérifié par Minisign et bouton « Redémarrer pour mettre à jour » dans l’en-tête et le menu du tray. Une version qui ne démarre pas est remplacée par la version précédente, avec restauration de la base d’avant la mise à jour. Depuis la bêta 3, installer la bêta 4 manuellement

### Modifié
- Les AppImage portent un nom stable `Abcom-<arch>.AppImage` et se mettent à jour au même emplacement
- Envoi des messages : la combinaison se choisit dans Paramètres → Général (Entrée, Ctrl/Cmd+Entrée ou Maj+Entrée). Entrée envoie désormais par défaut, Maj+Entrée va à la ligne ; la zone de saisie rappelle la combinaison choisie
- Une seule croix de fermeture pour toutes les fenêtres et les éléments qu'on retire : même dessin, rouge au survol, avec infobulle et nom accessible
- L'aperçu d'image, les participants, le renommage et la suppression d'un contact deviennent modaux, comme les paramètres : fond assombri, fermeture par la croix, Échap ou un clic sur le fond. Le panneau GIF reste un panneau ancré, sans croix

### Corrigé
- GIF, mèmes et stickers disponibles dans toutes les releases (Windows, macOS, Linux, AppImage, Flatpak) : la clé Klipy de production est intégrée à la compilation par la CI de release, qui échoue si elle manque. `ABCOM_KLIPY_API_KEY` reste prioritaire à l'exécution
- La zone de saisie ne saute plus quand on ajoute ou retire une ligne : l'image dimensionnée avant la frappe, qui débordait sous la fenêtre, n'est plus affichée
- Les notifications système portent le nom et l'icône d'Abcom sur macOS et Windows. Sur les macOS récents, elles sont de nouveau délivrées grâce à `UserNotifications`, qui demande l'autorisation au premier lancement
- Un clic sur une notification système ouvre sa conversation
- Pastilles de non-lus lisibles quel que soit le zoom ou la taille du texte : pilule à la taille du texte dans la barre latérale, sans chevauchement avec l'épingle, noms longs coupés sur « … » ; disque rouge quatre fois plus grand dans le tray, en couleur sous macOS
- Une fenêtre ouverte mais derrière une autre application affiche aussi les notifications système ; seules la fenêtre repliée ou réduite le faisaient
- Les sourdines et l'activation du son sont conservées au redémarrage
- Le texte tapé dans une fenêtre (création de salon, recherche, renommage, paramètres…) ne s'écrit plus aussi dans la conversation derrière, et la touche d'envoi n'y fait plus partir le brouillon
- « En train d'écrire » ne s'affiche que dans la conversation où la personne écrit : « Tous », un salon ou le privé. Une version antérieure n'indique pas la conversation : son indicateur n'est plus affiché, le reste fonctionne sans changement
- La zone d'écriture affiche le pointeur de texte (barre en « I ») au survol et pendant une sélection à la souris ; sa barre de défilement garde la flèche
- La fenêtre des participants retient elle aussi le clavier et se ferme avec Échap ; la croix de la réponse en cours annonce « Annuler la réponse » au lieu de « Retirer la pièce jointe »

### Sécurité
- Composants mis à jour pour les avis RustSec : `serde_json` 1.0.157, `snow` 0.10.3 (chiffrement des échanges, même protocole), `curve25519-dalek` 5.1.1, `zbus` 6.9.0 ; les versions retirées de `serde` et `pin-project-lite` sont remplacées
- Chaque fichier de release est signé avec minisign par une clé réservée à la CI de release ; la publication échoue si le tag n'est pas sur `main` ou si une signature ne se vérifie pas. Base de la mise à jour automatique

### Maintenance
- Composants mis à jour : egui/eframe 0.38.1, rusqlite 0.44 (SQLite 3.55.0), walkdir 3, tray-icon 0.28, resvg 0.51, jiff 1.1.1, zip 9.10, Tokio 1.55, AccessKit 0.24.2 et les montées transitives compatibles ; images Rust 1.100 et actions GitHub figées sur empreinte. Protocole réseau inchangé, base lisible par la bêta 3 comme par cette version. egui 0.38 apporte ses corrections de saisie et de défilement ; l'espacement de l'interface est conservé
- Banc d'essai de la mise à jour automatique (`make update-lab`, feature `update-test`) : N → N+1 puis version cassée → retour arrière, avec vérification de la conservation des messages sous Ubuntu, macOS et Windows

## [1.0.0-beta.3] — 2026-11-25

Première release publiée sur GitHub : installateur et archive Windows, app macOS et cask Homebrew, AppImage, Flatpak et archive Linux, manifeste WinGet, flake Nix. Binaires non signés, par décision ([ADR 0002](docs/adr/0002-no-code-signing.fr.md)).

Elle remplace la 1.0.0-beta.2 du 23 novembre, retirée : son installateur Windows ouvrait un terminal à côté de l'application, dont la fermeture quittait l'application.

### Maintenance
- Dock macOS : empêche eframe de remplacer l’ICNS du bundle par le PNG de fenêtre ; contrôle natif de l’icône après trois frames, avec contre-épreuve de l’ancien défaut
- Tailles natives corrigées : tray macOS de 18 points avec cible de clic système, marges optiques du Dock, ICO Windows enrichi et tray adapté au DPI
- Tray Linux migré vers KSNI sans GTK/AppIndicator, puis chaîne D-Bus migrée vers zbus 6 : plus aucune exception RustSec (issue #59 close), correctifs locaux documentés dans `vendor/`
- Les tests unitaires tournent aussi sous Windows et macOS en CI, plus seulement `cargo check`
- `chrono`, déclaré non maintenu (RUSTSEC-2026-0543), est remplacé par `jiff` : heure locale correcte sur les trois systèmes, formats et horodatages stockés inchangés
- Tests e2e natifs (`scripts/e2e/`, `make e2e`) : l'application réelle sur l'hôte macOS et sur les VM du laboratoire local (Windows, GNOME avec et sans tray, KDE, XFCE), avec des binaires publiés par la CI
- Mise à jour des dépendances directes et transitives, avec adaptation à egui 0.37 et ZIP 9 ; les vulnérabilités signalées sont corrigées

### Corrigé
- Windows : l'application ne s'ouvre plus avec un terminal ; le fermer quittait l'application et il affichait les journaux. Le binaire est une application graphique, contrôlée par la CI avant chaque release ; l'aide et les erreurs de ligne de commande s'affichent dans le terminal appelant
- Le texte tapé s'affiche une image plus tôt : une seule image en file au lieu de deux (`SurfaceConfig::LOW_LATENCY` d'egui)
- Champ de saisie actif : le curseur clignotant ne redessine la fenêtre qu'à chaque bascule (2 images/s au lieu de 4), soit deux fois moins de calcul au repos, sensible avec un rendu logiciel (VM, absence de pilote graphique)
- `abcom --help` et `--version` répondent sans démarrer l'application ; auparavant, `--help` était pris pour un pseudo et annoncé sur le réseau local, et toute option inconnue est désormais refusée
- Les tailles de fichier s'affichent identiquement dans la conversation et dans l'onglet Stockage (unités décimales : ko, Mo, Go)
- L'export d'une conversation horodate les messages à l'heure locale, comme l'interface, et non plus en UTC
- Une instance secondaire (`ABCOM_INSTANCE`, `make run2`, tests) ne réécrit plus le démarrage automatique de l'instance principale : l'entrée système est unique
- Le démarrage automatique lance `abcom --minimized` : l'application s'ouvre directement dans le tray au lieu d'afficher sa fenêtre à chaque ouverture de session (fenêtre affichée s'il n'y a pas de tray). Le chemin est mis entre guillemets sous Windows et Linux pour supporter les espaces
- Sous Linux, le tray n'est utilisé que si un hôte peut l'afficher (`StatusNotifierWatcher` avec un hôte enregistré, attendu jusqu'à 20 s en démarrage réduit) : sous GNOME standard, la fenêtre ne disparaît plus dans un tray invisible
- L'archive Linux signale les bibliothèques d'exécution manquantes (`abcom-install.sh`), désormais listées dans la doc d'installation
- Sous Linux, le mode « système » suit vraiment le clair/sombre du bureau (portail XDG, puis réglages KDE, XFCE ou GTK), en direct et barre de titre comprise : l'application restait sombre sur un bureau clair, winit ne remontant pas ce thème
- Sous Wayland (GNOME, KDE), le logo d'Abcom remplace l'icône générique « W » : l'application installe son entrée de menu `abcom.desktop` et son icône quand aucun paquet ne les fournit, et le script d'installation écrit la même entrée, sans terminal
- Sous Windows, le démarrage automatique s'inscrit pour l'utilisateur (HKCU) et non plus pour toute la machine lorsque le compte est administrateur
- Sous Windows, un arrêt du système avec Abcom ouvert n'est plus pris pour un plantage du pilote graphique : la session est jugée saine après 5 s, avec un réveil programmé même au repos ou dans le tray. Auparavant, la session suivante basculait vers Vulkan et ne démarrait pas sur un PC sans pilote Vulkan
- Le texte d'aide du champ de saisie suit la langue de l'interface (il restait en anglais)

### Documentation
- Cartes de partage GitHub EN/FR de 1280 × 640 px, sources SVG et PNG reproductibles avec la nouvelle identité ; procédure d’activation documentée
- Rangement de la racine, retrait des anciens plans et documents remplacés, conservation des décisions et du protocole de mesure dans les guides actuels
- README courts en anglais et français, sommaires et guides bilingues, dépannage/FAQ et contrôle local des liens et des traductions

### Ajouté
- Image disque `abcom-macos-aarch64.dmg` dans chaque release : l'ouvrir, puis glisser Abcom dans Applications. L'archive `.tar.gz` reste publiée pour le cask Homebrew
- **Variantes de polices** : vrais italiques et gras italiques lorsqu’ils existent, association des coupes des polices personnelles avec validation de famille/style et persistance ; Lexend conserve un italique simulé explicite. Le catalogue télécharge les variantes disponibles après consentement
- Linux : AppImage et bundle Flatpak construits sans catalogue public, avec icônes, licences, empreintes et tests de fenêtre sous Xvfb ; téléchargements GitHub documentés en EN/FR
- Distribution sans catalogue public : cask Homebrew local, installateur Windows par utilisateur et manifeste WinGet, flake Nix verrouillé ; recettes et empreintes produites depuis les artefacts réels de release
- **Logos natifs** : nouvelle icône embarquée, masque adaptatif du tray macOS avec badge monochrome, Dock Retina et bundle `.app`, ICO intégré au binaire Windows et aux raccourcis, logo de lanceur Linux
- **Identité visuelle** : symbole bicolore, variantes monochromes et au trait, logotype vectorisé, icônes clair/sombre et tray avec exports PNG jusqu’à 1024 px, aperçus et documentation EN/FR ; génération reproductible avec le moteur SVG existant
- **Onglet Apparence** (Paramètres) : dix thèmes intégrés en clair et en sombre (Classique, Salon, Givre, Nocturne, Sable, Ardoise, Guimauve, Encre, Forêt, Lisible), tailles de texte séparées pour l'interface et pour les conversations avec une taille générale qui agrandit tout d'un coup, interligne et espacement des lettres des conversations, couleurs modifiables (quatre principales et section Avancé de vingt et un rôles) avec contraste WCAG en direct, aperçu, et thèmes personnels (copie d'un thème intégré, duplication, renommage, suppression). Les emojis ne changent jamais de taille
- **Polices au choix**, pour l'interface et pour les conversations séparément : Noto Sans, Inter, Atkinson Hyperlegible, Lexend, OpenDyslexic, Literata, Nunito et JetBrains Mono (toutes sous licence OFL), chacune affichée dans sa propre police, ou un fichier importé (`.ttf`, `.otf`, `.ttc`, `.woff`, `.woff2`). Tout fichier est décodé et validé avant d'atteindre egui, qui panique sur une police illisible
- **Catalogue de polices en ligne**, **désactivé par défaut** : une case autorise l'application à contacter `api.fontsource.org` et `cdn.jsdelivr.net` (qui voient l'adresse IP). Liste recherchable des polices OFL et Apache, mise en cache sept jours, téléchargement annulable. Voir [docs/03](docs/03-reseau-et-securite.md)
- **Identifiant immuable pour les salons** : le nom d'un groupe devient un simple libellé, renommable sans rien casser. Auparavant le nom entrait dans le hash des messages, si bien qu'un renommage orphelinait d'un coup réactions, accusés et repère de lecture. Migration de base automatique ; **le protocole passe en version 3**, les pairs restés en version 2 ne se connectent plus
- **Cahier de tests manuels** ([docs/10](docs/10-cahier-de-tests.md)) : fonctionnalités, régressions et spécificités par OS
- **Recherche dans l'historique** (Cmd/Ctrl+F) : index FTS5 sans seconde copie des messages sur le disque, recherche au fil de la frappe, clic sur un résultat pour sauter au message
- **Raccourcis clavier globaux** : Cmd/Ctrl+F recherche, Cmd/Ctrl+, paramètres, Ctrl+Tab et Ctrl+Maj+Tab pour changer de conversation, Échap ferme la surcouche la plus haute
- **Glisser-déposer** de fichiers directement dans la fenêtre
- **Journal fichier** tournant dans `<données>/logs/`, en plus de la console
- **Messages hors ligne** : un message écrit à un pair absent reste dans le fil et part automatiquement à sa reconnexion, au lieu d'être refusé — la file est persistée, un redémarrage ne perd rien
- **Annonces de découverte signées** (Ed25519 dérivé de l'identité Noise) avec horodatage : plus personne ne peut injecter de pairs fantômes sur le LAN ni rejouer une annonce capturée
- **Export d'une conversation** en texte et **compaction de la base** (Paramètres → Général → Données)
- Ré-appairage explicite après un changement de clé d'identité : l'alerte propose « Faire confiance à la nouvelle clé » (la connexion reste refusée tant que l'utilisateur n'a pas tranché) — jusqu'ici, un pair réinstallé était bloqué sans recours
- Compteurs de session dans Paramètres → Général → Diagnostic : paquets envoyés, reçus, **jetés**, pairs vus — les pertes réseau silencieuses deviennent visibles
- Bannière « X : injoignable, message non envoyé » quand aucune connexion sécurisée ne peut être établie (auparavant, l'échec n'existait que dans les logs, invisibles sur un binaire release)
- Rapport de crash : la cause d'une panique est écrite dans `last-panic.txt` du répertoire de données avant l'arrêt
- Pipeline de release (tag `v*`) : binaires Linux/macOS/Windows et `SHA256SUMS` attachés à une GitHub Release ; veille mensuelle `cargo outdated` + `cargo audit`
- MSRV déclarée (`rust-version = "1.95"`) et vérifiée en CI ; `cargo audit` et `cargo deny` désormais exécutés sur `dev` comme sur `main`

### Corrigé
- AppImage : le démarrage automatique vise le fichier durable ; Flatpak : identifiant de bureau cohérent et démarrage automatique signalé indisponible sans portail Background
- Installation macOS : signature ad hoc complète du bundle et vérification d’intégrité ; distinction entre compilation locale et téléchargement en quarantaine
- Démarrage automatique : réécrit le chemin d’une préférence active après déplacement ou mise à jour de l’application
- Bouton GIF : conserve sa largeur et la position du texte au survol, y compris aux densités intermédiaires ; les marges tiennent compte de la bordure réellement dessinée
- Paramètres : colonnes lisibles dans Stockage, Crédits et Général, actions de stockage adaptées aux petites fenêtres, défilement unique par onglet ; la licence suit la taille du texte et replie ses paragraphes à la largeur disponible
- Le choix clair, sombre ou système **n'était pas conservé** : il revenait à « système » à chaque lancement
- Les Paramètres faisaient 640 × 480 quelle que soit la fenêtre et en sortaient dans la plus petite : la boîte est bornée à la fenêtre, et tout l'onglet défile d'un bloc. Les libellés longs reviennent à la ligne
- Les pastilles de réaction, le voile de survol et le surlignage d'un message étaient écrits en dur pour le thème sombre : ils suivent maintenant la palette
- **Entrée envoyait le message au lieu d'aller à la ligne** après un aller-retour par un bouton d'action — joindre une image, notamment. egui active un bouton qui a le focus sur Entrée comme sur Espace : il suffisait qu'un clic ait laissé le focus sur « Envoyer » pour que la touche déclenche l'envoi, alors qu'Entrée insère une nouvelle ligne dans cette interface (l'envoi clavier étant Cmd/Ctrl+Entrée). Le bouton ignore désormais Entrée seule, Espace garde son rôle, et le focus revient au composeur dès qu'une pièce jointe s'ajoute — par le sélecteur comme par glisser-déposer
- **Sélecteur d'emojis mal proportionné** : sa taille annoncée (310 × 340) et sa grille (8 colonnes de 36, 7 rangées visibles, soit 309 × 306) étaient écrites en dur chacune de son côté et avaient divergé — 34 points de hauteur réservés pour rien sous la dernière rangée, et aucune garantie que huit colonnes tiennent dans la largeur annoncée. La taille se déduit maintenant de la grille, colonnes, rangées, case et écart compris
- **Arrêt brutal à l'ouverture d'un sélecteur de fichiers** (joindre un fichier, exporter, changer d'image de profil) : les boîtes de dialogue natives bloquantes démarrent une boucle d'événements imbriquée, dans laquelle winit se retrouve à traiter un événement alors qu'il en traite déjà un — et panique. L'application se fermait sans un mot, de façon intermittente selon les événements en vol. Les sélecteurs sont désormais asynchrones, le thread de rendu ne bloque plus
- **Carrés vides à la place des caractères non latins** : les polices par défaut ne couvraient ni la coche `✓`, ni les flèches, ni surtout le moindre alphabet non latin — un message collé en chinois, en japonais ou en coréen était illisible d'un bout à l'autre. Une chaîne de polices remplace le choix unique : **Noto Sans** (texte), **Noto Sans Symbols 2** (symboles), **Inter** (flèches, déjà embarquée pour les noms d'auteur) puis **GNU Unifont** en dernier recours, qui couvre tout le plan multilingue de base. Chaque police n'est consultée que pour ce que les précédentes ne savent pas dessiner : le rendu tramé d'Unifont ne sert donc que là où le choix est entre « moche » et « rien ». Couverture du plan de base : 4 340 → 57 496 caractères
- **Images BMP en vignette cassée** : l'extension était traitée comme une image sans que le décodeur correspondant soit compilé
- **Messages perdus en silence entre deux pairs** : chaque annonce de découverte part deux fois (multicast et broadcast) et revient sous deux adresses source, si bien que l'adresse retenue pour un pair basculait toutes les trois secondes. Le pool rouvrait une connexion à chaque bascule, le pair d'en face refusait cette session en double *après* le handshake — l'émetteur croyait donc son canal établi — et les messages écrits entre-temps disparaissaient sans la moindre erreur, jusqu'à six minutes durant. Mesuré à 69 % de pertes entre deux instances locales, aussi bien en privé qu'en salon ou en diffusion. L'adresse d'un pair est désormais stable tant qu'il donne signe de vie, et une session entrante est remplacée par la plus récente au lieu d'être refusée
- **Envoi de salon vers une adresse fantôme** : la branche « groupe » était la seule à ne pas écarter les pairs restaurés hors ligne (`0.0.0.0:0`)
- **Accusé de lecture au retour du focus** : un message reçu pendant que la fenêtre était en arrière-plan n'était acquitté qu'après avoir quitté la conversation et y être revenu
- **Accusé de réception avant persistance** : le destinataire acquittait dès la mise en file d'écriture ; un arrêt avant commit laissait l'expéditeur croire son message livré alors qu'il avait disparu. L'accusé suit désormais le commit
- **File d'envoi vidée trop tôt** : un message quittait la file durable dès son admission dans le canal réseau — ni écriture socket, ni réception garanties. Un arrêt au mauvais moment le privait de toute réémission
- **Erreurs SQLite invisibles** : disque plein ou base en lecture seule ne produisaient qu'une ligne de log, et la fermeture annonçait un succès. L'échec est maintenant remonté
- **Pagination définitivement bloquée** après débordement de la fenêtre mémoire : le curseur perdu se confondait avec « tout l'historique est chargé », au moment précis où il restait le plus à charger
- **Seuil d'acceptation des médias abaissé de 1 Gio à 50 Mo** : le pire cas écrit sans accord explicite passe de plusieurs Gio à environ 200 Mo
- **Traçage par média distant** : l'URL d'un GIF venue d'un pair déclenchait une requête HTTP à l'affichage, sans clic — révélant l'adresse IP du destinataire et l'instant de sa lecture. Le chargement est restreint au CDN Klipy
- **Schémas d'URL non filtrés** dans les liens Markdown : `file://` et `smb://` (fuite d'empreinte NTLM sous Windows) restent désormais du texte brut
- **Débordement d'entier** sur la péremption des pairs : une horloge corrigée en arrière déclarait tous les pairs perdus d'un coup (et tuait la tâche de découverte en build debug)
- **Fenêtre de lisibilité sur `identity.key`** : le fichier était créé selon l'umask puis resserré, et une clé existante n'était jamais revérifiée
- **Passphrase de salon** dérivée par un hachage unique sans sel : la dérivation est désormais itérée, ce qui coûte une dérivation complète par tentative à un attaquant
- **Effacement d'une conversation** laissant réactions et accusés orphelins jusqu'au redémarrage
- **Un thread OS par pièce jointe** : remplacé par un pool borné, la préparation étant limitée par le disque
- **Plafond du cache média** appliqué au seul démarrage : réappliqué toutes les 15 minutes
- **Erreurs de parcours ignorées** à l'archivage d'un dossier, produisant un ZIP silencieusement incomplet
- **Export annoncé avant écriture** : le succès s'affichait avant que le fichier ne soit écrit
- **Accusé de lecture marqué envoyé avant émission** : une file d'envoi pleine le condamnait à ne jamais partir
- **Découverte non bornée** : plafond du nombre de pairs suivis
- **Ports d'instance** : un `ABCOM_INSTANCE` élevé faisait déborder le calcul
- **Lanceur Linux cassé** : `%h` n'est pas développé dans un fichier `.desktop`, le raccourci ne lançait rien
- **Bouton de mise en forme** jamais implémenté, retiré de la barre de saisie
- Un avatar ou un événement de groupe volumineux pouvait dépasser la taille logique maximale et faire couper la connexion par le destinataire : la vérification est maintenant générique à tout paquet, à la source
- Les connexions vers des pairs disparus n'étaient jamais libérées : balayage périodique et libération immédiate quand la découverte déclare un pair expiré
- Chaque ouverture de conversation réémettait un accusé de lecture pour toute la fenêtre de messages (jusqu'à 2 000 × N membres) : seul le delta est envoyé, et le mémo d'un pair est réinitialisé à sa déconnexion
- Le texte collé trop long était écrit dans `/tmp` (lisible par les autres comptes de la machine) et jamais nettoyé : il va dans `<données>/scratch/` en 0600, purgé après 24 h
- `identity.key` n'était protégé que sous Unix : l'ACL Windows est désormais restreinte au propriétaire
- Les sauvegardes `*.json.bak` de la migration JSON → SQLite restaient indéfiniment : purgées après 30 jours
- Le fichier `.env` injectait n'importe quelle variable dans l'environnement : seules les trois clés attendues sont lues, guillemets gérés, et l'environnement existant a la priorité

### Performance
- **TCP_NODELAY** sur les sockets de chat : notre trafic est fait de petits paquets (messages, accusés, frappe) que l'algorithme de Nagle retenait jusqu'à 40 ms chacun, sur un réseau local où la latence réelle est inférieure à la milliseconde
- **Index SQLite `(to_user, id)`** : toutes les requêtes de conversation parcouraient la table entière ; ajout aussi des pragmas `busy_timeout`, `cache_size`, `mmap_size`, `temp_store` et d'un `PRAGMA optimize` à la fermeture
- **`PowerPreference::LowPower`** : le défaut d'egui réveillait le GPU dédié d'un portable pour peindre une interface 2D
- **`reduce_texture_memory`** : la copie CPU des images est libérée après téléversement en GPU
- **egui/eframe 0.36** : la logique (événements réseau, tray, tâches périodiques) est séparée du rendu, et tourne désormais aussi quand la fenêtre est repliée
- **Emojis décodés à la demande** au lieu du démarrage : empreinte physique au repos 91,7 → 57,6 Mo, et lancement plus rapide
- **Renderer wgpu (Metal natif sur macOS) à la place d'OpenGL** : contexte GPU ramené de 29,6 à 6,2 Mo, RSS de 155,8 à 146,0 Mo, pic d'empreinte de 132,4 à 110,8 Mo (mesures A/B au repos). `glow` n'est plus lié du tout
- **mimalloc en allocateur global**, avec restitution explicite des pages au système lors du repli dans la barre de menus : le RSS descend enfin quand l'application ne fait plus que veiller le réseau (138,9 Mo contre 146,0 Mo)
- Les positions du curseur du composeur étaient recalculées à chaque frame — deux fois quand la barre de défilement apparaît — en itérant toute la saisie : elles sont désormais mémoïsées par (texte, largeur, densité de pixels)
- Le nombre de non-lus re-parcourait tout l'historique en mémoire pour chaque conversation à chaque rafraîchissement de la barre latérale : un seul parcours par changement de contenu suffit maintenant
- Une rafale de messages (import, salon actif, retour en ligne) provoquait un commit SQLite par message : les insertions en attente sont regroupées dans une seule transaction

### Sécurité
- Les images reçues sont **refusées sur leurs dimensions avant d'être décodées** : un pair pouvait faire allouer jusqu'à 512 Mo avec un fichier de quelques kilo-octets
- Le handshake Noise porte un **prologue** liant la session à la version de protocole : une version incompatible échoue avant l'établissement de la session
- Les boutons peints (croix, icônes d'action, coches d'accusé) annoncent un **libellé accessible** : ils étaient muets pour un lecteur d'écran

### Modifié
- `chat_panel.rs` (1 589 lignes) et `input_bar.rs` (1 130) découpés en sous-modules ; `klipy` passe dans `services/`, `notify`/`autostart`/`tray` dans `platform/`
- Trois tests peignent désormais toute l'interface sans fenêtre (panneaux, modales, pickers) : les régressions de structure sont attrapées en CI
- **Licence clarifiée** : `Cargo.toml` déclarait `MIT` alors que `LICENSE` et l'application affichent la GNU AGPL v3. Ce n'était pas une double licence mais une incohérence — le projet est sous **AGPL-3.0**
- Dépendances mises à jour : `dirs` 6, `socket2` 0.6, `ehttp` 0.7, `rfd` 0.17, `rodio` 0.22, `resvg` 0.48, `objc2` 0.6 / `objc2-*` 0.3, plus toutes les montées compatibles semver
- Les accusés de livraison et de lecture sont **persistés** : les coches et le détail « … » survivent au redémarrage au lieu de repartir de zéro
- Fermeture plus propre : après le flush SQLite, les tâches réseau disposent d'un délai borné de 2 s pour terminer leurs écritures en cours au lieu d'être abandonnées

---

## [1.0.0-beta.1] — 2026-08-07

> Première bêta publiée du projet. Tout le développement listé ci-dessous (et
> dans la phase alpha plus bas) faisait partie du travail interne sur `dev`,
> jamais publié ni tagué individuellement — voir README.

### Ajouté
- Raccourcis clavier usuels dans la zone de saisie : Entrée/Maj+Entrée insèrent une nouvelle ligne, Cmd/Ctrl+Entrée envoie le message, Option/Ctrl+⌫ et Option/Ctrl+Suppr suppriment un mot, Cmd+⌫ efface jusqu'au début de ligne, Option/Ctrl+←/→ et Cmd+←/→ déplacent le curseur par mot ou en bout de ligne, Cmd/Ctrl+C/X copient et coupent la sélection — documentés dans `docs/05-fonctionnalites.md`
- Sélecteur de contenu Klipy : GIF animés, mèmes statiques et stickers en 3 onglets indépendants (GIF par défaut)
- Recherche Klipy avec debounce 300 ms, scroll infini et pagination par onglet
- Affichage des GIF animés directement dans le fil de conversation (360×300 px max, ratio préservé)
- Transport GIF par URL uniquement — chaque pair charge le contenu depuis le CDN Klipy
- Attribution « Powered by KLIPY » intégrée dans le pied du sélecteur (dark/light)
- Crédits restructurés : sections Abcom, Klipy, OpenEmoji et Inter avec détails complets
- Règles de workflow Git (`git.md`) pour l'équipe et les agents IA
- Fichier `AVANCEMENT.md` pour le suivi des features sur `dev`
- Script `scripts/run-multi.sh` pour tester la connexion P2P en local
- Transfert de fichiers avec demande d'acceptation du destinataire
- Accusés de réception (ACK) et indicateurs de lecture (✓✓)
- Picker d'emojis avec recherche par shortcode
- Rendu Markdown dans les messages (gras, italique, code, liens)
- Indicateur de frappe en temps réel dans la barre de saisie
- Sélection de texte par clic-glisser dans le compositeur
- Support pièces jointes (fichiers et dossiers)
- Modale de paramètres (thème, langue, notifications)
- Support multilingue FR/EN
- Suite de tests unitaires couvrant tous les modules
- Groupes (Phase 10) : messagerie de salon réservée aux membres, gestion des membres (ajout, exclusion, départ avec succession du propriétaire, suppression), compteurs non-lus et sourdine par salon, modal de gestion — voir `docs/05-fonctionnalites.md`

### Corrigé
- Crash de la zone de saisie quand une frappe et une sélection tombaient dans la même frame (positions de caractères périmées lues par le rendu de la sélection)
- Deux messages pouvaient afficher leur surbrillance de survol en même temps dans la bande de chevauchement de leurs rectangles
- Tremblement du fil pendant le chargement de l'historique vers le haut : l'offset est maintenant compensé dans la même frame (`request_discard`)
- Icône générique dans le Dock à la réouverture de la fenêtre depuis la barre de menus (le retour en politique `Regular` réinitialise l'icône — elle est ré-appliquée)
- Curseur de saisie figé entre deux repaints : clignotement régulier quand le champ a le focus et la fenêtre est au premier plan
- Crash de l'application quand le curseur de saisie se trouvait juste avant un `:` (slice inversée dans la détection de shortcode, déclenchée notamment par Maj+Entrée devant un shortcode)
- Gel de l'application à la création d'un groupe (deadlock sur le verrou d'état dans le modal)
- Messages de groupe diffusés à tous les pairs du réseau au lieu des seuls membres
- Fil de salon vide : les messages des autres membres n'apparaissaient jamais
- Boucle infinie CPU causée par `has_unread` en arrière-plan
- Son de notification bloquant le thread UI (`sleep_until_end` → thread dédié)
- Crash au démarrage lors de la détection réseau sans pairs
- Rendu des emojis/glyphes non supportés dans certains terminaux

### Refactorisé
- Architecture atomique : `app.rs`, `ui.rs`, `message.rs`, `network.rs` découpés en sous-modules

---

## Phase alpha — avril 2026 (non publiée)

> Prototype initial, première version fonctionnelle mais rudimentaire — chat
> P2P local sur LAN. Jamais taguée individuellement : c'est le point de départ
> de la phase alpha qui a mené à `1.0.0-beta.1`.

### Ajouté
- Chat en réseau local : découverte UDP broadcast, une connexion TCP par paquet
- Découverte automatique des pairs par subnet
- Persistance des messages en JSON local (réécriture complète du fichier)
- Interface graphique native egui
