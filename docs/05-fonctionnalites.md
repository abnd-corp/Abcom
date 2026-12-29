# 05 — Fonctionnalités en détail

[English](en/05-features.md) · **Français** · [Documentation](README.fr.md)

Ce document décrit le comportement attendu de l'application, fonctionnalité par fonctionnalité. C'est la référence à consulter avant de modifier une règle métier.

## Conversations

Trois types de fils, distingués par le champ `to_user` du message :

| `to_user` | Fil | Qui reçoit |
|---|---|---|
| `None` | « Tous » | Tous les pairs en ligne (broadcast) |
| `Some("bob")` | Privé | Le seul destinataire |
| `Some("#<id>")` | Salon | Les membres en ligne du groupe, personne d'autre |

Le préfixe `#` est réservé aux salons (les pseudos ne peuvent pas en contenir). Cette convention fait que stockage, pagination, réactions, réponses et Markdown fonctionnent à l'identique pour les trois cas — seul le filtrage par conversation les distingue.

Dans les fils multi-participants (« Tous » et salons), chaque auteur a une couleur stable. Le fil regroupe les messages consécutifs d'un même auteur et insère des séparateurs de jour. Les messages sont horodatés en heure locale.

## Rédaction et affichage des messages

- **Markdown** : gras, italique, barré, code inline et bloc, citations, listes, tableaux GFM, liens. Seuls les liens `http` et `https` sont rendus cliquables : le contenu d'un message vient du réseau et finit dans le gestionnaire de liens du système.
- **Emojis** : picker par catégories, recherche, saisie par `:shortcode:` avec menu de suggestions ; un message composé uniquement d'emojis est affiché en grand. Jeu de 323 emojis embarqué dans le binaire.
- **Réactions** : barre au survol d'un message ; les réactions des autres s'agrègent sous le message et se togglent au clic.
- **Réponses** : répondre cite le message d'origine (auteur + extrait), cliquable pour y remonter.
- **Frappe** : « écrit… » apparaît dans la barre de saisie (rangée des boutons) pendant que l'interlocuteur tape, seulement dans la conversation où il écrit ; en salon, l'indicateur n'est envoyé qu'aux membres.
- **Sélection** : le texte du fil se sélectionne au clic-glisser.

### Raccourcis clavier de la zone de saisie

La combinaison d'envoi se choisit dans Paramètres → Général → Envoi des messages : `Entrée` (par défaut), `Cmd+Entrée` (macOS) / `Ctrl+Entrée`, ou `Maj+Entrée`. Les autres combinaisons avec Entrée vont à la ligne. Le tableau décrit le réglage par défaut.

| Raccourci | Action |
|---|---|
| `Entrée` | Envoyer le message (par défaut) |
| `Maj+Entrée` | Nouvelle ligne |
| `Entrée` (menu de shortcodes ouvert) | Insérer l'emoji sélectionné |
| `Tab` | Compléter le shortcode avec la première suggestion |
| `↑` / `↓` (menu de shortcodes ouvert) | Naviguer dans les suggestions |
| `Option+⌫` (macOS) / `Ctrl+⌫` | Supprimer le mot précédent |
| `Option+Suppr` (macOS) / `Ctrl+Suppr` | Supprimer le mot suivant |
| `Cmd+⌫` (macOS) | Supprimer jusqu'au début de la ligne |
| `Option+←/→` (macOS) / `Ctrl+←/→` | Se déplacer de mot en mot |
| `Cmd+←/→` (macOS), `Début`/`Fin` | Aller au début / à la fin de la ligne |
| `Cmd/Ctrl+A` | Tout sélectionner |
| `Cmd/Ctrl+C`, `X`, `V` | Copier, couper, coller |
| `Maj+flèches/clic` | Étendre la sélection |

## Accusés de réception (conversations privées uniquement)

