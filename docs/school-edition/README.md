# Horizon Club : édition collège d'Horizon

Plan approuvé le 22 novembre 2026. Ce dossier porte les documents de travail du fork :

- [audit.md](audit.md) : ce que l'audit du dépôt d'origine a établi, avec les emplacements dans le code ;
- [launcher-trim-map.md](launcher-trim-map.md) : la carte d'élagage du launcher (modules à supprimer, références à reprendre, ordre conseillé).

## Le but

Un fork fermé d'Horizon (Minecraft Java 26.3 en Rust) pour un club de collège sur des PC peu puissants : hors ligne (aucun compte Microsoft ou Mojang), sans boutique ni télémétrie, prêt à l'emploi, installé une seule fois sur le partage du serveur de fichiers et mis à jour centralement.

Décisions prises avec le responsable du club :

- onglets gardés dans le launcher : Console (journal du jeu), Mondes, Multijoueur (rejoindre), et la page Serveurs (héberger) ;
- chaque PC peut héberger un serveur : des élèves jouent ensemble sur le leur ;
- le nom du joueur vient du compte Windows ;
- le serveur principal du club est un serveur vanilla ou Paper plus ancien que 26.3.

## Organisation du partage

```
\\SERVEUR\Horizon\                   élèves : lecture seule ; responsable : écriture
├─ HorizonClub.exe                   l'amorce : ce qu'on ouvre pour jouer, jamais copié ailleurs
├─ club.toml                         la configuration du club
├─ club-admin.json                   ce que dit l'administration : verrou, exclusions, noms imposés
├─ app\current.txt, app\<version>\   le launcher, versionné : une mise à jour = une ligne
├─ core\<build>\                     horizon-client.exe, horizon-server.exe, horizon-prepare.exe
│   └─ .local\horizon-client\26.3\   les fichiers du jeu : une seule copie pour le collège
├─ online\                           les serveurs en ligne créés par les élèves, et online\people\,
│                                    qui dit qui a ouvert son launcher ; online\orders\ et
│                                    online\answers\ : les ordres de l'administration et leurs réponses
└─ admin\
    ├─ HorizonClubAdmin.exe          l'administration du club (admin.md)
    ├─ club-admin.exe                les outils du responsable
    └─ keys\                         les clés de l'administration : le responsable seul les lit

%LOCALAPPDATA%\HorizonClub\          par poste et par session Windows
├─ launcher\                         réglages, journaux, copie locale du jeu, serveurs hébergés
│   (servers\<nom>\), amis (friends.json), serveurs invités (invited.json)
└─ game\                             mondes, options, servers.dat, captures, plantages
```

Un serveur hébergé depuis la page Serveurs vit donc **sur l'ordinateur de l'élève qui l'a créé**, dans `%LOCALAPPDATA%\HorizonClub\launcher\servers\<nom>\` : il n'est pas sur le partage, et il ne tourne que tant que son launcher est ouvert.

## La règle du jeu (la feature `managed`)

Le jeu est construit sans les extras d'Horizon (`--no-default-features`) et avec `managed`. Le launcher lui passe un fichier de règle par `--managed`. Sans règle, un build géré ne joue qu'en solo. Le format et les décisions sont documentés en tête de `crates/horizon-client/src/managed.rs` :

```text
lan:true                       # un monde peut être ouvert au LAN
server:mc-club.example.edu     # une adresse hors du réseau local que les joueurs peuvent rejoindre
                               # (`host` ou `host:port` : 25565 quand le port n'est pas écrit)
```

