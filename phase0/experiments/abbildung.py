"""Generate the study figure from the paired comparisons (requires Matplotlib)."""
import csv
from pathlib import Path
import sys
import matplotlib
matplotlib.use("Agg")
import matplotlib.pyplot as plt

root=Path(sys.argv[1])
with (root/"paarvergleiche.csv").open() as f:
    data={(r["reihe"],r["variante"]):r for r in csv.DictReader(f) if r["host"]=="elitedesk"}
items=[
    ("real-session","g20","Pytest-Sessions bündeln","57 SpecRoad-Tests · 1 gegen bis zu 20 je Prozess"),
    ("heavy-sync","ram","Worker-Dateien auf tmpfs schreiben","6 Tests · 64 synchronisierte Dateien pro Test"),
    ("factorial","c0w0p0e1","Python-Umgebung wiederverwenden","8 Tests · offline neu installieren gegen prüfen"),
    ("results-2097152","async","Ergebnisübertragung parallelisieren","9 Pflichtartefakte à 2 MiB · 1 gegen 3 offene Aufträge"),
    ("snapshot","disk","Disk-Codecache wiederverwenden","57 SpecRoad-Tests · gleiche Revision"),
    ("connection","mux","Bestehende SSH-Verbindung nutzen","24 kurze Tests · ein Test pro Transportblock"),
    ("replica-tier","ram","Warmen Codecache zusätzlich im RAM halten","57 SpecRoad-Tests · Disk und RAM vorgewärmt"),
]
fig,ax=plt.subplots(figsize=(11.2,5.3),constrained_layout=False)
fig.subplots_adjust(left=.48,right=.92,bottom=.15,top=.89)
fig.patch.set_facecolor("white")
ax.axvline(0,color="#6b7280",lw=1)
ax.set_axisbelow(True)
ax.grid(axis="x",color="#e2e7ea",lw=.8)
for i,(family,v,title,subtitle) in enumerate(items):
    y=len(items)-1-i
    d=data[family,v]
    median,lo,hi=[float(d[k+"_ersparnis_prozent"]) for k in ("median","min","max")]
    color="#15646b" if lo>0 else "#855222"
    ax.plot([lo,hi],[y,y],color=color,lw=2.2,solid_capstyle="round")
    ax.scatter([median],[y],s=48,facecolor=color,edgecolor="white",linewidth=.7,zorder=3)
    ax.text(max(hi,median)+2.1,y,f"{median:.1f} %".replace(".",","),va="center",fontsize=9,color="#28343b")
    ax.text(-.025,y+.12,title,transform=ax.get_yaxis_transform(),ha="right",va="center",fontsize=10,color="#172f37",weight="bold")
    ax.text(-.025,y-.18,subtitle,transform=ax.get_yaxis_transform(),ha="right",va="center",fontsize=8,color="#4b6269")
ax.set_ylim(-.6,len(items)-.4)
ax.set_xlim(-12,103);ax.set_xticks([0,20,40,60,80,100])
ax.set_yticks([])
ax.set_xlabel("Zeitersparnis gegenüber der jeweiligen Referenz (%)",fontsize=10)
ax.tick_params(axis="x",length=0,labelsize=9,colors="#42565c")
for spine in ax.spines.values():spine.set_visible(False)
fig.suptitle("Welche Maßnahmen auf den EliteDesks Zeit sparen",fontsize=16,x=.035,ha="left",y=.98,weight="bold",color="#142f36")
fig.text(.035,.022,"Punkt = Median gepaarter Änderungen. Linie = kleinster bis größter beobachteter Effekt. 5 Paare je Reihe, 12 beim RAM-Codecache.",fontsize=8,color="#42565c")
fig.savefig(root/"massnahmen.png",dpi=154,facecolor="white")