- ✓ : message envoyé.
- ✓✓ gris : livré — le destinataire renvoie un `Ack` automatique, **une fois le message commité en base** et pas avant. Un accusé dit « je l'ai » : l'émettre dès la mise en file d'écriture aurait laissé l'expéditeur croire son message livré alors qu'un arrêt avant commit l'aurait fait disparaître. Si l'écriture échoue, aucun accusé ne part et l'expéditeur réémet.
- ✓✓ bleu : lu — le `ReadReceipt` n'est envoyé que lorsque le destinataire a la conversation ouverte **et** la fenêtre au premier plan (lecture réelle, pas simple réception). Le rattrapage est déclenché à l'ouverture d'une conversation **et au retour du focus** : un message arrivé pendant que la fenêtre était en arrière-plan est acquitté dès qu'on clique dessus, sans avoir à quitter la conversation et y revenir.
- Sans `Ack`, le message est retransmis avec un backoff exponentiel (1 s, 2 s, 4 s… plafonné à 32 s). Un message mis de côté pour un destinataire hors ligne reste dans une **file durable** jusqu'à son accusé : l'admission dans le canal réseau ne garantit ni l'écriture sur la socket ni la réception, et le retirer à ce moment le privait de toute réémission après un arrêt brutal.

Les salons et le fil « Tous » n'ont ni accusés ni retransmission : un reçu par destinataire n'a pas de sémantique claire à N participants (choix assumé, voir [09](09-limites-et-pistes.md)).

## Groupes (salons)

Abcom étant sans serveur, il n'existe pas de « vérité centrale » d'un groupe : chaque pair stocke sa copie (table `groups`) et la cohérence vient d'événements de synchronisation chiffrés comme le reste du trafic.

### Modèle

Un groupe ([message/group.rs](../src/message/group.rs)) : un identifiant immuable, un nom affiché (non vide, au plus 50 octets, caractères alphanumériques Unicode plus `-` et `_`, doublons comparés sans tenir compte de la casse ASCII), un propriétaire, la liste des membres dans l'ordre d'arrivée, une date de création.

### Rôles

| Capacité | Propriétaire | Membre |
|---|---|---|
| Envoyer / recevoir | ✔ | ✔ |
| Ajouter un membre (pair connu) | ✔ | ✘ |
| Exclure un membre | ✔ (sauf lui-même) | ✘ |
| Quitter le groupe | ✔ (avec succession) | ✔ |
| Supprimer le groupe | ✔ | ✘ |

Ces règles sont vérifiées chez l'initiateur et à la réception selon l'auteur authentifié de la session et le propriétaire connu localement. Les événements n'ont pas de signature transférable hors de cette session.

### Synchronisation

Cinq événements (`Create`, `AddMember`, `RemoveMember`, `Rename`, `Delete`) circulent **uniquement vers les membres** du groupe. `Create` sert aussi de resynchronisation complète : c'est un upsert, l'état du propriétaire fait foi. Cas notables :

- ajout d'un membre : les anciens membres reçoivent `AddMember`, le nouveau reçoit un `Create` complet (il ne connaissait pas le salon) ;
- exclusion : `RemoveMember` part vers tous les membres, **exclu compris** (adresses relevées avant le retrait) ;
- **rattrapage des absents** : les événements ne sont pas rejoués ; à chaque réapparition d'un pair sur le réseau, le propriétaire lui renvoie un `Create` complet de chaque groupe le concernant ;
- côté récepteur, un `Create` où je ne figure pas est ignoré ; un message d'un salon inconnu ou quitté est ignoré (ni stocké, ni notifié) — protection contre les émetteurs retardataires comme contre une clé forgée.

### Succession et historique

- **Succession** : si le propriétaire part, le premier membre restant dans l'ordre d'arrivée hérite du groupe. Règle déterministe, appliquée à l'identique par chaque réplique, sans négociation réseau. Plus personne → le groupe disparaît.
- **« Quitter, c'est partir »** : celui qui quitte (ou est exclu) perd le salon **et son historique local** (mémoire, base, compteur de lecture) — d'où une confirmation en deux temps qui l'annonce. Chez les membres restants, rien ne change : les messages de l'ex-membre restent affichés et attribués. Réécrire le passé chez les autres serait à la fois trompeur et inapplicable en pair-à-pair.
- **Suppression** par le propriétaire : chaque membre purge salon et historique.
- Un membre hors ligne au moment d'un envoi **ne recevra pas ce message** (pas de file de réémission ; les mutations de membres, elles, sont rattrapées par le propriétaire).
- Le renommage existe dans le protocole mais n'a pas encore de bouton dans l'UI. Il ne coûte plus rien depuis que les salons portent un identifiant immuable : le nom n'est qu'un libellé, l'historique et les hashs ne bougent pas.

