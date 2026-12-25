# Références : normes et textes cités par le code

> Fichier du fork (branche `perso`), tiré des citations du code (`grep` des sigles dans `crates/` et `apps/`). Il dit **où** chaque référence sert, pas ce qu'elle contient : aucune norme n'est copiée ici (clean room). Le titre n'est donné que quand je suis sûr de l'identification ; le reste est marqué « à confirmer ». Les valeurs calculées par CADCraft sont des **estimations à vérifier** par le bureau d'études.

## Thermique et bilan de déperditions

| Référence | Édition | Sert à | Où |
|---|---|---|---|
| NF EN 12831-1 | juillet 2017 (complément NF P 52-612/CN : décembre 2010), non lue | méthode des déperditions de base par local (Uw des fenêtres, portes) | `ventilation/heat_load.rs` |
| NF EN ISO 10077-1 | à confirmer | Uw d'une fenêtre à partir du vitrage, du cadre et de l'intercalaire | `heat_load.rs` |
| NF EN ISO 10456 | à confirmer | conductivités et résistances usuelles des matériaux | `heat_load.rs` |
| Règles Th-U | à confirmer | valeurs usuelles de U des parois (à vérifier face au bilan d'un bureau d'études) | `heat_load.rs` |
| NF EN 442 | à confirmer | puissance d'un émetteur selon l'écart de température (ΔT / 50)^1,3 | `heat_load.rs` |
| NF EN 1264 | à confirmer | température de surface maximale d'un plancher chauffant | `heat_load.rs` |
| Règles Th-Bât, fascicule « Matériaux » (§ 2.7.3.2, 2.8 et 2.9.1.1) | 20/12/2017, lu en partie | conductivités du bitume, du gravier, de l'acier et du béton des couches de dalle | `heat_load.rs` |
| Règles Th-Bât, fascicule « Généralités » (§ 3.2, tableau I) | 20/12/2017, lu en partie | résistances superficielles d'un plancher et d'une toiture | `slab_style.rs`, `heat_load.rs` |
| Arrêté du 31 mars 2021 (méthode 3CL-DPE 2021), annexe 1, § 3.2.2 | 31/03/2021, tableaux lus | plancher bas sur terre-plein, vide sanitaire ou sous-sol non chauffé : Ue à la place de Upb, selon 2S/P (tableaux relus le 24 décembre 2026) | `ventilation/ground_floor.rs` |
| Arrêté du 31 mars 2021 (méthode 3CL-DPE 2021), annexe 1, § 3.3.2 | 31/03/2021, tableaux lus | Uw d'une fenêtre battante en bois ; les menuiseries mixtes bois métal prennent les valeurs du bois. Le Uf d'un cadre en bois n'a pas été trouvé dans une source publique : la méthode détaillée garde alors la valeur du tableau | `heat_load.rs` |
| Arrêté du 31 mars 2021 (méthode 3CL-DPE 2021) | 31/03/2021, lu en partie | ponts thermiques et G par défaut (estimations) | `heat_load.rs`, textes de l'interface |
| Arrêté du 26 octobre 2010 | 26/10/2010, annexe I non lue : comparée le 25/12/2026 à une table publiée (95 départements sur 96 pareils ; Ardèche : H2d ici, H2c là, à vérifier sur Légifrance ; les calculs ne séparent que H1, H2 et H3) | zones climatiques (H1a … H3) de la carte de France | carte des départements |

## Ventilation et conduits

| Référence | Édition | Sert à | Où |
|---|---|---|---|
| Arrêté du 24 mars 1982 | 24/03/1982 modifié le 28/10/1983 ; texte non accessible en ligne, débits recoupés le 25/12/2026 avec des sources publiques | débits d'air des logements (à confirmer : citation dans le journal seulement) | débits par pièce |
| NF EN 12237 | à confirmer | conduits circulaires (à confirmer son usage exact) | métré des gaines |
| NF EN 1507 | à confirmer | conduits rectangulaires (à confirmer son usage exact) | métré des gaines |
| NF X 08-100 | à confirmer | couleurs conventionnelles des tuyauteries et des gaines (très utilisée) | `convention.rs`, `pipe.rs`, `building.rs` |
| ISO 14726 | à confirmer | bandes d'identification des fluides des tuyauteries (à confirmer le titre exact) | `pipe.rs`, `convention.rs` |

