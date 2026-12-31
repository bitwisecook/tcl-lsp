"""W308 programs for the false forms known before 10: python3 w308.py VERSION BUILD...  Truth from tclsh: a warning on a program that runs is FALSE, a failing call without one is MISSED."""
import subprocess,sys,os,tempfile,re,collections,pathlib,json
V,B=sys.argv[1],sys.argv[2:];d=pathlib.Path(tempfile.mkdtemp());H=os.path.dirname(os.path.abspath(__file__))
subprocess.run([sys.executable,H+'/two_sets.py',str(d)],check=True)
C='oo::class create A {method onlya {} {return a}}\noo::class create B {method onlyb {} {return b}}\n'
P={}
for m in('onlya','onlyb'):
    for k,t in {'name':'set p mk\nproc $p {} {A new}\n','join':'proc m[string index k 0] {} {A new}\n','foreach':'foreach p {mk} {proc $p {} {A new}}\n','rename':'proc mk2 {} {A new}\nrename mk {}\nrename mk2 mk\n','renvar':'proc mk2 {} {A new}\nset p mk\nrename $p {}\nrename mk2 $p\n','eval':'eval {proc mk {} {A new}}\n','same':'proc mk {} {A new}\n','none':''}.items():
        P[f'proc-{k}-{m}']='proc mk {} {B new}\n'+t+f'set o [mk]\n$o {m}\n'
        P[f'procd-{k}-{m}']='proc mk {} {return [B new]}\n'+t+f'[mk] {m}\n'
    for k,t in {'destroy':'o1 destroy\nA create o1\n','var':'set o o1\n$o destroy\nA create $o\n','var2':'set o [B create o2]\n$o destroy\nA create $o\n','rename':'rename o1 {}\nA create o1\n','proc':'proc again {} {o1 destroy; A create o1}\nagain\n','procns':'proc again {n} {$n destroy; uplevel #0 [list A create $n]}\nagain o1\n','eval':'eval {o1 destroy; A create o1}\n','none':''}.items():
        u='o2' if k=='var2' else 'o1'
        P[f'obj-{k}-{m}']='B create o1\n'+t+f'{u} {m}\n';P[f'objv-{k}-{m}']='B create o1\nset q o1\n'+t.replace('set o o1','set o $q')+('$q' if k!='var2' else '$o')+f' {m}\n'
for k,t in P.items():(d/(k+'.tcl')).write_text(C+t)
F=sorted(d.glob('*.tcl'));T={f.name:subprocess.run(['tclsh'+V,str(f)],capture_output=True,text=True) for f in F}
bad={n for n,r in T.items() if 'unknown method' in r.stderr};other={n for n,r in T.items() if r.returncode and n not in bad}
print(len(F),'programs, fail with unknown method',len(bad),'fail otherwise',sorted(other)[:5])
for b in B:
    o=subprocess.run([os.environ.get('BIN','/home/user/bin')+'/tcl-'+b,'diag','--dialect','tcl'+V,*map(str,F)],capture_output=True,text=True).stdout
    w={os.path.basename(m) for m in re.findall(r'(?m)^(\S+?):\d+:\d+: \w+ +W308 ',o)};f=sorted(w-bad-other);m=sorted(bad-w)
    print('==',b,'W308 on',len(w),'FALSE',len(f),'MISSED',len(m));print('   false:',dict(collections.Counter(re.split(r'[-.]',x)[0]+'.'+re.split(r'[-.]',x)[-2] if '-' not in x else x.rsplit('-',1)[0] for x in f)));print('   missed:',m[:40])