### UI

Création par le `+` de la barre latérale (validation du nom en direct, cases à cocher des membres avec présence). Gestion par le menu Actions du salon : membres avec couronne 👑 et présence, exclusion, ajout, « Quitter » et « Supprimer » confirmés en deux temps. La barre latérale montre le nombre de membres et le badge non-lus par salon ; une sourdine par salon coupe ses notifications.

## Fichiers et médias

- **Envoi** : fichier ou dossier (compressé en ZIP à la volée, [archive.rs](../src/archive.rs)), vers un pair ou les membres d'un salon. Streaming par tranches de 60 Ko, jusqu'à 2 Gio par transfert.
- **Acceptation** : au-delà de 50 Mo, le destinataire reçoit une proposition qu'il accepte ou refuse (sans réponse sous 120 s, le transfert est abandonné) ; en deçà, la réception est automatique — le seuil borne ce qu'un pair peut écrire sur le disque sans accord explicite. Progression affichée des deux côtés. Le fichier reçu est rangé par l'application dans son dossier `media/` ; depuis la visionneuse, le bouton « ⬇ Télécharger » en dépose une copie dans le dossier Téléchargements du système.
- **Images** : vignette dans le fil (360×300 max, ratio préservé), visionneuse plein écran au clic.
- **GIF, mèmes, stickers** : sélecteur Klipy à trois onglets (recherche avec anti-rebond de 300 ms, scroll infini). Le GIF est transmis **par URL** : chaque pair le charge depuis le CDN Klipy. Les releases intègrent la clé Klipy ; un build depuis les sources lit `ABCOM_KLIPY_API_KEY`, et sans clé, le bouton GIF affiche une notification au lieu du sélecteur. Attribution « Powered by KLIPY » dans le pied du sélecteur, crédits détaillés dans Paramètres.

## Nom affiché

Chacun peut choisir son nom affiché dans Paramètres → Profil ; par défaut, c'est son nom de session (celui du compte de l'ordinateur), qui reste l'identité et ne change pas. Le fil et l'en-tête de la conversation n'affichent que le nom choisi. Dès que les deux diffèrent, le nom de session s'affiche en petit et discret sous le nom dans la liste des conversations, et à côté dans la liste des participants et les notifications. Un clic sur la photo ou le nom d'un auteur, ou sur le titre d'une conversation privée, ouvre sa fiche : photo, nom choisi, nom de session, alias qu'on lui a donné et présence. L'indicateur « en train d'écrire » utilise les noms choisis. Prendre le nom d'un collègue ne suffit donc pas à se faire passer pour lui, d'autant que changer de nom de session est difficile, voire impossible en entreprise. Le nom (1 à 32 caractères, une seule ligne) est annoncé aux pairs à leur découverte et à chaque changement, et conservé au redémarrage ; un alias local donné à un pair reste prioritaire chez soi.

## Avatars et alias

