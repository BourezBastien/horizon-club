# L'administration du club

Depuis la 0.7.0. Une fenêtre, `admin\HorizonClubAdmin.exe`, ouverte depuis **la session du
responsable** sur n'importe quel poste de la salle : elle prend le contrôle des serveurs hébergés
par les élèves, elle tient la liste de ceux qui sont venus, et elle peut tout arrêter. Rien de
tout cela ne se fait en ligne de commande.

## L'ouvrir

`admin\HorizonClubAdmin.exe` est l'amorce de la racine (`HorizonClub.exe`) sous un autre nom :
`launcher/bootstrap/src/main.rs` la reconnaît à son nom, ne règle aucun poste, et démarre le
launcher avec `--admin`. L'installateur la pose dans `admin\` : c'est de là seul (le dossier du
club, au-dessus de son `admin\`, `club_around`), et de nulle part ailleurs, qu'elle trouve le club.

À chaque ouverture, la porte demande **le code à six chiffres que montre l'application
d'authentification** du responsable (`launcher/src/totp.rs`, `admin_door.rs`). Une session qui ne
lit pas `admin\keys\` (celle d'un élève) a une phrase, et aucun champ : elle ne peut donc ni
ouvrir l'administration ni la verrouiller en se trompant trois fois.

## La première fois

1. **L'installateur tire les clés** (`HorizonClubSetup.exe`, ouvert depuis la session du
   responsable : c'est elle qui pourra les lire). Il crée `admin\keys\`, fermé aux élèves
   (`admin_keys::Keys::create` : cette session, Système et Administrateurs seuls, vérifié en
   relisant les droits), puis **affiche le code maître une seule fois**, dans la bande de fin.
   Rouvert, il ne touche plus aux clés. S'il n'a pas pu les tirer, une ligne jaune le dit avec la
   commande `icacls` à lancer, et la fenêtre de l'administration proposera de le faire.
2. **La première ouverture de la fenêtre** : l'image à scanner avec l'application, puis le code
   qu'elle montre, puis **le code maître** que l'installateur a montré. Ainsi celui qui ouvre la
   fenêtre le premier sans ce code ne gagne rien : le téléphone a la clé, et le code maître dit
   qui tient la porte. Ce code maître reste le même (`Door::arrive`, `opening`).
3. **Ensuite**, à chaque ouverture : le code de l'application.

Si l'installateur n'a pas pu tirer les clés, la fenêtre les tire elle-même (« Mettre
l'administration en place ») : le code maître et l'image sont montrés sur la même page, et le
code de l'application confirme le téléphone. C'est le seul cas où la personne au clavier de la
première page tient tout : sur un partage, les élèves ne peuvent pas écrire dans `admin\`.

## Le verrouillage

- **Trois codes faux de suite**, de l'application ou le code maître : **le club est verrouillé**
  (`locked` dans `club-admin.json`). Plus aucun élève ne joue, et les serveurs hébergés
  s'arrêtent (`club_admin_follow.rs`).
- **Rouvrir** : le code de l'application, puis le code maître. Trois codes maîtres faux : le club
  reste verrouillé, on recommence par le code de l'application. Bon : le club est ouvert, **un
  nouveau code maître est tiré et montré une fois**, et la porte redemande le code de
  l'application (`master`). L'ancien code maître ne vaut plus.
- **« Tout arrêter »** : arrête le club sans verrouiller la porte (`stopped`) ; le code de
  l'application suffit à le rouvrir.
- **« Téléphone perdu ou changé ? »** : le code maître est demandé, une nouvelle clé est tirée,
  l'image est montrée, et le code de la nouvelle application confirme. La nouvelle clé n'est
  écrite que confirmation faite : une mise en place quittée avant ne change rien.
- Trois codes faux verrouillent même si `club-admin.json` a disparu du partage : le fichier est
  réécrit (`Door::tell`). Un fichier qui ne peut pas être lu n'est jamais remplacé.

**Code maître perdu avec le club verrouillé** : la porte n'a aucune issue, comme voulu. Un
administrateur du serveur de fichiers peut supprimer `admin\keys\` : l'administration repart de
zéro (nouvelles clés, nouveau code maître), les launchers sont dit la nouvelle clé, et les
sessions gardent leur identifiant : ceux qui étaient exclus le restent.

## Les pages

- **Serveurs** : un poste à gauche par launcher ouvert dans le club (`online\people\`), et pour
  chacun ses serveurs hébergés tels que son launcher les décrit. Un serveur choisi : « Voir la
  console », « Arrêter », « Redémarrer », « Me faire opérateur » (sous le nom de joueur de la
  session du responsable), et une ligne de commande qui prend les commandes du jeu.
- **Élèves** : qui est là, qui est venu (prénom, poste, dernière venue), et pour une session :
  « Exclure du club » (son launcher refuse de jouer, sur tous les postes), « Rétablir dans le
  club », « Le faire jouer sous ce nom », « Retour au nom de sa session ».
- **Club** : l'état du club, « Rouvrir le club », « Refaire la mise en place de l'application »,
  le dossier, la version du launcher et les builds du jeu installés.

## Comment c'est tenu

| Fichier | Ce qu'il tient | Qui le lit | Qui l'écrit |
|---|---|---|---|
| `admin\keys\code` | la clé du code à six chiffres (base32) | le responsable | le responsable |
| `admin\keys\master` | le code maître, en sel et haché : jamais en clair | le responsable | le responsable |
| `admin\keys\signing` | les 32 octets qui signent les ordres | le responsable | le responsable |
| `admin\keys\count.json` | les codes ratés de suite | le responsable | le responsable |
| `admin\keys\owner`, `at-install` | le compte du dossier ; que l'installateur a tiré les clés | le responsable | l'installateur |
| `admin\keys\people.json` | qui est venu, par identifiant de session | le responsable | la fenêtre |
| `club-admin.json` (racine) | le sel, la moitié publique de la clé, `locked`, `stopped`, les exclusions, les noms imposés | tous | la fenêtre |
| `online\orders\<poste>.hc1` | les ordres pour un poste, un par ligne | le poste | la fenêtre |
| `online\answers\<poste>.json` | ce que le launcher d'un poste a répondu | la fenêtre (et tous : `online\` est à tous) | le poste |

- **Les ordres** (`launcher/src/agent.rs`) passent par le dossier du club, pas par le réseau :
  aucun port, aucune règle de pare-feu, aucun droit de plus sur le partage (les élèves écrivent
  dans `online\` déjà). Chaque ordre est signé (Ed25519, `ring`) avec `admin\keys\signing`, pour
  un poste nommé, daté (`±120 s`), avec un nombre tiré une fois : un élève n'en fabrique pas, un
  ordre repris ne se fait pas deux fois, un ordre pour un autre poste ne se fait pas. Les
  launchers regardent leur boîte toutes les secondes pendant trois minutes après un ordre, sinon
  toutes les quatre secondes, et seulement quand `club-admin.json` porte une clé.
- **Un ordre coûte une à quatre secondes.** C'est le prix de ne rien ouvrir sur les postes.
- **Les identifiants de session** sont un hachage (SHA-256) du nom de session avec le sel de
  `club-admin.json` : une exclusion ne montre aucun nom, et survit à une réinstallation du
  launcher.

## Essayer sans montrer rien

`HORIZON_ADMIN_TRY` est le crochet d'essai du launcher (`Door::tried`), sur un dossier de club
fait pour ça : `first` s'arrête sur l'image à scanner, `code` ouvre la porte, `locked` rate trois
codes, `master` dit le bon code de l'application, `unlock` dit le code maître, `console` demande
en plus la console du premier serveur répondu. Il lit les clés comme la session pourrait : une
session qui ne les lit pas n'en tire rien. `launcher/examples/room_probe.rs` (`host`) écrit qui
est là et obéit aux ordres comme la fenêtre d'un élève : c'est le poste distant des essais.

## Limites

- **Le vrai verrou est la session Windows** du responsable. Le code à six chiffres empêche
  quelqu'un, sur un PC laissé ouvert sous sa session, d'administrer ; il n'arrête pas quelqu'un
  qui a son mot de passe. Verrouiller le PC (Windows+L) en s'éloignant.
- Les clés appartiennent au compte qui installe. Installé depuis un autre compte que celui du
  responsable, `admin\keys\` lui est fermé : la fenêtre le dit. Installer et administrer depuis
  la même session.
- « Ouvrir au LAN » (depuis le menu pause du jeu) n'est pas couvert par la console distante.
- Un élève qui écrit lui-même dans `online\` peut prendre d'avance un prénom : l'administration
  le corrige en imposant les noms.
- `online\` est à tous : un élève qui y écrit peut y montrer une fausse ligne (un autre prénom,
  un autre poste, l'identifiant d'un autre) ou une fausse réponse de son launcher. Une exclusion
  et un nom imposé portent sur l'identifiant de la ligne choisie : regarder le poste où l'élève
  est assis. Un ordre, lui, se fait sur le vrai launcher du poste, et seuls les siens y passent
  (signés).
