# Revue de conformité documentaire : RECIPE v4.0

> **Version** 0.4 · **Statut** En relecture · **Date** 05/12/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** référent technique et référent protection des données à désigner

## 1. Portée

Revue du dépôt `docs/` par rapport à `Idea_To_Doc/RECIPE.md` v4.0 (29/11/2026), consulté
le 01/12/2026. Cette revue vérifie la présence, la cohérence interne et les liens ; elle ne
vaut ni validation par une personne indépendante, ni audit de conformité juridique, ni
certification normative.

## 2. Résumé

| Domaine | État | Éléments de preuve / blocage |
|---|---|---|
| Socle : product, requirements, architecture, security, design, testing | Présent | 12 documents socle recensés ; exigences et traçabilité dans SRS + matrice |
| En-têtes et statut | En-têtes RECIPE présents ; ADR au format ADR | Aucun statut **Validé** tant qu'un relecteur distinct n'a pas approuvé |
| Identifiants | Présents | REQ-SW, REQ-NF, RG et TEST ; contrôle croisé à refaire à chaque changement |
| Marque | Documents et SVG présents | Recherche d'antériorité, titularité, tests d'impression et lisibilité encore ouverts |
| UI/UX | Documents de conception présents | Recherche utilisateur et tests non réalisés ; les nouveaux fichiers sont protocoles/hypothèses |
| Son | 5 WAV + catalogue présents | Pas de moteur audio ; pas d'écoute comparative ni validation utilisateur |
| Objet physique / firmware | Non applicable | YAOR est un OS logiciel généraliste, sans matériel propre ni firmware produit |
| API HTTP / OpenAPI | Non applicable à la version actuelle | Pas d'API HTTP publique documentée ; API plugin non encore stabilisée |
| Sécurité juridique | Partielle | Textes du Burkina Faso et obligations à faire confirmer sur sources officielles par juriste |
| Tests / décision de livraison | Partielle | Rapport contient des PASS historiques et contrôles non exécutés ; QEMU v0.7 reste à confirmer |

## 3. Contrôles automatisés / reproductibles

Contrôles effectués le 05/12/2026 : 0 lien Markdown relatif mort ; JSON des tokens et du
catalogue sonore parsables ; 12/12 documents socle présents. `cargo check --workspace
--all-targets --offline` PASS et `cargo test --workspace --offline` PASS (206 tests,
32 suites, 0 échec), sur le commit `bca618d` avec le rootfs cible construit localement.
Sept avertissements viennent de Smithay vendored, aucun des crates YAOR. Les comptages
d'exigences et d'identifiants de test de la revue du 01/12 n'ont pas été refaits. Ces
résultats ne remplacent pas les tests QEMU ni ne transforment un résultat historique en
résultat courant.

## 4. Écarts à ne pas masquer

1. Le statut des documents reste Brouillon/En relecture jusqu'à revue extérieure.
2. Les données légales du Burkina Faso ne sont pas encore confirmées sur les textes officiels.
3. La restauration n'a pas fait l'objet d'un essai documenté.
4. Aucun test utilisateur réel ni test d'écoute n'a été mené.
5. Les assets sonores sont livrés mais pas intégrés à un moteur.
6. L'ISO v0.7 et le démarrage du bureau doivent être revalidés après les derniers commits.
7. Les caractéristiques du logo sont des spécifications de travail ; antériorité, droits et
   validation graphique indépendante restent ouverts.
8. `ext-idle-notify-v1`, `ext-session-lock-v1` et `ext-data-control-v1` sont exposés par le
   compositor, mais aucun client de verrouillage ou de veille n'est livré et leur
   interopérabilité n'a pas été validée en QEMU.

## 5. Actions de clôture

| Action | Responsable | Échéance |
|---|---|---|
| Relecture indépendante du socle et des ADR | Référent technique | Avant déclaration « documentation validée » |
| Relecture protection des données et sources légales officielles | Juriste/référent dédié | Avant distribution publique |
| Essai de restauration de `/var` et des données utilisateur | Mainteneur | Avant v1.0 |
| Campagne QEMU de l'ISO correspondant au commit courant | Mainteneur | Avant annonce de livraison |
| Tests UX avec consentement ; tests d'écoute avant intégration audio | Porteur du projet | Avant validation des modules concernés |
| Clarifier licence du dépôt et droits d'exploitation du logo | Porteur du projet | Avant publication des assets |

## 6. Décision de revue

**Conclusion :** la documentation est structurée selon RECIPE v4.0 et les lacunes rédactionnelles
connues ont été complétées lorsque les faits disponibles le permettaient. Elle n'est pas
« entièrement validée » : les actions du § 5 et les tests non exécutés demeurent des
conditions externes, à réaliser et consigner avant clôture formelle.