Chaque utilisateur peut choisir un avatar (PNG/JPEG ; l'import SVG existe derrière la feature Cargo `avatar-svg`, désactivée par défaut car elle embarque resvg). L'avatar est normalisé en 256×256 et annoncé aux pairs à la découverte. On peut donner un alias local à un pair (« Alice compta »), stocké en base et jamais transmis.

## Notifications et présence

Tout se règle dans Paramètres → Notifications ; chaque signal est actif par défaut.

- Fenêtre active : toast interne, et un son si le message arrive dans une autre conversation que celle ouverte (thread audio unique, lancé au premier bip).
- Fenêtre derrière une autre application, réduite ou repliée dans le tray : **notification système native** au nom d'Abcom (macOS, Windows, Linux/D-Bus), avec aperçu du message (`Alice` / `début du message…`, défaut) ou discrète (`Nouveau message`), et le son d'Abcom. Les notifications du système restent silencieuses : un seul son, celui qu'on règle.
- Fenêtre au second plan ou réduite : la fenêtre **attire l'attention**, clignotement dans la barre des tâches (Windows, Linux) ou rebond de l'icône dans le Dock (macOS).
- **Pastille** du nombre de non-lus sur l'icône de l'application : Dock (macOS), surimpression rouge sur le bouton de la barre des tâches (Windows), compteur des lanceurs compatibles (KDE Plasma, Ubuntu Dock, Dash to Dock), et pastille du tray. Compteurs par conversation dans la barre latérale, remis à zéro à l'ouverture.
- Sourdine par conversation (privée, salon ou « Tous ») par clic droit, conservée au redémarrage : ni son, ni notification, ni clignotement.
- Un clic sur une notification système ramène la fenêtre sur sa conversation, comme Discord ou WhatsApp.
- « Envoyer une notification d'essai » vérifie que le système autorise les notifications d'Abcom. Sous macOS, l'autorisation est demandée au premier lancement ; refusée, macOS ne la redemande plus jamais : l'onglet Notifications le signale alors, avec un bouton qui ouvre Réglages Système → Notifications → Abcom et n'existe que pour l'app empaquetée (`Abcom.app`) : `make run2` lance donc de vrais bundles.
- Pastilles lisibles à toutes les échelles : dans la barre latérale, une pilule à la taille du texte, à côté de l'épingle (visible si la conversation est épinglée ou survolée) ; dans le tray, un disque rouge d'environ 40 % de l'icône, avec sous macOS une icône colorée tant qu'il reste des non-lus (une icône « template » ne peut pas être rouge).

## Mode résident

- La croix et Cmd/Ctrl-W **cachent** la fenêtre au lieu de quitter ; sur macOS l'icône disparaît aussi du Dock (politique Accessory). On quitte par le menu du tray.
- Menu du tray : « Ouvrir Abcom », « Quitter ». Sous Windows le clic gauche ouvre directement la fenêtre.
- **Autostart** à l'ouverture de session : activé par défaut au premier lancement d'un build release (jamais en debug), interrupteur dans Paramètres → Général. Implémentation par plateforme : Launch Agent (macOS), clé de registre Run (Windows), `.desktop` (Linux). L'entrée lance `abcom --minimized` : l'application démarre directement dans le tray, sans fenêtre ni icône dans le Dock. Sans tray, la fenêtre s'affiche. Seule l'instance principale gère cette entrée ; une instance secondaire (`ABCOM_INSTANCE`) n'y touche jamais.
- Sous Linux sans tray disponible, la croix quitte normalement.
- Sous Linux, hors Flatpak et sans paquet qui la fournit, l'application installe son entrée de menu `abcom.desktop` et son icône dans `~/.local/share` : sous Wayland, c'est ce qui permet à GNOME et KDE d'afficher son logo dans la barre de titre et la liste des fenêtres.

## Mise à jour automatique

L'instance principale d'une release cherche une nouvelle version sur les releases GitHub deux minutes après le démarrage, puis toutes les six heures environ. Elle la télécharge, vérifie sa signature minisign et essaie le nouveau binaire (`--version`) avant de l'installer **au même emplacement, sans droits administrateur** : l'installation actuelle devient une copie de secours cachée (`.abcom.exe.old`, `.Abcom.app.old`…), la nouvelle prend sa place. Raccourcis, démarrage automatique et Dock restent valides, et le prochain lancement ouvre déjà la nouvelle version.

Quand une version attend, un bouton discret « Redémarrer pour mettre à jour » apparaît à droite de l'en-tête de la conversation, et la même entrée en tête du menu du tray (l'application vit souvent réduite). Ni fenêtre, ni notification système, ni son. Ce bouton, comme « Redémarrer maintenant » dans Paramètres → Général → Mises à jour, ferme l'application : l'ancienne version, restée en copie de secours, attend la libération des ports, lance la nouvelle et la surveille. Si elle s'arrête en échec, ou rate deux démarrages, l'ancienne version et la base de données d'avant la mise à jour sont restaurées, et cette version est écartée jusqu'à la suivante. Au bout de dix secondes de fonctionnement, la mise à jour est confirmée, la copie de secours supprimée, et un message rappelle la nouvelle version ; après un retour arrière, un message l'explique.

