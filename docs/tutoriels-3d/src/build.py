# Assemble les deux tutoriels, un seul moteur (tuto1.src.html) : python3 build.py <captures du 1> <captures du 2>
import base64,json,pathlib,re,subprocess,sys
here=pathlib.Path(__file__).parent
def images(name,folder,names,crop):
    out={}
    old=(here.parent/name).read_text(); kept=json.loads(re.search(r"const IMG=(\{.*?\});\n",old,re.S).group(1))
    for k in names.split():
        if not (pathlib.Path(folder)/f"S_{k}.png").exists(): out[k]=kept[k]; continue  # pas de nouvelle capture : garder l'image actuelle
        b=subprocess.run(["magick",pathlib.Path(folder)/f"S_{k}.png",*([] if k in ("terrasse","abords","charpente","facade","froid") else ["-crop",crop,"+repage"]),"-quality","82","webp:-"],capture_output=True,check=True).stdout
        out[k]="data:image/webp;base64,"+base64.b64encode(b).decode()
    return json.dumps(out)
def write(name,s,pics):
    assert s.count("/*IMAGES*/{}")==1; f=here.parent/name; f.write_text(s.replace("/*IMAGES*/{}",pics)); print(f,f.stat().st_size//1024,"Ko")
one=(here/"tuto1.src.html").read_text()
write("tuto-projet-de-zero.html",one,images("tuto-projet-de-zero.html",sys.argv[1],"murs cloisons ouvertures toit meubles ventil gaines appareils tuyaux elec terrasse abords","1285x945+20+50"))
# le 2 : memes outils de dessin, ses etapes, ses chiffres
steps=(here/"tuto2.steps.js").read_text()
for k,v in json.loads((here/"tuto2.chiffres.json").read_text()).items():
    assert "{"+k+"}" in steps,k; steps=steps.replace("{"+k+"}",v)
assert not re.search(r"\{N\d+e?\}",steps)
a,b=one.index("const ST=["),one.index("/* ---------- construction")
two=(one[:a]+steps+"\n"+one[b:]).replace("3804,2804,10.7,","3804,2804,10.6,").replace("Un projet de zéro</title>","Convertir un plan existant</title>").replace('const ME="t1",PH=[["Préparer","Set up"],["Bâtir","Build"],["Équiper","Equip"]','const ME="t2",PH=[["Préparer","Set up"],["Convertir","Convert"],["Compléter","Complete"]')
assert 'ME="t2"' in two and "3804,2804,10.6," in two
write("tuto-convertir-un-plan.html",two,images("tuto-convertir-un-plan.html",sys.argv[2],"converti relu locaux toit2 reseaux final","1285x945+20+50"))
# le 3 : memes outils de dessin, une etape par ouvrage
three=(one[:a]+(here/"tuto3.steps.js").read_text()+"\n"+one[b:]).replace("Un projet de zéro</title>","Autres ouvrages</title>")
three=re.sub(r'const ME="t1",PH=\[.*?\]\];','const ME="t3",PH=[["Charpente","Roof frame"],["Façade","Façade"],["Froid","Cold"]];',three)
assert 'ME="t3"' in three
if not (here.parent/"tuto-autres-ouvrages.html").exists(): (here.parent/"tuto-autres-ouvrages.html").write_text("const IMG={};\n")
write("tuto-autres-ouvrages.html",three,images("tuto-autres-ouvrages.html",sys.argv[1],"charpente facade froid","1285x945+20+50"))
# la page d'accueil : une carte par tutoriel, avec une de ses vues 3D en petit
s=(here/"index.src.html").read_text()
for slot,page,key in (("{i1}","tuto-projet-de-zero","abords"),("{i2}","tuto-convertir-un-plan","final"),("{i3}","tuto-autres-ouvrages","charpente")):
    data=json.loads(re.search(r"const IMG=(\{.*?\});\n",(here.parent/f"{page}.html").read_text(),re.S).group(1))[key].split(",")[1]
    small=subprocess.run(["magick","webp:-","-resize","640x480^","-gravity","center","-extent","640x480","-quality","80","webp:-"],input=base64.b64decode(data),capture_output=True,check=True).stdout
    s=s.replace(slot,"data:image/webp;base64,"+base64.b64encode(small).decode())
(here.parent/"index.html").write_text(s)