Ailleurs, la règle est le réseau local : le jeu ne se connecte qu'à une adresse privée (10/8, 172.16/12, 192.168/16, boucle, lien-local, et leurs équivalents IPv6), vérifiée sur l'adresse résolue. Les serveurs hébergés par les élèves depuis la page Serveurs sont annoncés dans `online\` et ne sont acceptés que sur une adresse du réseau local : une annonce y est écrite par n'importe quel élève, elle ne peut donc pas ouvrir Internet.

Sont aussi fermés dans un build géré : Realms, Mods et Amis au menu titre, Connexion directe et Ajouter un serveur, le navigateur de packs, tout appel aux services de Mojang, et la socket de contrôle pour agents du jeu d'un joueur (un serveur dédié garde celle que `horizon-server` utilise pour le piloter).

## Construire

Les quatre programmes. Sous Windows, posez d'abord **`RUSTFLAGS=-C target-feature=+crt-static`** : cela lie l'exécutable C dans le programme. Sans lui, le jeu demande `VCRUNTIME140.dll`, qu'un PC sans composant Visual C++ n'a pas, et il ne démarre pas. C'est le réglage des livraisons Windows d'Horizon, et celui du workflow du fork.

```sh
export RUSTFLAGS=-C target-feature=+crt-static
# le jeu, sans les extras d'Horizon et avec la règle, puis le serveur et l'outil de préparation
cargo build --profile fast -p horizon-game --bin horizon-client --no-default-features --features audio,controllers,managed
cargo build --profile fast -p horizon-prepare -p horizon-server
# le launcher
cargo build --release --manifest-path launcher/Cargo.toml
```

L'amorce porte le réglage dans son propre `.cargo/config.toml`, que cargo ne lit que lorsqu'on lance la compilation depuis son dossier :

```sh
cd launcher/bootstrap && cargo build --release
```

Les vérifications à passer après une modification :

```sh
cargo check -p horizon-game --no-default-features --features audio,controllers,managed
cargo test -p horizon-client-lib --lib managed::
cargo check --manifest-path launcher/Cargo.toml --all-targets
```

`--profile fast` lie vite et sert à essayer. Le profil `release` (que la CI d'Horizon utilise) est plus lent à construire et plus rapide à l'usage.

### Un cœur de jeu (`core\<build>\`)

Le dossier qu'un poste lit sur le partage : `horizon-client.exe`, `horizon-server.exe`, `horizon-prepare.exe`, `research-lock.json`, `LICENSE`, `LICENSES\`, `dxcompiler.dll` et ses trois fichiers de licence (`python tools/ci/fetch_dxc.py <dossier>` : DirectX 12 compile ses shaders avec sur les puces graphiques intégrées, celles des petits PC, où Horizon a mesuré 44 à 65 images par seconde), `exporters\` (les exportateurs Java compilés, facultatif : `horizon-prepare compile-exporters`, qui demande un kit de développement Java 25) et `.local\horizon-client\26.3\` (les fichiers du jeu, environ 650 Mo avec les sons). C'est ce que `cargo xtask package` assemble pour Horizon, moins `horizon-ctl` et la bibliothèque des mods, que l'édition ne livre pas.

Les fichiers du jeu viennent de l'installation Minecraft 26.3 du responsable. `horizon-prepare` importe le client, ses bibliothèques et ses ressources, ainsi que le fichier serveur, exécute les exportateurs et le générateur de données de Mojang, puis recopie les sons :

```sh
horizon-prepare --root <dépôt> --prepare --server-jar <server.jar de 26.3> --minecraft-dir <dossier .minecraft> \
  --output <core>\<build>\.local\horizon-client\26.3 --complete
