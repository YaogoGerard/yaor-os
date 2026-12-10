# Revue de conformité documentaire : RECIPE v4.0

> **Version** 0.10 · **Statut** En relecture · **Dernière mise à jour** 10/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** référent technique et référent protection des données à désigner
> **Vérifié le** — · **Périmètre** —

## 1. Portée

Revue du dépôt `docs/` par rapport à `Idea_To_Doc/RECIPE.md` v4.0 (29/11/2026), consulté
le 01/12/2026. Cette revue vérifie la présence, la cohérence interne et les liens ; elle ne
vaut ni validation par une personne indépendante, ni audit de conformité juridique, ni
certification normative.

## 2. Résumé

| Domaine | État | Éléments de preuve / blocage |
|---|---|---|
| Socle : product, requirements, architecture, security, design, testing | Présent | 12 documents socle recensés ; exigences et traçabilité dans SRS + matrice |
| En-têtes et statut | **Complets au sens de l'outil officiel** : les 111 documents portent l'en-tête attendu (7 champs standard, ou format ADR `Statut`/`Date`) ; le gabarit `00-template.md` conserve ses placeholders ; « Vérifié le — » et « Périmètre — » restent admis pour un Brouillon ; dates d'ADR en `JJ/MM/AAAA` | Aucun statut **Validé** tant qu'un relecteur distinct n'a pas approuvé |
| Identifiants | Présents | REQ-SW, REQ-NF, RG et TEST ; contrôle croisé à refaire à chaque changement |
| Marque | Documents et SVG présents | Recherche d'antériorité, titularité, tests d'impression et lisibilité encore ouverts |
| UI/UX | Documents de conception présents | Recherche utilisateur et tests non réalisés ; les nouveaux fichiers sont protocoles/hypothèses |
| Son | 5 WAV + catalogue présents | Pas de moteur audio ; pas d'écoute comparative ni validation utilisateur |
| Objet physique / firmware | Non applicable | YAOR est un OS logiciel généraliste, sans matériel propre ni firmware produit |
| API HTTP / OpenAPI | Non applicable à la version actuelle | Pas d'API HTTP publique documentée ; API plugin non encore stabilisée |
| Sécurité juridique et approvisionnement | Partielle | Cadre légal à confirmer ; REQ-SW-022 exige une ISO distribuée signée mais la clé et la garde de publication ne sont pas opérationnelles |
| Tests / décision de livraison | Partielle | Rapport contient des PASS historiques et contrôles non exécutés ; QEMU v0.7 reste à confirmer |

## 3. Contrôles automatisés / reproductibles

Contrôles documentaires effectués le 06/12/2026 : 0 lien Markdown relatif mort ; JSON des
tokens et du catalogue sonore parsables ; 12/12 documents socle présents. Nommage partie 12
conforme depuis la renumérotation du 06/12/2026 (dossiers `01-` à `08-` et `10-`, annexes
`11-adr/`, `12-contributing/`, `99-review.md`, index `00-index.md`, gabarit
`00-template.md` ; noms `ADR-xxx-…` conservés) ; 0 chemin ancien restant dans `docs/` et
le `README.md` racine. Les comptages ont été refaits :
47 exigences `REQ-SW`/`REQ-NF`, 7 exigences `HRS-HW` et 47 cas `TEST` définis par titre.
Chaque exigence est reliée à au moins un test dans `traceability.md` ; les identifiants
REQ/HRS de la matrice et les identifiants TEST cités par celle-ci ont tous une définition.
`cargo check --workspace --all-targets --offline` PASS et `cargo test
--workspace --offline` PASS le 05/12/2026 (206 tests, 32 suites, 0 échec), sur le commit `bca618d` avec
le rootfs cible construit localement. Sept avertissements viennent de Smithay vendored,
aucun des crates YAOR. Ces résultats ne remplacent pas les tests QEMU ni ne transforment
un résultat historique en résultat courant.

`python3 tools/check_docs.py docs/` (outillage RECIPE) : **50 erreurs**, toutes des
identifiants `TEST` comptés « définis 2 fois » dans `02-test-cases.md` (tableau
récapitulatif + sections détaillées ; certains identifiants y apparaissent trois fois).
La passe d'en-têtes du 06/12/2026 a ajouté « Dernière mise à jour », « Vérifié le » et
« Périmètre » aux 111 documents (le gabarit `11-adr/00-template.md` garde ses
placeholders), converti les dates des 33 ADR en `JJ/MM/AAAA` et canonisé le statut
d'ADR-012 ; la renumérotation avait déjà ramené le total de 1 126 à 327 erreurs. L'identifiant de test inexistant cité dans `02-commits.md` a été corrigé
dans la foulée (renvoi vers `TEST-SEC-001`, étape 1).

## 4. Écarts à ne pas masquer

