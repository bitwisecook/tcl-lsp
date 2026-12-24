"""Record or compare diagnostics and full rewrites over the corpus, in batches.
usage: corpus.py BIN OUT.json [BASE.json]"""
import sys,json,pathlib,subprocess,tempfile,concurrent.futures as cf
B,O=sys.argv[1:3]; root=pathlib.Path('/home/user/tcl-lsp')
fs=sorted(p for r in ('tmp/tcllib-2.0/modules','samples') for p in (root/r).rglob('*.tcl') if p.stat().st_size<120000)
fs.sort(key=lambda p:-p.stat().st_size)
def job(j):
    kind,f=j
    a=['diag','--json','--show-suppressed'] if kind=='diag' else ['opt','--profile','full']
    p=subprocess.run([B,*a,'--dialect','tcl8.6',str(f)],capture_output=True,text=True,errors='replace',timeout=300)
    return f'{kind}|{f.relative_to(root)}',[p.returncode,p.stdout]
with cf.ThreadPoolExecutor(4) as e: R=dict(e.map(job,[(k,f) for f in fs for k in('diag','opt')]))
json.dump(R,open(O,'w'))
print(len(fs),'files')
if len(sys.argv)>3:
    old=json.load(open(sys.argv[3])); bad=[k for k in R if R[k]!=old.get(k)]
    print(len(R)-len(bad),'same of',len(R))
    import difflib
    for k in bad:
        print('##',k); print('\n'.join(list(difflib.unified_diff(old[k][1].split('\n'),R[k][1].split('\n'),lineterm='',n=1))[:14]))
