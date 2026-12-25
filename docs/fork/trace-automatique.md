# Tracé automatique (M3) : plan d'une page

**But.** Donner deux points ; la gaine ou le tuyau se pose tout seul, d'équerre avec le bâtiment, en contournant ce qui gêne à son altitude.

**Méthode.** Une fonction dans `crates/doc` (`Drawing::find_route`), sans interface : elle rend une ligne brisée. La commande `AUTOROUTE` la donne à `DUCTADD` ou `PIPEADD` :
coudes, piquages, étiquettes et dimensionnement sont ceux des tracés faits à la main.

1. Le tracé suit la direction dominante des murs du niveau.
2. Les lignes possibles passent par les deux points et juste à côté de chaque obstacle, au jeu demandé (50 mm au départ).
3. Le plus court chemin l'emporte, chaque coude et chaque mur percé comptant comme une longueur en plus (1,5 m et 2 m, **choix du logiciel**, réglables).
4. Entre deux coudes, il préfère garder deux largeurs de gaine : en dessous, les coudes n'ont pas la place.

**Ce qui est contourné**, s'il est à la même altitude : poutres, poteaux, unités, gaines, tuyaux, goulottes et chemins de câbles. **Les murs** se traversent, mais seulement en
face ; le tracé ne court jamais dedans. Ce qui n'a pas d'altitude ne peut pas être évité : la commande dit combien il y en a sur le passage.

Un mur plus bas que la gaine n'est pas traversé : elle passe au-dessus. Le détour ne dépasse pas la distance entre les deux points (5 m au moins).

**Quand il n'y a pas de passage**, rien n'est posé, et la commande donne les altitudes proches où il y en a un.

**Première partie (faite)** : un tracé à altitude constante, gaine ou tuyau.
**Suite possible** : changer d'altitude en route, plusieurs bouts d'un coup, choisir entre plusieurs tracés, passer par une trémie, goulottes, éviter les portes quand le tracé
est plus bas que leur linteau.

**Pour la 3D** : rien de nouveau à dessiner. `find_route` se lit telle quelle si la 3D veut proposer la commande.
