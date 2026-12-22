from statistics import median, quantiles
import subprocess,sys,random
from pathlib import Path
import os
os.chdir(Path(__file__).resolve().parent)
mode = "split" if "--split" in sys.argv else "fused"
counts = [1,50,500]
if '--summary-only' not in sys.argv:
    subprocess.run(['rustc','--edition=2024','-O','-C','target-cpu=native','--emit=asm='+mode+'.s,link='+mode,'origins.rs']+(['--cfg','split'] if mode=='split' else []),check=True)
    with open(mode+'.csv','w') as f:
        print('process,points_per_pair,variant,ns_per_1000_points',file=f)
        for i in range(36):
            f.write(subprocess.check_output(['./'+mode,str(i)],text=True))
            f.flush()
rows={}
for line in Path(mode+'.csv').read_text().splitlines()[1:]:
    i,n,v,t=line.split(',')
    rows[int(n),int(i),v]=float(t)
assert len(rows)==36*3*3
print('Medians in ns per 1000 points. Paired difference in percent relative to f64, with IQR and paired bootstrap 95% CI for median.')
rng=random.Random(555)
for n in counts:
    def column(v):return [rows[n,k,v] for k in range(36)]
    ref=column('f64')
    print('points per origin pair',n,'f64',round(median(ref),2))
    for v in ['checked','bounded']:
        val=column(v)
        ratio=[100*(a/b-1) for a,b in zip(val,ref)]
        boot=sorted(median(rng.choices(ratio,k=36)) for _ in range(10000))
        qs=quantiles(ratio,n=4,method='inclusive')
        print('  ',v,round(median(val),2),'paired %',round(median(ratio),2),'IQR',round(qs[0],2),round(qs[2],2),'CI',round(boot[249],2),round(boot[9749],2))