horizon-prepare --check --root <core>\<build> --output <le même dossier>
```

Horizon ne télécharge jamais les fichiers de Mojang. Une installation du jeu lancée une fois avec le launcher officiel les a tous. Une installation incomplète (celle d'un autre launcher) demande `--libraries-dir` et `--assets-dir` : `club-admin prepare` les complète depuis Mojang, chaque fichier vérifié par l'empreinte que Mojang publie.

## Jalons

| Jalon | Contenu | État au 22/11/2026 |
|---|---|---|
| J0 | Fourche, branche `club`, outillage, audit consigné | en cours |
| J1 | Launcher « Club » : élagage, règle du club, nom Windows, lancement hors ligne, lecteurs réseau | à faire |
| J2 | Cœur de jeu géré : `managed.rs` et ses points d'insertion | écrit, en vérification |
| J3 | Exécutable de test dans `dist\HorizonClub\` | à faire |
| J4 | Déploiement : amorce, `club-admin publish`, raccourci, droits | à faire |
| J5 | Serveurs des élèves, test du serveur principal | à faire |
| J6 | CI du fork et procédure de fusion avec Horizon | à faire |

## Suivre Horizon

Le launcher, les workflows et les outils du club sont propres au fork. Horizon les change tous les jours ; une fusion de `upstream/main` ne doit donc toucher que le moteur :

```sh
git remote add upstream https://github.com/horizon-rust/horizon.git   # une fois
tools/school/merge-upstream.sh                                        # branche main d'upstream, ou passe une autre
```

Le script lance la fusion puis remet `launcher/`, `.github/`, `docs/school-edition/` et `tools/school/` exactement à l'état de la branche `club`. Il reste à résoudre à la main les conflits du moteur, attendus autour de la seule fonctionnalité `managed` (`managed.rs` et ses appels), puis à passer les trois vérifications de la page et à committer. La recette a été éprouvée sur un dépôt-jeton avec les quatre sortes de conflits qu'une fusion produit (fichier modifié des deux côtés, supprimé par le fork, ajouté par Horizon, conflit réel dans le moteur). Committer ou ranger tout avant de l'utiliser : ce qu'aucune branche ne suit est supprimé sous ces dossiers.

La CI du fork (`.github/workflows/club-core.yml`) construit le cœur de jeu Windows à chaque changement du moteur sur `club` : profil `release`, dossier `core\club-<numéro>-<commit>\` en artefact, gardé 14 jours. Le dossier porte aussi ce que le préparateur lit à côté de ses programmes quand le responsable prépare le jeu sur son ordinateur : `tools\`, `mods\horizon\src\test\java\` (les sources Java des exportateurs, qu'il compile contre Minecraft) et `crates\horizon-prepare\`, comme un dossier de release d'Horizon (`ARCHIVED` dans `xtask`). Sans elles, `club-admin prepare` ne peut rien faire d'un build qui vient d'être construit. La CI ne prépare pas les fichiers du jeu (ils viennent de Mojang, sur l'ordinateur du responsable). Le workflow `club release` (.github/workflows/club-release.yml) garde les mêmes étapes : changer les deux ensemble.

À surveiller côté Horizon : #18054 et la PR #18055 (jouer sans compte Microsoft), #17377 (mode portable), #13012 (le launcher quitte le dépôt moteur), #18916 (serveurs anciens par défaut).

## Déployer

Un geste suffit, et il ne demande aucune commande ; un second, sur chaque poste, règle le pare-feu à l'avance.

1. **Ouvrir l'installateur dans le dossier du club** (`HorizonClubSetup.exe`, dans la release, voir plus bas), et lui seul. C'est le seul fichier à télécharger, et il ne pose aucune question. Horizon Club s'installe une seule fois, sur le partage, jamais sur un poste d'élève.

   Il s'installe dans le dossier où il se trouve : le poser dans le dossier du partage et l'ouvrir là, depuis un poste qui ouvre ce dossier par le réseau (`\\SERVEUR\Horizon`, ou une lettre de lecteur). Ouvert par une lettre de lecteur (`Z:\`), il écrit tout par le chemin du partage lui-même (`\\SERVEUR\Horizon`) : c'est celui que tous les postes atteignent. Ouvert sur le serveur de fichiers par un chemin local (`D:\Horizon`), il écrit ce chemin, que les postes ne connaissent pas.

   Il fait tout, dans cet ordre :

   - **les programmes** : l'amorce à la racine, le launcher dans `app\<version>\` avec `current.txt`, `club-admin.exe` dans `admin\`, et depuis la 0.7.0 l'amorce une seconde fois dans `admin\` sous le nom `HorizonClubAdmin.exe` : l'administration du club ([admin.md](admin.md)). Les fichiers de la release posés à côté de lui servent tels quels (installation sans réseau) ; sinon il les télécharge de GitHub ; dans les deux cas chacun est vérifié par son empreinte. L'amorce et le programme de l'administration sont les fichiers de la release, octet pour octet : depuis la 0.7.1, aucune adresse n'est écrite dans un programme.
   - **`club.toml` modèle**, s'il n'y en a pas : rien n'y est à changer pour jouer. Puis `managed.txt`.
   - **le jeu**. La release porte un build (`core.zip`, que le workflow `club release` construit). L'installateur le déballe dans `core\<build>\`, prend ses fichiers sur Mojang et les prépare : une dizaine de minutes, selon le réseau. Rouvert dans un dossier qui tient déjà le jeu de cette release, il le garde et ne télécharge rien ; une release plus récente apporte le sien, et le club le joue. `core\release.txt` dit de quelle archive vient le build en place.
   - **rien sur les postes** : depuis la 0.7.1, Horizon Club ne pose ni copie ni raccourci sur les bureaux. `HorizonClub.exe` s'ouvre à la racine du dossier du club, `admin\HorizonClubAdmin.exe` dans `admin\`, et c'est de là seuls qu'ils trouvent le club.
   - **les droits**, quand le dossier est un partage et que la session peut les changer (`launcher/src/bin/club_admin/share.rs`) : les comptes connectés (`*S-1-5-11`) lisent le dossier et écrivent dans `online\`. Rien n'est retiré. Sinon, une ligne jaune donne les deux commandes `icacls` à lancer sur le serveur. Un dossier qui n'est pas un partage a une ligne jaune aussi : les autres postes ne le verront pas.
   - **les clés de l'administration**, depuis la 0.7.0, quand le club n'en a pas (`draw_keys`, [admin.md](admin.md)) : `admin\keys\`, fermé aux élèves, et **le code maître montré une seule fois, dans la bande de fin**. Rouvert, l'installateur n'y touche plus.

   | Dossier | Contenu | Responsable | Élèves |
   |---|---|---|---|
   | racine | `HorizonClub.exe`, `club.toml`, `managed.txt`, `club-admin.json` | écrit | lecture |
   | `app\` | le launcher, version par version, et `current.txt` | écrit | lecture |
   | `core\` | les builds du jeu et leurs fichiers | écrit | lecture |
   | `online\` | les serveurs hébergés par les élèves, annoncés là, `online\people\`, et les ordres de l'administration (`online\orders\`, `online\answers\`) | écrit | écrit |
   | `admin\` | `club-admin.exe`, `HorizonClubAdmin.exe` | écrit | lecture (l'outil n'écrit que là où la session a le droit) |
   | `admin\keys\` | les clés de l'administration | le compte qui installe | aucun droit |

   Le partage lui-même (son nom, qui peut l'ouvrir) se règle avec l'outil du serveur, et doit laisser le groupe des élèves modifier : les droits du dossier font le reste. Avec un partage en lecture seule pour les élèves, `online\` reste fermé aux élèves, et leur launcher le dit. `tools/school/setup-share.ps1` restreint encore `admin\` aux responsables : il n'est plus nécessaire, et il accepte `-WhatIf` pour montrer ce qu'il ferait.

   Sa fenêtre est en couleurs, comme celle de toutes les commandes de `club-admin` : une flèche, c'est en cours ; un ✓, c'est fait ; une ligne jaune est à lire avant de continuer ; les chemins, en gris, servent au dépannage ; et la dernière bande dit comment ça s'est terminé, en vert (installé, sans erreur), en jaune (installé, mais le jeu manque ou n'est pas préparé) ou en rouge (l'installation n'a pas pu finir). Écrits dans un fichier ou lus par un script, les mêmes lignes sont en clair, sans couleur (sauf à demander `CLICOLOR_FORCE=1` ; `NO_COLOR=1` les enlève).

   Un installateur plus ancien que l'outil que la release vient de poser dans `admin\` lui laisse finir (`club-admin.exe install --root <dossier>`) : rouvrir un ancien `HorizonClubSetup.exe` installe donc la dernière version entière.

   Pour un script : `admin\club-admin.exe install --root \\SERVEUR\Horizon --yes`. `--root` installe dans un autre dossier que celui de l'outil, `--yes` ferme la fenêtre sans attendre Entrée, `--game <dossier>` fait jouer un build précis au lieu de celui de la release.

   `admin\club-admin.exe check` dit ensuite si le dossier est prêt.

2. **Sur chaque poste, ouvrir `HorizonClub.exe` une fois avec un compte administrateur** (conseillé : sans cela le jeu marche, et le launcher demande à chaque serveur hébergé, voir plus bas). Le fichier s'ouvre à la racine du dossier du club : depuis la 0.7.1, rien n'est copié sur un bureau. À sa première ouverture par un administrateur, il demande s'il doit régler le poste (`launcher/bootstrap/src/main.rs`, `pc_setup`), puis Windows demande la confirmation qui donne les droits : le programme se relance avec eux (`--set-up-pc`) et retire d'abord les règles qui bloquent les programmes du club (depuis la 0.6.2 : celles que Windows écrit quand on répond « Annuler » à sa propre question ; elles l'emportent sur toute règle qui laisse entrer, et Windows ne redemande plus rien), puis pose deux règles de pare-feu entrantes, depuis le réseau local seulement, sur tout type de réseau : TCP 25565 à 25575 (les serveurs hébergés ; les ports de `[hosting]` dans `club.toml`) et UDP 4445 (la découverte des mondes ouverts au réseau local), comme `tools/school/setup-pc.ps1`. Tout type de réseau, parce que Windows prend pour « public » un réseau qu'il ne connaît pas : lors du premier club (2026-12-01), les règles ne valaient que pour les réseaux domaine et privé, et aucun élève ne pouvait rejoindre le serveur d'un autre. Puis il **enlève du bureau commun (`C:\Users\Public\Desktop`) la copie que posait le programme d'avant la 0.7.1**, quand il y en a une et qu'elle est un programme d'Horizon Club (`take_desktop` : tout autre fichier sous ce nom est laissé), et note le réglage dans `C:\ProgramData\HorizonClub\pc-setup.txt`. Un poste réglé avant la 0.7.1 porte une autre note : il est réglé une fois de plus, et c'est alors que son ancien raccourci part. La copie ne peut pas partir si c'est elle que l'administrateur a ouverte : le programme le dit, et demande d'ouvrir `HorizonClub.exe` du dossier du club. Le programme sait qu'il a les droits en les lisant dans le jeton de Windows (`TokenElevation`) : là où Windows ne demande jamais (`EnableLUA` désactivé), le jeton d'un administrateur ne dit d'aucun type qu'il en a, et jusqu'à la 0.6.1 le programme le prenait pour « pas un administrateur » (vu sur la machine de GitHub, où le réglage répondait « that takes an administrator's account »). Ce programme ne demande rien à une session d'élève ; c'est le launcher qui s'en charge : à chaque démarrage d'un serveur, il lit les règles du pare-feu (`launcher/src/firewall.rs` ; tout compte peut lire ces règles), et, quand les ports ne sont pas ouverts sur chaque type de réseau ou qu'une règle bloque un programme du build, il lance ce programme avec les droits d'un administrateur (`--set-up-pc --unblock <programme>… --ports <premier>-<dernier> --club <dossier>` : le dossier du club, par le nom que tous les postes lui donnent), après en avoir posé une copie sur le poste, car les droits de l'administrateur n'atteignent pas forcément le partage. La demande revient à chaque démarrage de serveur tant qu'elle n'a pas eu de oui, que le dossier du club soit un partage ou non ; tant qu'elle n'a pas eu de oui, la page du serveur garde la phrase qui le dit, dans ses deux apparences (les mots d'un travail passent avec sa barre de progression, et un serveur démarre en quelques secondes) ; un essai (`HORIZON_TEST_LOOPBACK=1`, ou `HORIZON_BOOTSTRAP_NO_PC_SETUP=1`) ne demande rien. La question de la première ouverture, elle, ne se pose que pour un dossier partagé : un dossier qui n'en est pas un (un essai sur un ordinateur) ne la déclenche pas.

   **Plus de copie sur les bureaux depuis la 0.7.1.** De la 0.5.0 à la 0.7.0, l'installateur écrivait l'adresse du dossier dans `HorizonClub.exe`, et le programme de réglage copiait ce fichier dans le bureau commun des postes : une copie sans adresse répondait autre chose au lieu de « pas installé dans ce dossier ». La panne du premier club venait d'une écriture qui n'avait pas prise sur son serveur de fichiers (par un chemin réseau sur un seul ordinateur, l'installateur de la 0.6.2 l'écrit ; la cause exacte là-bas n'a pas été établie), et un poste était « réglé » quand son bureau commun tenait le programme de la racine, octet pour octet. Le responsable du club ayant choisi de n'avoir aucun raccourci, le système est retiré : `launcher/src/address.rs` ne garde que le nom du dossier par lequel tous les postes l'atteignent (`every_pc` : la lettre d'un lecteur réseau est remplacée par le nom du partage), celui de l'installateur, du launcher et du fichier de données du jeu ; le launcher donne ce nom au programme de réglage sur sa ligne de commande (`--club`, `firewall_rules.rs`). Le launcher ne regarde plus le bureau commun à chaque démarrage de serveur, ni ne réécrit l'adresse à son ouverture, et `club-admin publish` comme `check` n'en parlent plus. Une amorce de la 0.7.0 ou d'avant, copiée sur un bureau, marche encore jusqu'au prochain réglage du poste : elle porte son adresse et son propre code.

   **Ce qui change le pare-feu est essayé pour de vrai sur la machine de GitHub** (l'étape « The firewall, for real » du `club try` : deux règles qui bloquent un programme, posées comme un « Annuler » le fait (un nom simple, un nom avec des espaces, un chemin avec des majuscules), et le programme de réglage, lancé une fois avec les droits que cette machine accorde sans demander, les retire ; le pare-feu est relu dans le registre à chaque étape ; un programme y est aussi lancé une fois avec ces droits). Sur cette machine, `netsh`, avec les droits, a refusé de poser une règle pour une copie de programme rangée sous son dossier temporaire (« The application name could not be resolved », les mots du pare-feu de Windows) : l'essai prend un programme déjà présent sur toute machine, `whoami.exe`, et si `netsh` refuse encore, la règle d'essai est posée par les cmdlets de PowerShell. **La confirmation de Windows devant un compte d'élève, elle, n'a pas pu être essayée** : il faut être devant l'écran, et dire oui. Le reste l'a été : la décision de demander, ce que le programme ferait (`HorizonClub.exe --set-up-pc` avec `HORIZON_BOOTSTRAP_DRY_RUN=1` dit ses commandes, et la copie du bureau qu'il enlèverait, sans rien faire ; `HORIZON_BOOTSTRAP_PC=1` dit ce que le programme pense de ce poste, copie du bureau comprise). Enlever une copie d'un vrai bureau commun demande les droits de l'administrateur : c'est essayé sur un dossier d'essai (`take_desktop`), pas sur un vrai bureau. `tools/school/setup-pc.ps1` ne pose plus de raccourci (il enlève celui qu'il écrivait) : il reste pour une stratégie de groupe.

Une limite à connaître : depuis le menu pause du jeu, « Ouvrir au LAN » prend un port que Windows choisit au hasard, et le jeu a un chemin différent dans le profil de chaque élève. Sans règle dédiée, les autres élèves ne peuvent pas rejoindre un monde ouvert ainsi. L'hébergement depuis la page Serveurs n'a pas cette limite. `[lan] open = false` dans `club.toml` masque l'option.

## Mettre à jour

Le launcher est une seule fois sur le partage : `app\<version>\`, et `app\current.txt` dit la version que les postes démarrent. Une mise à jour se fait donc **une fois, sur le partage** : chaque poste a la nouvelle version à l'ouverture suivante, et rien ne s'installe sur les postes des élèves.

Les versions sont les *releases* du dépôt public du club. Une release porte six fichiers : `HorizonClubLauncher.exe`, `HorizonClub.exe` (l'amorce), `club-admin.exe`, `HorizonClubSetup.exe` (l'installateur : le même programme que `club-admin.exe`, sous le nom qui l'ouvre en installant), `core.zip` (le jeu) et `SHA256SUMS.txt`, l'empreinte SHA-256 de chacun. Pour installer, un seul est à télécharger : `HorizonClubSetup.exe`, qui prend les autres lui-même. Les six restent dans la release parce que l'installateur et la mise à jour du launcher les y cherchent.

- **Par l'installateur** : ouvrir le `HorizonClubSetup.exe` de la nouvelle release dans le dossier du club. Le launcher et le jeu sont mis à jour, et `club.toml` est gardé. Le jeu d'avant reste dans `core\` : il peut être supprimé une fois que plus personne ne le joue.
- **Depuis le launcher** : à son ouverture, si la session peut écrire dans `app\` (celle du responsable, jamais celle d'un élève), le launcher cherche la dernière release. Quand elle est plus récente que la sienne, il demande « Mettre à jour » : il la télécharge, vérifie son empreinte, la pose dans `app\<version>\` et change `current.txt`. La version d'avant reste ; « Relancer maintenant » rouvre le launcher sur la nouvelle. Le launcher seul : le jeu attend l'installateur.
- **Sans fenêtre** : `admin\club-admin.exe update` fait la même chose depuis une ligne de commande (sur le serveur de fichiers, à la main ou par une tâche planifiée) ; `--check` dit seulement s'il y en a une plus récente.
- **Revenir en arrière** : remettre l'ancien numéro de version dans `app\current.txt`.

Un élève ne peut rien mettre à jour : sa session lit le partage seulement, et son launcher ne demande rien à Internet. Le téléchargement passe par le moteur de téléchargement du launcher (ses délais, ses reprises, les réglages de proxy de `HORIZON_DOWNLOAD_*`), sous une règle qui n'admet que les serveurs de GitHub (`horizon-addresses`), chaque redirection revérifiée. L'adresse de la release est `CLUB_RELEASES` dans ce même crate ; `HORIZON_CLUB_RELEASES` la remplace.

Un build qui n'est pas celui d'une release se pose toujours avec `club-admin install-core --from <dossier ou archive.zip>`, puis `club-admin prepare --tag <build>` et `club-admin set-version <build>`. `club-admin.exe` se recopie à la main depuis la release.

### Publier une nouvelle version

1. Changer `version` dans `launcher/Cargo.toml` et committer : c'est le numéro que le launcher compare à celui de la release.
2. Pousser le tag : `git tag -a v<version> -m "…" && git push origin v<version>`. Le tag est `v` suivi du numéro de `Cargo.toml`, sans quoi les launchers ne voient pas la mise à jour ; une *prerelease* ou un brouillon n'est jamais proposé.
3. Le workflow `club release` (.github/workflows/club-release.yml) construit le jeu (le même build que `club core` : de 35 à 80 minutes sur un poste prêté par GitHub), puis les trois programmes, et les met, avec `core.zip` et `SHA256SUMS.txt`, dans la release du tag ; seule la version la plus récente devient « latest ». S'il ne démarre pas tout seul (le jour de la création du dépôt, GitHub ne réagissait pas encore aux envois), le lancer à la main : `gh workflow run club-release.yml --ref v<version>`, puis suivre la page *Actions* du dépôt.

Le workflow `club core` (`gh workflow run club-core.yml --ref club`) construit le même build à chaque changement du moteur sur `club`, en artefact gardé 14 jours : il sert à essayer un build sans faire de release.

**Sans compilateur sur son ordinateur.** Les outils de compilation peuvent manquer à l'ordinateur d'où l'on travaille (ils ont manqué au responsable du dépôt à partir du 30 novembre 2026). Les programmes se font alors construire et tester par GitHub, avant de les essayer sur cet ordinateur, qui n'a besoin d'aucun compilateur pour cela : pousser la branche `club` sous le nom `club-try`.

```sh
git push origin club:club-try
```

Le workflow `club try` (.github/workflows/club-try.yml, qui vit sur `club` pour que cette branche le porte) vérifie la mise en page et le style, lance les tests des deux espaces de travail, construit les trois programmes et les remet dans l'artefact `club-programs`, gardé trois jours (`gh run download -n club-programs`). La branche `club-try` ne se fusionne jamais : elle se supprime une fois la release faite (`git push origin --delete club-try`). Les programmes de l'artefact portent le numéro de la version à venir, plus récent que celui de la dernière release : pour essayer l'installateur, poser à côté de lui les six fichiers d'une release (les trois programmes de l'artefact, l'archive du jeu d'une release et une liste d'empreintes `sha256sum --text`), et donner à `HORIZON_CLUB_RELEASES` une adresse de GitHub qui n'est pas une release : il prend alors les fichiers à côté de lui. L'amorce d'une archive ainsi faite s'essaie par `HORIZON_BOOTSTRAP_PC=1`. La précaution à prendre avec l'artefact seul : ses tests ont tourné sur GitHub, le pare-feu y est essayé pour de vrai (l'étape « The firewall, for real »), mais la confirmation de Windows devant un compte d'élève ne peut être essayée que sur un poste.

Sans le workflow, une release se fait à la main, avec les mêmes fichiers : construire sous `RUSTFLAGS=-C target-feature=+crt-static` le jeu, le préparateur et le serveur, le launcher et `club-admin` (`cargo build --release --manifest-path launcher/Cargo.toml --bin HorizonClubLauncher --bin club-admin`) et l'amorce (`cd launcher/bootstrap && cargo build --release`) ; recopier `club-admin.exe` sous le nom `HorizonClubSetup.exe` ; faire de `core.zip` l'archive d'un seul dossier, le build (ses trois programmes, `research-lock.json`, `LICENSE`, `LICENSES\`, `dxcompiler.dll`, et les sources que le préparateur lit : `tools\`, `mods\horizon\src\test\java\`, `crates\horizon-prepare\`) ; écrire `SHA256SUMS.txt`, une ligne `<empreinte>  <nom du fichier>` par fichier (`sha256sum HorizonClubLauncher.exe HorizonClub.exe club-admin.exe HorizonClubSetup.exe core.zip > SHA256SUMS.txt`) ; puis `gh release create v<version> --verify-tag --title <version> --notes-file <notes> --latest` avec ces six fichiers.

## Points de vigilance

- Aucun fichier Mojang n'entre dans le dépôt ni dans une release. L'installateur les prend sur Mojang et les prépare une fois, sur l'ordinateur du responsable (`club-admin prepare --download`).
- L'identifiant Azure d'Horizon est interdit aux forks. L'édition n'a pas de comptes : le point ne se pose pas.
- Le verrouillage absolu est réseau : le pare-feu ou le proxy du collège, plus, sur chaque poste qui héberge, une règle Windows entrante TCP 25565-25575 sur tout type de réseau (le geste 2 de l'installation la pose).
- Un « Annuler » à la question du pare-feu de Windows (« Autoriser l'accès / Annuler ») laisse une règle qui **bloque** le programme, pour TCP et pour UDP : elle l'emporte sur les règles du club, et Windows ne redemande plus rien. C'est pourquoi des serveurs restaient injoignables après le geste 2. Depuis la 0.6.2, le programme de réglage retire ces règles (pour tous les builds de `core\`), et le launcher, à chaque démarrage d'un serveur, lit le pare-feu et redemande tant que les ports ne sont pas ouverts sur chaque type de réseau (domaine compris, celui des collèges) ou qu'une règle bloque un programme du build (`launcher/src/firewall.rs` ; `firewall_rules.rs` est compilé par le launcher et par le programme de réglage). Un « Autoriser l'accès » de Windows seul ne suffit pas : il ne nomme que les réseaux privé et public. Trois détails du registre, vus sur des machines réelles le 2026-12-02 : une plage de ports TCP prend le nom `LPort2_10=` (un port seul, `LPort=` ; une règle peut tenir les deux) ; les règles de Windows pour ses applications (Store, Teams) ne nomment aucun programme mais un paquet (`PFN=`) : lues comme « tout programme, tout port », elles faisaient croire le pare-feu ouvert, et le launcher ne demandait rien ; et un chemin reste tel qu'il est écrit, la lettre d'un lecteur en majuscule (`C:\program files\nodejs\node.exe`) : le launcher ne reconnaissait une règle qui bloque un programme du club que si son chemin était tout en minuscules, et un club atteint par `W:\tice\Minecraft` semblait ouvert. Les deux côtés se lisent maintenant sans tenir compte des majuscules. Un essai qui héberge sans `HORIZON_TEST_LOOPBACK=1` fait apparaître la demande : `HORIZON_BOOTSTRAP_NO_PC_SETUP=1` l'évite.
- `horizon-data.bin` est écrit pour un dossier du jeu. Depuis la 0.6.0, il reconnaît ce dossier par son identité, et il sert quel que soit le nom par lequel on l'atteint : le nom du partage, une lettre de lecteur, l'adresse du serveur, un chemin local au serveur. Sous Windows, cette identité est la date de création de ses trois dossiers (`data`, `assets`, `worldgen`) : un dossier garde ses dates sous tous ses noms, une copie en reçoit d'autres. Avant, le fichier ne servait que par le chemin exact de son écriture : le même dossier ouvert par `W:\tice\Minecraft` au lieu de `\\serveur\tice\Minecraft` faisait lire au jeu, et à chaque serveur hébergé, ses 22 000 fichiers un par un sur le réseau (mesuré sur un même PC, en boucle locale : 3,5 s par le nom de l'écriture, de 117 à 149 s par un autre ; dans une salle qui démarre en même temps, des minutes). Un dossier copié ailleurs est un autre dossier : il reçoit son propre fichier par `club-admin install-core` ou l'installateur. `club-admin check` signale un fichier qui n'est pas celui de son dossier, et `club-admin data-file --tag <build>` le réécrit.
- Depuis la 0.6.1, `horizon-data.bin` (version 4) nomme aussi les fichiers qu'il laisse sur le disque (les sons), et date lui-même ceux qu'il donne : la couche des ressources (`horizon-assets`, `resource_source.rs`) liste un dossier et date une texture depuis lui, au lieu de marcher les dossiers et d'interroger le disque fichier par fichier. En 0.6.0, un démarrage par le nom du partage demandait encore 88 000 fois le serveur de fichiers (33 650 fichiers ouverts), pour 11 à 23 s en boucle locale ; en 0.6.1 : 6 900 demandes, 2 à 3 s, comme par un nom local, et un serveur hébergé démarre en 6 s par le partage (13 à 14 s en 0.6.0). Un fichier de version 3 ou 2 se lit comme avant, ses dossiers marchés ; un fichier de version 4 n'est pas lu par le jeu de la 0.6.0, qui garde ses 22 000 lectures : le jeu et son fichier viennent d'une même release. Ce qui reste : environ 215 Mo lus du partage à chaque démarrage (le fichier et les tables du haut), à la vitesse du réseau.
- Un serveur hébergé est ouvert à tout le club dès sa création (`NewServer::default`, `servers.rs`) : lors du premier club, il était réservé à son créateur et à ses amis, et personne d'autre n'entrait. Le créateur le réserve depuis l'onglet Réglages de son serveur. Les serveurs créés avant la 0.6.0 étaient réservés sans que personne l'ait choisi : la première fois que la page Serveurs se montre depuis cette version (ou qu'un serveur démarre) sur un poste, chacun de ceux que ce poste liste est ouvert au club, une fois (`servers::open_made_before`, la liste des serveurs traités dans `servers-opened` du dossier de données du launcher) ; celui qu'un élève réserve à nouveau ensuite le reste.
- Les annonces de `online\` comptent par l'horloge du launcher qui les lit (`online::Watch`), pas par celle de l'ordinateur qui les écrit : lors du premier club, un serveur hébergé sur un ordinateur dont l'horloge était en retard de plus de 45 secondes sur celle d'un élève n'apparaissait jamais chez lui, et un autre dont l'horloge était en avance restait affiché pour toujours.
- Les exécutions de test du jeu et du launcher se font dans des dossiers temporaires (`HORIZON_HOME`, `HORIZON_LAUNCHER_HOME`, `XDG_*`), jamais dans les données d'un vrai joueur.
- Depuis la 0.6.3, une session écrite `nom.prénom` joue sous son prénom seul (`dupont.marie` est `Marie`), et deux élèves du même prénom se le partagent avec l'initiale du nom (`Marie_D`) : les noms pris sont des fichiers de `online\names\`, qui disent l'identifiant qu'a l'élève sous son nom d'avant, et aucun nom (`launcher-target.md`, section 4). Ce qu'un joueur avait sous son nom d'avant (inventaire, progrès, statistiques, place parmi les opérateurs et la liste blanche d'un serveur) est recopié sous le nom d'aujourd'hui à l'ouverture du launcher et avant chaque démarrage d'un serveur (`identity::carry`, `servers::carry_names`) ; les fichiers d'avant restent, et un fichier d'aujourd'hui n'est jamais écrasé. Un élève qui écrit lui-même dans `online\names\` peut prendre d'avance le prénom d'un autre. La liste d'amis d'un élève est réécrite de la même façon, à chaque ouverture de son launcher (`identity::carried_names`).
- Depuis la 0.6.3, l'opérateur d'un serveur hébergé est du niveau 2 de vanilla (`properties.op-permission-level`, et `servers::cap_operators` pour ceux d'avant, avant chaque démarrage) : `ban`, `kick`, `op`, `whitelist` et `stop` lui sont refusés par le serveur. La console de la page refuse `ban`, `ban-ip`, `pardon`, `pardon-ip` et `kick` (`servers::refused`), et ses boutons « Bannir » et « Expulser » sont retirés. La limite : le jeton de l'API du superviseur est dans le dossier du serveur, sur l'ordinateur de l'élève ; un élève qui le lit et parle à l'API directement passe la console du launcher.