1. Le statut des documents reste Brouillon/En relecture jusqu'à revue extérieure.
2. Les données légales du Burkina Faso ne sont pas encore confirmées sur les textes officiels.
3. La restauration n'a pas fait l'objet d'un essai documenté.
4. Aucun test utilisateur réel ni test d'écoute n'a été mené.
5. Les assets sonores sont livrés mais pas intégrés à un moteur.
6. L'ISO v0.7 et le démarrage du bureau sont revalidés en QEMU le 10/12/2026 sur
   `9877368a…` (rapport § 4d) ; la validation matérielle réelle reste hors QEMU (E-08).
7. Les caractéristiques du logo sont des spécifications de travail ; antériorité, droits et
   validation graphique indépendante restent ouverts.
8. `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` sont exposés par le
   compositor, mais aucun client de verrouillage ou de veille n'est livré et leur
   interopérabilité n'a pas été validée en QEMU.
9. Clos le 10/12/2026 : REQ-SW-030 a été révisée (ADR-031, amendement n° 11) — le lanceur
   couvre la recherche d'applications ; le calcul et `> commande` sortent du périmètre
   (besoin non démontré, coût mémoire d'un lanceur à plugins non mesuré). `anyrun` reste
   l'option `[clients] launcher` si le besoin réapparaît.
10. `REQ-SW-022` exige la signature des ISO distribuées, mais `scripts/06_make_iso.sh` signe
    seulement si `YAOR_GPG_KEY` est défini et ne bloque pas une publication sans signature.
    La clé et la garde de release ne sont pas définies ; `TEST-SEC-001` ne peut pas être
    déclaré PASS pour la signature tant que la chaîne n'est pas configurée et vérifiée.
    Les images sysupdate ont en plus `Verify=no` : leur digest est contrôlé, pas la
    signature GPG du manifeste. La clé publique n'est pas provisionnée et la vérification
    de signature n'a donc pas été activée ni validée (ADR-007).
11. Hors périmètre documentaire (code, non corrigé ici) : des commentaires contiennent les
    mêmes inexactitudes que celles relevées dans la doc — `components/yaor-config/default.toml`
    (commentaire obsolète) et `config/rootfs/etc/sysupdate.d/*.transfer` (« SHA256SUMS.asc »
    alors que sysupdate 262 attend `SHA256SUMS.gpg`). À corriger dans une passe code.
12. En-têtes conformes depuis le 06/12/2026 : les 111 documents portent l'en-tête attendu
    (7 champs standard, ou format ADR `Statut`/`Date`), le gabarit garde ses placeholders,
    les dates des 33 ADR sont en `JJ/MM/AAAA` et le statut d'ADR-012 est canonique. Les
    documents encore « En relecture » portent aussi `Vérifié le —` faute de vérification
    de contenu indépendante. Reste la double définition des 47 identifiants `TEST` (tableau
    récapitulatif + sections détaillées), qui produit 50 erreurs du checker. Aucune de
    ces erreurs ne bloque un statut Brouillon/En relecture, mais la checklist RECIPE exige
    un checker sans erreur.

## 5. Actions de clôture

| Action | Responsable | Échéance |
|---|---|---|
| Relecture indépendante du socle et des ADR | Référent technique | Avant déclaration « documentation validée » |
| Arbitrer la double définition des identifiants `TEST` (tableau récapitulatif + sections détaillées de `02-test-cases.md`) | Mainteneur | Avant de viser un checker sans erreur |
| Relecture protection des données et sources légales officielles | Juriste/référent dédié | Avant distribution publique |
| Définir la clé et la garde de publication, puis vérifier une ISO signée | Mainteneur | Avant toute distribution |
| Provisionner le trousseau `import-pubring` et tester la vérification de bout en bout (`Verify=yes`, défaut sysupdate 262) ; prévoir la vérification par signature dans `yaor-install` (refuse `Verify=signature` en v0.2) | Mainteneur | Avant activation de la vérification des mises à jour |
| Essai de restauration de `/var` et des données utilisateur | Mainteneur | Avant v1.0 |
| Campagne QEMU de l'ISO correspondant au commit courant | Mainteneur | Avant annonce de livraison |
| Tests UX avec consentement ; tests d'écoute avant intégration audio | Porteur du projet | Avant validation des modules concernés |
| Clarifier licence du dépôt et droits d'exploitation du logo | Porteur du projet | Avant publication des assets |

## 6. Décision de revue

**Conclusion :** la documentation est structurée selon RECIPE v4.0 et les lacunes rédactionnelles
connues ont été complétées lorsque les faits disponibles le permettaient. Elle n'est pas
« entièrement validée » : les actions du § 5 et les tests non exécutés demeurent des
conditions externes, à réaliser et consigner avant clôture formelle.