## Frigorifique, plomberie, chauffage

| Référence | Édition | Sert à | Où |
|---|---|---|---|
| NF EN 378-1, annexe C | NF EN 378-1+A1, octobre 2020 (révision en projet), non lue | charge de frigorigène d'une installation au regard des locaux desservis | `refrigerant_charge.rs` |
| NF EN 81-20 et NF EN 81-70 | à confirmer, non lues | 75 kg par personne, cabine et porte pour un fauteuil roulant | `elevator.rs` |
| NF EN 12845 | à confirmer, non lue | surface et écarts des sprinklers par risque | `sprinkler.rs` |
| NF DTU 61.1 P7 | décembre 2008, non lu | perte de pression admise dans une installation de gaz (1 mbar au départ, à confirmer) | `hvac/gas.rs` |
| DTU 60.11 | août 2013, non lu | diamètres d'évacuation et débits de base usuels des appareils sanitaires | `sanitary.rs` |
| NF DTU 60.11 P1-1 | août 2013, non lu | simultanéité des appareils : 0,8 / √(n − 1), publiée pour plus de 5 appareils ; 1,5 m/s dans les colonnes, 2 m/s en sous-sol (lu dans des documents publics qui la citent, texte de la norme non relu : à vérifier) | `hvac/plumbing.rs` |
| NF DTU 60.11 P2 et NF EN 12056-2 | août 2013 ; EN 12056-2 à confirmer ; non lus | évacuations : Qww = K √ΣDU, unités par appareil (tableau 1), K selon l'usage (tableau 4), branchements (tableau 5), chutes (tableau 7), collecteurs à demi pleins (tableau 8) (même réserve) | `hvac/plumbing.rs`, `pipe_network/plumbing.rs` |
| EN ISO 15875 (PER), EN 12201 (PE), EN 1057 (cuivre), EN ISO 21003 (multicouche) | à confirmer | diamètres extérieurs et épaisseurs usuels des tubes, arrondis ; textes non lus, à confirmer | `hvac/plumbing.rs`, `hvac/pipe.rs` |
| ISO 6708 / ISO 4200 | à confirmer | diamètre nominal et diamètre extérieur des tuyaux d'acier | `pipe.rs` |
| EN 10365 / EN 10034 | à confirmer | profils IPE, HEA, HEB, UPN | `steel.rs` |

## Électricité, éclairage, sécurité

| Référence | Édition | Sert à | Où |
|---|---|---|---|
| NF C 15-100 (art. 524 en particulier) | série d’août 2024 (partie 1 : 2e tirage, octobre 2026), non lue ; le code cite l’article 524 de l’édition de 2002 | installation basse tension, section minimale des conducteurs | `elec_circuits.rs`, palette Électricité |
| Guide UTE C 15-105 (juillet 2003), tableau GA et C.2.3.10 | juillet 2003, cité par une publication | résistivité au plus petit court-circuit derrière un disjoncteur (23 cuivre, 37 aluminium, soit 1,25 fois celle à 20 °C ; fusible : 28 et 44), longueur maximale protégée. L'édition en vigueur n'a pas été lue | `electrical.rs` |
| IEC 60909 | à confirmer | courants de court-circuit (facteur de tension maximal et minimal) | `electrical.rs` |
| IEC 60898 | à confirmer | courbe de déclenchement magnétique des disjoncteurs | `electrical.rs` |
| NF EN 1838 | à confirmer | éclairage de secours (niveaux et autonomie : à vérifier par le concepteur) | `elec.rs`, `elec_report.rs` |
| Arrêté du 14 décembre 2011 | 14/12/2011, articles 2 à 9 lus le 25/12/2026 | éclairage de sécurité des lieux de travail (application de R4227-14) : 20 personnes, 15 m entre deux blocs ; 100 personnes et plus d'une pour 10 m², deux blocs, 5 lm/m², quatre fois la hauteur | `emergency.rs`, `elec.rs` |
| Code du travail R4215, R4223-4, R4226, R4227 | en vigueur ; R4212-6, R4222-6, R4223-4 et R4227-14 lus le 25/12/2026, valeurs identiques aux nôtres | cadre retenu : tertiaire non public (lieux de travail) | `docs/fork/electricite-normes.md` |
| Arrêté du 26 décembre 2011 | à confirmer | vérifications électriques (citation dans le journal ; à confirmer) | `docs/fork/electricite-normes.md` |
| Arrêté du 25 juin 1980, du 5 août 1992 | à confirmer | règles des ERP, éclairage de sécurité des lieux de travail (écartés du cadre ou à vérifier) | `docs/fork/electricite-normes.md` |
| NF C 14-100, NF C 13-100, NF C 18-510, NF EN 62305, NF EN 12464-1, NF C 71-800 | à confirmer | citées dans les notes de recherche ; **non vérifiées**, à confirmer avant de s'y fier | `docs/fork/electricite-normes.md` |

