# Horizon Club

**L'édition collège d'[Horizon](https://github.com/horizon-rust/horizon)** : Minecraft: Java Edition 26.3, réécrit en Rust, préparé pour le club Minecraft d'un collège et ses PC peu puissants. Pas de compte à créer, pas de boutique ni de télémétrie, un réseau fermé à celui du club, et une installation unique sur un partage de fichiers que tous les postes suivent.

## Ce que fait l'édition

- **Une fenêtre, un bouton Jouer.** Le nom du joueur vient de la session Windows de l'élève.
- **Le réseau du club seulement.** Les élèves rejoignent les serveurs que le responsable inscrit dans `club.toml`, et ceux que d'autres élèves hébergent sur le réseau local.
- **Héberger un serveur en quelques clics** depuis la page Serveurs : le créer (survie, créatif, aventure), le démarrer, dire qui peut entrer, changer ses réglages, le sauvegarder, supprimer une sauvegarde ou ouvrir son dossier.
- **Un serveur ouvert à tout le club.** Dès sa création, un serveur hébergé depuis la page Serveurs peut être rejoint par tous les élèves ; son créateur, qui en est l'opérateur, peut le réserver à lui et à ses amis, qu'il choisit sur des cartes : une par ami, une par élève qui a son launcher ouvert. La barre latérale garde les serveurs des amis et ceux où l'élève a joué.
- **Installé en deux gestes.** Un programme, ouvert dans le dossier partagé, s'occupe de tout ; un fichier, `HorizonClub.exe`, se copie sur le bureau de chaque poste. Les mondes et les réglages d'un élève restent sur son poste.
- **Mis à jour au même endroit.** Le launcher vit en un seul exemplaire sur le partage : une mise à jour là-bas, et chaque poste a la nouvelle version à son ouverture suivante.
- **L'administration du club dans une fenêtre** (depuis la 0.7.0) : la console des serveurs hébergés par les élèves, exclure un élève ou lui imposer un nom, tout arrêter, derrière le code à six chiffres d'une application d'authentification.

## Installer

Deux gestes, puis les élèves jouent.

### Ce qu'il faut

- **Des postes sous Windows 64 bits**, sur le réseau du collège. Rien ne s'y installe : les mondes et les réglages d'un élève restent dans son profil Windows.
- **Un dossier partagé** que tous les postes ouvrent, par exemple `\\SERVEUR\Horizon`, et où le groupe des élèves a le droit de modifier. L'installateur règle ensuite les droits du dossier : les élèves lisent tout et n'écrivent que dans `online\`.
- **Internet, sur l'ordinateur du responsable** : pour les programmes et les fichiers du jeu le temps de les installer, puis pour les mises à jour. Les élèves n'en ont pas besoin pour jouer.

Horizon Club ne fournit aucun fichier de Minecraft : l'installateur les prend sur Mojang et les prépare.

### 1. Ouvrir l'installateur dans le dossier du club

Télécharger **`HorizonClubSetup.exe`** dans [Releases](../../releases), le poser dans le dossier partagé et l'ouvrir là, depuis un poste qui ouvre ce dossier par le réseau (`\\SERVEUR\Horizon` ou une lettre de lecteur réseau). Pas depuis le serveur de fichiers lui-même : là, le dossier a un chemin local que les postes ne connaissent pas.

Il ne pose aucune question. Il met en place les programmes, le jeu (de GitHub et de Mojang : une dizaine de minutes, selon le réseau), les droits du dossier pour les élèves, et un `club.toml` qui marche sans rien changer. Sa dernière bande dit comment ça s'est terminé :

- une bande **verte** : tout est en place. Passe au geste 2 ;
- une bande **jaune** : installé, mais une ligne est à lire avant de continuer ;
- une bande **rouge** : ça n'a pas pu finir. Les lignes rouges disent pourquoi, et rouvrir le programme reprend là où il s'est arrêté.

Pour un essai, n'importe quel dossier de l'ordinateur convient : une ligne jaune rappelle alors que les autres postes ne le verront pas.

### 2. Copier `HorizonClub.exe` sur le bureau de chaque poste

Il est à la racine du dossier du club, et il porte en lui l'adresse de ce dossier : copié sur un poste, il trouve le club tout seul. Depuis la 0.6.3, il a la même icône que le launcher.

Sur chaque poste, l'ouvrir une fois avec un compte administrateur. Il demande s'il doit régler le poste, puis Windows demande une confirmation ; il règle alors le pare-feu pour les serveurs hébergés depuis la page Serveurs, et se pose sur le bureau de tous les comptes du poste. Une seule fois par poste ; avec la 0.6.2, une fois de plus sur les postes réglés avant, pour retirer ce qui bloque le jeu ; avec la 0.6.3, encore une fois : la copie du bureau est remplacée, elle qui n'avait pas d'icône. Avec un compte élève, rien n'est demandé.

Le launcher fait sa part depuis la 0.6.2 : à chaque démarrage de serveur, il lit le pare-feu de Windows et, si les autres élèves ne peuvent pas entrer, la demande revient (Windows demande à un administrateur, depuis la session de l'élève). Elle revient à chaque fois, jusqu'à ce qu'un administrateur dise oui. Tant que personne n'a dit oui, la page du serveur le dit, pour le montrer à un adulte. Un élève qui a répondu « Annuler » à la fenêtre de Windows n'y peut rien : Windows garde alors une règle qui bloque le jeu, et c'est le oui d'un administrateur qui l'enlève. Depuis la 0.6.3, le launcher regarde aussi la copie du bureau au même moment : absente ou cassée, la demande revient de la même façon, et un oui la remplace.

Un élève l'ouvre : son nom vient de sa session Windows, il n'a aucun compte à créer, et il joue. Depuis la 0.6.3, une session écrite `nom.prénom` joue sous son prénom seul : `dupont.marie` joue « Marie ». Deux élèves du même prénom se le partagent : la première garde « Marie », l'autre prend l'initiale de son nom (« Marie_D »). Rien n'affiche le nom de famille, ni dans le jeu ni sur le partage. Ce qu'un élève avait avant suit sous son nouveau nom (ses inventaires, sa place sur les serveurs), et sa liste d'amis aussi. Tant que personne n'a ouvert le programme avec un compte administrateur sur un poste, le jeu y marche, mais les serveurs hébergés depuis ce poste sont « Hors ligne » pour tous les autres : le pare-feu de Windows les bloque. Depuis la 0.6.2, démarrer un serveur sur ce poste fait revenir la demande : un administrateur présent dit oui, et le poste est réglé.

Les élèves n'interdisent plus personne depuis la 0.6.3 : le créateur d'un serveur hébergé y est opérateur du niveau qui joue avec le jeu (mode de jeu, téléportation, objets), et `ban` et `kick` lui sont refusés dans le jeu comme dans la console.

### Administrer le club

Depuis la 0.7.0, `admin\HorizonClubAdmin.exe` ouvre l'administration du club, depuis la session du responsable, sur n'importe quel poste de la salle.

1. Ouvrir l'installateur **depuis la session du responsable** : c'est elle qui pourra lire les clés. La première fois, sa dernière bande montre **le code maître, une seule fois** : le noter.
2. Ouvrir `admin\HorizonClubAdmin.exe` : scanner l'image avec son application d'authentification, taper le code à six chiffres qu'elle montre, puis le code maître. Ensuite, à chaque ouverture, le code de l'application.

La fenêtre a trois pages : **Serveurs** (la console à distance des serveurs hébergés, les arrêter, les redémarrer, s'y faire opérateur), **Élèves** (qui est venu, exclure du club, rétablir, imposer un nom) et **Club** (l'état, la version). « Tout arrêter » arrête le club jusqu'à la prochaine ouverture. Trois codes faux de suite verrouillent tout le club : le code de l'application puis le code maître le rouvrent, et un nouveau code maître est montré. Le détail est dans [docs/school-edition/admin.md](docs/school-edition/admin.md).

### Mettre à jour

Une seule fois, dans le dossier du club : télécharger le nouveau `HorizonClubSetup.exe` et l'ouvrir là. Il met à jour le launcher et le jeu, et garde `club.toml`. Chaque poste a la nouvelle version à son ouverture suivante. Le jeu d'avant reste dans `core\` ; il peut être supprimé une fois que plus personne ne joue.

- **Par le launcher** : à son ouverture, la session du responsable propose « Mettre à jour » quand une version plus récente est là. Le launcher seul est mis à jour ; le jeu attend l'installateur.
- **Sans fenêtre** : `admin\club-admin.exe update` (le launcher seul).
- **La 0.7.0 se met en place par l'installateur**, pas par le bouton du launcher : elle ajoute `admin\HorizonClubAdmin.exe` et tire les clés de l'administration, dont l'installateur montre le code maître une seule fois. Mis à jour par le bouton, le launcher est à jour mais l'administration n'est pas en place : ouvrir `HorizonClubSetup.exe` dans le dossier du club ensuite.

### En cas de problème

- `admin\club-admin.exe check` dit toujours où en est le dossier du club, et quoi lancer.
- Un `HorizonClub.exe` copié sur un poste dit « Horizon Club ne trouve pas le dossier du club » : cette copie ne porte pas l'adresse du dossier. Rouvrir l'installateur dans le dossier du club réécrit cette adresse, et il le dit en rouge si elle n'a pas pris ; le launcher du responsable l'écrit aussi à son ouverture. Il reste à remettre le fichier sur les postes : le prochain démarrage d'un serveur sur un poste refait la demande, et un oui d'un administrateur remplace la copie. `admin\club-admin.exe check` dit si celui de la racine porte l'adresse.
- L'icône du bureau reste sans image sur un poste : la copie date d'avant la 0.6.3. Y ouvrir `HorizonClub.exe` une fois avec un compte administrateur la remplace.
- Un élève n'a plus ses objets ni ses droits depuis les prénoms : ils suivent d'eux-mêmes sous le nouveau nom, à l'ouverture du launcher et au démarrage de chaque serveur. Sur un serveur d'un autre élève, c'est au prochain démarrage de ce serveur. Sa liste d'amis suit aussi.
- Un élève peut encore bannir ou expulser quelqu'un : le serveur a été créé avant la 0.6.3 et n'a pas redémarré depuis. Le redémarrer règle ses opérateurs.
- L'installateur finit en jaune, « les fichiers du jeu n'ont pas pu être préparés » : rouvrir le programme reprend là où il s'est arrêté. La ligne rouge dit pourquoi. Un dossier ouvert par `\\localhost\…` ne peut pas être préparé (Java n'y lit pas les fichiers du jeu) : ouvrir le partage par son vrai nom, `\\serveur\Horizon`.
- Le jeu ou un serveur met des minutes à démarrer (la page « Mojang Studios » reste longtemps) : le jeu n'arrive pas à lire son fichier unique, `horizon-data.bin`, et ouvre 22 000 fichiers sur le réseau à la place. `check` le dit. Rouvrir l'installateur dans le dossier du club, par le réseau, réécrit ce fichier.
- Les serveurs des autres élèves sont « Hors ligne » et « Rejoindre » ne fait rien : c'est le pare-feu du poste qui les héberge. Y ouvrir `HorizonClub.exe` une fois avec un compte administrateur (geste 2), ou, depuis la 0.6.2, y démarrer un serveur : Windows demande, et les règles que Windows a gardées après un « Annuler » sont retirées. Le créateur d'un serveur entre toujours chez lui, même bloqué : son cas ne dit rien.
- Les serveurs créés avant la 0.6.0 n'acceptaient que leur créateur et ses amis, sans que personne l'ait choisi. Depuis cette version, chacun s'ouvre à tout le club la première fois que son créateur ouvre la page Serveurs (ou le démarre) ; rien à faire.
- Un serveur hébergé n'apparaît pas chez les autres : il n'est annoncé que pendant qu'il tourne, et l'onglet Multijoueur se rafraîchit toutes les 5 secondes, à son ouverture aussi.
- Un launcher qui plante laisse un rapport dans `%LOCALAPPDATA%\HorizonClub\launcher\crash-reports\`.
- La fenêtre d'administration dit de l'ouvrir depuis la session du responsable : cette session ne lit pas `admin\keys\`. C'est normal chez un élève ; chez le responsable, c'est que le club a été installé depuis un autre compte que le sien (un administrateur du serveur de fichiers peut supprimer `admin\keys\` : l'administration repart de zéro).
- Plus personne ne joue et la fenêtre dit que le club est verrouillé : trois codes ont été ratés. Le code de l'application, puis le code maître, le rouvrent.

### Les fichiers d'une release

| Fichier | Rôle | Où sur le partage |
|---|---|---|
| `HorizonClubSetup.exe` | l'installateur : le seul à télécharger, à ouvrir dans le dossier partagé | il pose le reste lui-même |
| `HorizonClub.exe` | le fichier à copier sur le bureau de chaque poste | racine ; l'installateur en pose une copie dans `admin\` sous le nom `HorizonClubAdmin.exe`, qui ouvre l'administration |
| `HorizonClubLauncher.exe` | le launcher | `app\<version>\` |
| `club-admin.exe` | l'outil en ligne de commande du responsable | `admin\` |
| `core.zip` | le jeu, construit par GitHub | déballé dans `core\<build>\` |
| `SHA256SUMS.txt` | l'empreinte de chacun | avec eux |

Seul l'installateur se lance seul : `HorizonClub.exe` a besoin du dossier du club, et `HorizonClubLauncher.exe` de `club.toml` et du jeu. C'est le dossier entier qui fait Horizon Club. Les six fichiers restent dans la release parce que l'installateur va les chercher là.

Le détail de tout cela (construire, droits du partage, configuration) est dans **[docs/school-edition/README.md](docs/school-edition/README.md)**.

## Licence et mentions

Le code est sous **LGPL-3.0-or-later**, comme Horizon. Ce dépôt est un fork de [horizon-rust/horizon](https://github.com/horizon-rust/horizon) et en garde l'historique ; l'édition collège (le launcher, la règle du jeu `managed`, les outils de `tools/school/`) est décrite dans `docs/school-edition/`.

Aucun fichier de Minecraft n'est fourni ni compris dans ce dépôt : l'installateur prend ceux de **Minecraft: Java Edition** sur Mojang, et le responsable du club les prépare une fois.

<sub>NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB.</sub>

<sub>Horizon Club est un projet indépendant et non officiel : le projet Horizon ne le soutient pas plus que Mojang ou Microsoft.</sub>
