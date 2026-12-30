"""check_warnings.py TCL CASEFILE [only]: '@@ id expect[;expect] [dialect]' then a script. expect: +CODE[:text] must be reported, -CODE[:text] must not."""
import sys,re,subprocess as S,os,concurrent.futures as C
import tempfile; TMP=tempfile.mkdtemp()
b,cf=sys.argv[1:3]; only=sys.argv[3] if len(sys.argv)>3 else ''
T=b
cases=[(m[1],m[2],m[3]) for m in re.finditer(r'^@@ (\S+) ([^\n]*)\n(.*?)(?=^@@ |\Z)',open(cf).read(),re.S|re.M) if only in m[1]]
def go(c):
    i,e,s=c; d='tcl8.6'
    if ' ' in e and e.split(' ')[-1][:3] in('tcl','iru','bpf','f5-'): e,d=e.rsplit(' ',1)
    p=f'{TMP}/{i}.tcl'; open(p,'w').write(s)
    o=S.run([T,'diag','--dialect',d,p],stdin=S.DEVNULL,capture_output=True,text=True,errors='replace'); L=[re.sub(r'^.*?\.tcl:','',l) for l in o.stdout.splitlines()]
    ok=True
    for x in e.split(';'):
        code,_,t=x[1:].partition(':'); hit=[l for l in L if (code in l) and (t in l)]
        if bool(hit)!=(x[0]=='+'): ok=False
    k=''
    if d.startswith('tcl'):
        try: r=S.run([f'tclsh{d[3:]}',p],stdin=S.DEVNULL,capture_output=True,text=True,errors='replace',timeout=10); k=(r.stdout+r.stderr)[:230].replace('\n',' / ')
        except Exception as x: k=str(x)[:50]
    return i,ok,e,L,k
with C.ThreadPoolExecutor(4) as x:
    for i,ok,e,L,k in x.map(go,cases):
        print(('ok   ' if ok else 'BAD  ')+i,e,'| tclsh:',k)
        if not ok or '-v' in sys.argv: print('       '+'\n       '.join(L))
