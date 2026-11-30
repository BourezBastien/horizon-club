# Horizon Club

**L'édition collège d'[Horizon](https://github.com/horizon-rust/horizon)** : Minecraft: Java Edition 26.3, réécrit en Rust, préparé pour le club Minecraft d'un collège et ses PC peu puissants. Pas de compte à créer, pas de boutique ni de télémétrie, un réseau fermé à celui du club, et une installation unique sur un partage de fichiers que tous les postes suivent.

## Ce que fait l'édition

- **Une fenêtre, un bouton Jouer.** Le nom du joueur vient de la session Windows de l'élève.
- **Le réseau du club seulement.** Les élèves rejoignent les serveurs que le responsable inscrit dans `club.toml`, et ceux que d'autres élèves hébergent sur le réseau local.
- **Héberger un serveur en quelques clics** depuis la page Serveurs : le créer (survie, créatif, aventure), le démarrer, dire qui peut entrer, changer ses réglages, le sauvegarder, supprimer une sauvegarde ou ouvrir son dossier.
- **Des amis, sans taper de nom.** Qui peut entrer dans un serveur se choisit sur des cartes : une par ami, une par élève qui a son launcher ouvert. Chaque nouveau serveur laisse entrer les amis dès sa création, et la barre latérale garde les serveurs des amis et ceux où l'élève a joué.
- **Installé une seule fois.** Tout est sur un partage (`\\serveur\Horizon\`) ; un raccourci sur le bureau de chaque poste suffit. Les mondes et les réglages d'un élève restent sur son poste.
- **Mis à jour au même endroit.** Le launcher vit en un seul exemplaire sur le partage : une mise à jour là-bas, et chaque poste a la nouvelle version à son ouverture suivante.

## Installer

### Ce qu'il faut

- **Des postes sous Windows 64 bits**, sur le réseau du collège. Rien ne s'y installe, à part un raccourci : les mondes et les réglages d'un élève restent dans son profil Windows.
- **Un dossier partagé** que tous les postes ouvrent, par exemple `\\SERVEUR\Horizon`. Le responsable écrit dedans, les élèves le lisent. Horizon Club s'installe une seule fois, là.
- **Internet, pour le responsable seulement** : pour télécharger les programmes et les fichiers du jeu, puis pour les mises à jour. Les élèves n'en ont pas besoin pour jouer.
- **Les fichiers du jeu.** Horizon Club ne fournit aucun fichier de Minecraft : `club-admin prepare` les prend sur Mojang, ou dans une installation de **Minecraft: Java Edition 26.3** lancée au moins une fois avec le launcher officiel.

### Les étapes

1. **Télécharger l'installateur.** Dans [Releases](../../releases), un seul fichier : `HorizonClubSetup.exe`.

2. **L'ouvrir dans le dossier du club.** Le poser dans le dossier partagé et l'ouvrir là (pour un essai, n'importe quel dossier de l'ordinateur convient). Il ne pose aucune question : il met en place `HorizonClub.exe` (ce que les postes ouvrent), le launcher dans `app\`, l'outil du responsable dans `admin\`, un `club.toml` modèle, `managed.txt`, et les dossiers `core\` et `online\`. Sa dernière ligne dit comment ça s'est terminé :
   - une bande **verte** : tout est en place, le jeu compris. Passe à l'étape 4 ;
   - une bande **jaune** : installé, mais le jeu manque. Continuer avec l'étape 3 ;
   - une bande **rouge** : ça n'a pas pu finir. Les lignes rouges disent pourquoi.

3. **Poser le jeu.** La release n'en contient aucun fichier : il se monte de deux morceaux, posés dans le dossier du club.

   - **Les programmes du jeu.** Sur GitHub, dans l'onglet *Actions* du dépôt, workflow « club core », prendre l'exécution réussie la plus récente et télécharger son archive `club-core-windows-x64`. La décompresser, puis, depuis le dossier du club :

     ```
     admin\club-admin.exe install-core --from <dossier décompressé>\club-<numéro>-<code>
     ```

     L'archive n'est gardée que 14 jours : le bouton « Run workflow » en reconstruit une en une heure environ.

   - **Les fichiers du jeu** (bibliothèques, ressources, sons), sur l'ordinateur du responsable :

     ```
     admin\club-admin.exe prepare --minecraft-dir "<dossier .minecraft>"
     ```

     ou, sans installation de Minecraft :

     ```
     admin\club-admin.exe prepare --download
     ```

     Compter deux à trois minutes. Il faut Java 25 : `prepare` le cherche sur l'ordinateur, puis le prend à Mojang ; `--java-home "<dossier de Java>"` le lui indique.

   Rouvrir alors `HorizonClubSetup.exe` : la bande est verte. Avec plusieurs builds de jeu dans `core\`, `prepare --tag <build>` dit lequel préparer.

4. **Régler le club.** Ouvrir `club.toml` : le nom du club, l'adresse de son serveur, ses réglages. Puis :

   ```
   admin\club-admin.exe sync
   ```

5. **Régler le partage**, pour que les élèves lisent tout et n'écrivent que dans `online\`. Sur le serveur de fichiers, avec les droits d'administrateur, dans le dossier que le partage montre :

   ```
   powershell -ExecutionPolicy Bypass -File setup-share.ps1 -Root D:\Horizon -Students "COLLEGE\Eleves" -Supervisor "COLLEGE\jdupont"
   ```

   Le script est dans le dépôt : [tools/school/setup-share.ps1](tools/school/setup-share.ps1). Le partage lui-même (son nom, qui peut l'ouvrir) se règle avec l'outil du serveur.

6. **Sur chaque poste.** Un raccourci sur le bureau vers `\\SERVEUR\Horizon\HorizonClub.exe` et, pour que les élèves puissent rejoindre les serveurs hébergés depuis la page Serveurs, deux règles de pare-feu. Avec les droits d'administrateur :

   ```
   powershell -ExecutionPolicy Bypass -File setup-pc.ps1 -Target "\\SERVEUR\Horizon\HorizonClub.exe"
   ```

   Le script est dans le dépôt : [tools/school/setup-pc.ps1](tools/school/setup-pc.ps1).

7. **Vérifier.** Depuis le dossier du club :

   ```
   admin\club-admin.exe check
   ```

   La bande verte dit « Le partage est prêt : un élève peut jouer ». Sinon, les lignes rouges disent ce qui bloque et quoi lancer.

Un élève ouvre le raccourci : son nom vient de sa session Windows, il n'a aucun compte à créer, et il joue.

### Mettre à jour

Une seule fois, dans le dossier du club :

- **Par le launcher** : à son ouverture, la session du responsable propose « Mettre à jour » quand une version plus récente est là.
- **Par l'installateur** : télécharger le nouveau `HorizonClubSetup.exe` et l'ouvrir dans le dossier. Il met le launcher à jour et garde le jeu.
- **Sans fenêtre** : `admin\club-admin.exe update`.

Chaque poste a la nouvelle version à son ouverture suivante. Le jeu, lui, se change avec `club-admin install-core` puis `club-admin set-version <build>`.

### En cas de problème

- `admin\club-admin.exe check` dit toujours où en est le dossier du club.
- Un jeu copé à la main met des minutes à démarrer au lieu de secondes : `club-admin data-file --tag <build>` réécrit le fichier qu'il attend.
- Un launcher qui plante laisse un rapport dans `%LOCALAPPDATA%\HorizonClub\launcher\crash-reports\`.

### Les fichiers d'une release

| Fichier | Rôle | Où sur le partage |
|---|---|---|
| `HorizonClubSetup.exe` | l'installateur : le seul à télécharger, à ouvrir dans le dossier du partage | il pose lui-même le reste |
| `HorizonClub.exe` | l'amorce : la cible du raccourci de chaque poste | racine |
| `HorizonClubLauncher.exe` | le launcher | `app\<version>\` |
| `club-admin.exe` | l'outil en ligne de commande du responsable | `admin\` |
| `SHA256SUMS.txt` | l'empreinte de chacun | avec eux |

Seul l'installateur se lance seul : `HorizonClub.exe` cherche `app\current.txt` à côté de lui, et `HorizonClubLauncher.exe` a besoin de `club.toml` et du jeu. C'est le dossier entier qui fait Horizon Club. Les cinq fichiers restent dans la release parce que la mise à jour du launcher va les chercher là.

Le détail de tout cela (construire, droits du partage, configuration) est dans **[docs/school-edition/README.md](docs/school-edition/README.md)**.

## Licence et mentions

Le code est sous **LGPL-3.0-or-later**, comme Horizon. Ce dépôt est un fork de [horizon-rust/horizon](https://github.com/horizon-rust/horizon) et en garde l'historique ; l'édition collège (le launcher, la règle du jeu `managed`, les outils de `tools/school/`) est décrite dans `docs/school-edition/`.

Aucun fichier de Minecraft n'est fourni ni compris dans ce dépôt : il faut une installation de **Minecraft: Java Edition**, dont le responsable du club prépare une fois les fichiers du jeu.

<sub>NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT. Minecraft is a trademark of Mojang Synergies AB.</sub>

<sub>Horizon Club est un projet indépendant et non officiel : le projet Horizon ne le soutient pas plus que Mojang ou Microsoft.</sub>