## Dessin et échange de fichiers

| Référence | Édition | Sert à | Où |
|---|---|---|---|
| ISO 16739-1 (IFC4) | IFC4 ADD2 TC1, lu | export BIM des murs, ouvertures, pièces et gaines ; champs photovoltaïques en `IfcSolarDevice` SOLARPANEL et onduleurs en `IfcTransformer` INVERTER (vérifiés dans IFC4 ADD2 TC1) | `io/ifc.rs` |
| ISO 32000 / ISO 32000-1 | à confirmer | lecture des PDF (encodage des textes, calques) | `io/pdf_layers.rs`, `pdf_underlay.rs` |
| ISO 216 | à confirmer | formats de papier | `paper.rs` |
| ISO 3098, ISO 128-2 | ISO 128-2:2022 ; ISO 3098 à confirmer | écriture et traits normalisés (ISO 128-20 est annulée, remplacée par ISO 128-2:2022) | `docs/fork/journal.md` (rien codé) |
| NF EN ISO 13567 | à confirmer | organisation des calques de dessin | citée, à confirmer son usage |
| ISO 15924 | à confirmer | codes des écritures (polices) | `fonts`, thème |
| ISO 8601 | à confirmer | dates des crédits | `credits.rs` |
| Å. Melinder, *Properties of Secondary Working Fluids for Indirect Systems*, Institut international du froid, 2010 (coefficients repris de CoolProp, licence MIT) | 2010 | densité, viscosité, chaleur massique et point de gel de l'eau glycolée | `hvac/src/glycol.rs` |
| Planchers chauffants : notice de pose publiée par un fabricant (2020, cite le NF DTU 65.14), dossier d'étude d'un fabricant de tube (cite la NF EN 1264-4), article de congrès Modelica (cite l'EN 1264-3:2020), page de la FFB sur le NF DTU 65.14. **Les normes elles-mêmes n'ont pas été lues : à confirmer** | NF DTU 65.14 : juillet 2023 ; NF EN 1264 : à confirmer ; non lus | tube à 50 mm au moins des parois et des appareils fixes, 200 mm des cheminées, boucle de 120 m et 250 mbar au plus, sol à 29 °C au plus ; tout se règle, sauf les 29 °C | `floor_path.rs`, `floor_layout.rs`, `hvac/src/underfloor.rs` |
| Guides publiés de fabricants (vases à membrane, méthode de la NF EN 12828 annexe D) et directives Buildwise sur les vases d'expansion | à confirmer | volume du vase, réserve de 0,5 % et 3 l, 0,3 bar au-dessus de la hauteur d'eau, 0,5 bar ou 10 % sous la soupape (la norme elle-même n'a pas été lue : à confirmer) | `hvac/src/vessel.rs` |

Les valeurs tirées de normes payantes, avec la place où les contrôler : [`valeurs-a-controler.md`](valeurs-a-controler.md).

## À faire pour crédibiliser

1. Confirmer les références marquées « à confirmer » et retirer celles qui ne servent à rien.
2. Faire relire les valeurs calculées (déperditions, courts-circuits, débits) par un bureau d'études, avec un bilan de comparaison.
3. Ne citer dans l'interface que ce que le code applique vraiment.
