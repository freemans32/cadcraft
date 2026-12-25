# Envoi groupé (D2)

Commande `ETRANSMIT` (menu Fichier, « Envoi groupé... ») : un seul `.zip` à envoyer, sans toucher au dessin ouvert.

- **Dedans** : le dessin tel qu'il est à l'écran, ses dessins en référence (et leurs propres références), ses images, ses fonds PDF, ses tables de styles de tracé, et un fichier `contenu.txt`.
- **Tout à plat** : les chemins du dessin envoyé deviennent des noms de fichiers. Il suffit d'extraire dans un dossier et d'ouvrir. Deux fichiers de même nom sont renommés (`logo-2.png`).
- **Manquants annoncés** avant d'écrire, et dans `contenu.txt`.
- **Polices** : listées. Leurs fichiers ne sont joints que si la case est cochée, car beaucoup de licences l'interdisent.
- **Sécurité** : un dessin reçu peut désigner n'importe quel fichier du PC comme « image ». Seul un fichier qui est vraiment une image, un PDF ou un dessin est joint. Les chemins du PC ne sont pas écrits dans `contenu.txt`.

## Limites

Un dessin en référence est joint tel quel : si deux fichiers qu'il utilise portent le même nom, l'un ne sera pas retrouvé (annoncé). Les tables de styles de tracé sont dans notre format, que les autres logiciels ne lisent pas. L'archive n'est pas compressée. Sur le web, les fichiers du PC ne se lisent pas : seul le dessin est joint.
