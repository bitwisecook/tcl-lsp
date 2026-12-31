"""Time of single renames on big files. python3 speed.py OUT SERVER... : same places on every build, builds take turns, median of ROUNDS (ms).
FILES: list of files, else the big TclOO, Snit and procedural files of Tcllib plus generated programs."""
import sys,os,re,time,pathlib,tempfile,json,statistics,random
W='/mnt/project-files/release-2.2.8';sys.path[:0]=[W+'/woren'];import renlib;import tcl_probe as T
T0='/tmp/steward/tcllib-src/modules/';G={}
def big(n,ns=False,ren=False):
    s=''
    for i in range(n):
        o=f'namespace eval n{i} {{}}\n' if ns else '';c=f'::n{i}::K' if ns else f'K{i}'
        s+=o+f'oo::class create {c} {{\n  variable cnt\n  method sum{i%7} {{a}} {{ set cnt $a; my inner; return $cnt }}\n  method inner {{}} {{ return 1 }}\n}}\nset o{i} [{c} new]\n$o{i} sum{i%7} 1\nproc mk{i} {{}} {{ return [{c} new] }}\n[mk{i}] inner\n'
        if ren and i%4==0:s+=f'rename {c} {c}x\n'
    return s
G={f'{k}-{n}':big(n,*a) for n in map(int,os.environ.get('GEN','25 50 100').split()) for k,a in {'gen':(),'ns':(True,),'ns-ren':(True,True)}.items()}
def places(t,name):
    r=random.Random(name);P=[]
    for kind,rx in {'method':r'(?m)^\s*(?:method|typemethod)\s+(\w+)','class':r'oo::class create\s+(?:::)?(?:\w+::)*(\w+)','call':r'(?m)^\s*(?:my|\$\w+)\s+(\w+)','var':r'(?m)^\s*variable\s+(\w+)','proc':r'(?m)^\s*proc\s+(?:::)?(?:\w+::)*(\w+)'}.items():
        m=[x for x in re.finditer(rx,t)];r.shuffle(m)
        for x in m[:int(os.environ.get('PER','2'))]:P.append((kind,x.start(1)))
    return P
def main():
    out,B=sys.argv[1],sys.argv[2:];F={}
    for f in os.environ.get('FILES','practcl/practcl.tcl clay/clay.tcl clay/build/test.tcl pt/pt_rdengine_oo.tcl snit/main2.tcl snit/validate.tcl comm/comm.tcl ldap/ldapx.tcl math/exact.tcl treeql/treeql85.tcl wip/wip2.tcl pt/pt_peg_container.tcl oometa/oometa.tcl').split():F[f]=open(T0+f,errors='replace').read()
    F.update(G);R=int(os.environ.get('ROUNDS','3'));D={}
    for f,t in F.items():
        P=places(t,f)
        for n in range(R):
            for b in (B if n%2==0 else B[::-1]):
                root=pathlib.Path(tempfile.mkdtemp());p=root/'main.tcl';p.write_text(t)
                with T.LspSession(root,pathlib.Path(b),300) as s:
                    u=s.open(p,'tcl9.0')
                    q=lambda off:{'line0':t.count('\n',0,off),'col0':off-(t.rfind('\n',0,off)+1)}
                    if P:T.op_rename(s,u,q(P[0][1]),'warmup0')
                    for k,off in P:
                        a=time.perf_counter();r=T.op_rename(s,u,q(off),'zfresh');D.setdefault((f,k,off),{}).setdefault(b,[]).append(((time.perf_counter()-a)*1000,'refused' if r.get('error') else len(r['locations'])))
        for (g,k,off),v in D.items():
            if g==f:print('%-26s %-7s %5d'%(f,k,t.count('\n',0,off)+1),*['%9.1f %-8s'%(statistics.median(x for x,_ in v[b]),v[b][0][1]) for b in B],flush=True)
    json.dump({'|'.join(map(str,k)):v for k,v in D.items()},open(out,'w'))
    for b in B:
        m=[statistics.median(x for x,_ in v[b]) for v in D.values()];print('== %s renames %d sum %.0f ms, median %.1f, slowest %.0f'%(os.path.basename(b),len(m),sum(m),statistics.median(m),max(m)))
main()
