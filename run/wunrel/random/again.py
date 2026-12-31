"""The same rename asked in TIMES fresh servers: python3 again.py BUILD...   Folder of four unrelated programs from ../p.py (KIND=oo, first program t.0009), places of `cnt` in a/lib.tcl."""
import sys,os,collections,pathlib
from concurrent.futures import ThreadPoolExecutor
H=os.path.dirname(os.path.abspath(__file__));B=sys.argv[1:];os.environ['KIND']='oo';os.environ['N']='8';sys.argv=['p.py','x','8.6'];F=H+'/../p.py'
G={'__file__':F,'__name__':'p'};exec(compile(open(F).read().rsplit('main()',1)[0],F,'exec'),G)
ks=sorted(G['L'].P);i=ks.index(os.environ.get('FIRST','t.0009'))//4;pick=ks[i*4:i*4+4];fs={f'{d}/{f}':t for d,k in zip('abcd',pick) for f,t in G['L'].P[k][0].items()}
if os.environ.get('SAVE'):
    for f,t in fs.items():p=pathlib.Path(os.environ['SAVE'],f);p.parent.mkdir(parents=True,exist_ok=True);p.write_text(t)
for b in B:
    G['S']='/home/user/bin/tcl-lsp-server-'+b;n=int(os.environ.get('TIMES','8'))
    with ThreadPoolExecutor(3) as e:R=list(e.map(lambda _:G['rename'](fs,['a/lib.tcl'],[os.environ.get('WORD','cnt')]),range(n)))
    print('==',b,pick,n,'servers')
    for k in R[0]:
        c=collections.Counter(str(r[k])[:230] for r in R);print('  ',k,'SAME' if len(c)==1 else 'VARIES')
        if len(c)>1:[print('      ',m,'x',a) for a,m in c.most_common()]