Flatpak, Nix, une app lancée depuis l'image disque et un dossier non modifiable affichent la marche à suivre au lieu de s'installer. Sous Windows, la version affichée par Paramètres → Applications et WinGet suit la mise à jour ; le cask Homebrew déclare `auto_updates`.

## Paramètres

Langue FR/EN (choix de session, retour au français au démarrage), combinaison d'envoi des messages, notifications (onglet dédié), autostart, profil (pseudo, avatar, empreinte de clé, état de la passphrase de salon), stockage, apparence (ci-dessous), crédits et licences. La fenêtre garde la taille de la fenêtre de l'application au plus : trop petite, elle défile.

### Apparence

Quatre sous-onglets.

- **Thèmes** : mode clair, sombre ou système (par défaut, conservé d'un lancement à l'autre ; sous Linux, le clair/sombre du bureau est lu via le portail XDG puis les réglages KDE, XFCE ou GTK, et suivi en direct, barre de titre comprise), galerie de dix thèmes (Classique, Salon, Givre, Nocturne, Sable, Ardoise, Guimauve, Encre, Forêt, Lisible), thèmes personnels. Classique est l'apparence d'origine, au bit près.
- **Texte** : une **taille générale** (80 à 160 %) qui agrandit tout d'un coup, puis des réglages **séparés** pour l'interface et pour les conversations (corps des messages, saisie, noms d'auteur, heures, code), avec en plus l'interligne et l'espacement des lettres des conversations. Le facteur combiné est borné entre 0,7 et 2. **Les emojis ne suivent jamais ces réglages.**
- **Couleurs** : fond, surfaces, texte et accent, plus une section Avancé (vingt et un rôles). Toucher une couleur d'un thème intégré en crée une copie « (perso) » : un thème intégré n'est jamais modifié. Chaque couleur se saisit en code `#RRGGBB` ou `#RGB`. Le contraste texte/fond est affiché en direct, avec un avertissement sous 4,5:1 qui prévient sans bloquer. On édite la variante du mode affiché.
- **Polices** : une liste pour l'interface et une pour les conversations, chaque nom écrit dans sa propre police : Noto Sans, Inter, Atkinson Hyperlegible, Lexend, OpenDyslexic, Literata, Nunito, JetBrains Mono. On peut aussi **importer un fichier** (`.ttf`, `.otf`, `.ttc`, `.woff`, `.woff2`, 30 Mo au plus). Un fichier illisible, sans lettres latines, bitmap ou en couleur, ou dont la version décompressée dépasserait 60 Mo, est refusé avec la raison. Importer deux fois le même contenu sélectionne la police déjà importée.


Les coupes **italique et gras italique** sont embarquées lorsqu'elles existent ; Lexend utilise une inclinaison simulée, signalée dans les réglages. Les messages reconnaissent aussi `***gras italique***`. Pour une police personnelle, ouvrir **Variantes** sous son nom dans Apparence → Polices, puis associer les fichiers gras, italique et gras italique de la même famille. La famille et le style du fichier sont vérifiés ; une association refusée conserve les anciens fichiers. Les variantes sont copiées dans les données et conservées après redémarrage. Un seul fichier reste suffisant : sans coupe grasse, Inter sert de repli ; sans italique, le texte est incliné. Les collections TTC utilisent leur première face ; les axes variables ne sont pas réglables. Une variante absente ou illisible au démarrage provoque le repli de la famille avec un avis.

Le **catalogue en ligne** est décrit dans [03 — Réseau et sécurité](03-reseau-et-securite.md). Les préférences tiennent dans la clé `appearance` ; les thèmes personnels dans `themes/`, les polices importées dans `fonts/` du dossier des données. Une police absente ou illisible au démarrage retombe sur celle du thème, avec un avis. Si le dossier des données est en lecture seule, l'apparence s'applique pour la session et l'application le dit une fois.
