# Principes de conception : YAOR OS

> **Version** 0.1 · **Statut** Brouillon · **Dernière mise à jour** 29/11/2026
> **Responsable** mainteneur du dépôt · **Relecteurs** à désigner
> **Vérifié le** — · **Périmètre** —

Ces principes arbitrent les désaccords de conception. Chacun permet de **refuser** au
moins une proposition. Aucun ne prime sur la sécurité, la loi ou une exigence validée.

1. **Réutiliser avant de construire.** Un composant existant adapté est préféré à un
   développement interne. *Refuse* : réécrire un terminal complet quand un émulateur
   mature peut être intégré.
2. **Un seul fournisseur par besoin.** Un composant retenu remplace son homologue, il ne
   cohabite pas avec lui. *Refuse* : embarquer deux démons réseau « au cas où ».
3. **La configuration est la source de vérité.** Un comportement modifiable se règle par
   fichier, pas par code ou par état caché. *Refuse* : un réglage de thème stocké
   uniquement en mémoire.
4. **Un seul chemin d'écriture.** CLI et interface graphique écrivent le même fichier par
   le même code. *Refuse* : deux formats de thème concurrents.
5. **Le CPU est la référence, le GPU une accélération.** Le rendu logiciel doit rester
   correct et disponible ; le GPU s'y ajoute sans le remplacer. *Refuse* : un bureau qui
   exige un GPU pour démarrer.
6. **Aucun repli silencieux.** Une fonction indisponible est masquée ou signalée, jamais
   remplacée par un comportement différent sans trace. *Refuse* : un volume affiché alors
   qu'aucun mixer n'existe.
7. **La matière sert la lisibilité.** Le verre, les ombres et les animations ne doivent
   jamais dégrader le contraste du texte ni la lisibilité en petit corps. *Refuse* : un
   flou qui rend le texte gris sur gris.
8. **Une identité, pas un habillage.** La palette, la typographie et les icônes sont
   définies une fois et partagées par tous les composants. *Refuse* : une couleur
   d'accent propre à chaque outil.
9. **La mémoire est une exigence.** Une surface plein écran n'est pas un moyen acceptable
   d'afficher une carte de 600 px. *Refuse* : un tampon 1920×1080 pour une notification.
10. **Documenter ce qui est mesuré.** Une performance, une couleur ou un résultat d'essai
    s'appuie sur une mesure ou une source ; sinon la valeur est `À DÉFINIR`. *Refuse* :
    un pourcentage de gain sans protocole de mesure.
