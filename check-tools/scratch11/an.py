import sys,re,os,subprocess,json
sys.argv=['p','9.0'];sys.path.insert(0,'/mnt/project-files/release-2.2.8/woo11');import p
D='/tmp/r/an';T={}
def put(n,t):
    os.makedirs(f'{D}/{n}',exist_ok=True);i=0
    while m:=re.search(r'@SRC@(.*?)@END@',t,re.S):
        i+=1;open(f'{D}/{n}/inc{i}.tcl','w').write(m[1]);t=t[:m.start()]+f'source [file join [file dirname [info script]] inc{i}.tcl]\n'+t[m.end():]
    open(f'{D}/{n}/main.tcl','w').write(t);T[n]=t
for k in('src','import','path','srcproc','obj'):
    x=p.KI[k]
    if k=='src':x='@SRC@namespace ensemble configure info -map [dict merge [namespace ensemble configure info -map] {extra list}]\n@END@'
    if k=='obj':x='rename info i0\noo::class create I {method extra args {return i}}\nI create info\n'
    c='puts [info extra A]\n' if k!='path' else 'namespace eval z {puts [info extra A]}\n'
    put('plain-'+k,x+c);put('class-'+k,p.P[f'kinfo.{k}.class.{1 if k=="path" else 0}'])
put('sm-del','oo::class create C {self method f x {return $x}\nself deletemethod f}\nC f 1\n');put('sf-del','oo::class create C {self forward f list\nself deletemethod f}\nC f 1\n')
put('sm-ren','oo::class create C {self method f x {return $x}\nself renamemethod f q}\nC f 1\n');put('sf-ren','oo::class create C {self forward f list\nself renamemethod f q}\nC f 1\n')
put('if-del','oo::class create C {forward f list\ndeletemethod f}\nset o [C new]\n$o f 1\n');put('if-ren','oo::class create C {forward f list\nrenamemethod f q}\nset o [C new]\n$o f 1\n')
R={}
for b in('v227','p10q','p11v'):
    for f in json.loads(subprocess.run(['/home/user/bin/tcl-'+b,'diag','--json','--dialect','tcl9.0']+[f'{D}/{n}/main.tcl' for n in T],capture_output=True,text=True).stdout):R[f['file'].split('/')[-2],b]=','.join(x['code'] for x in f['diagnostics'] if x['code'] in('W001','W308','E002','E003'))
for n in T:print(f'{n:14}','runs ' if not subprocess.run([p.T,f'{D}/{n}/main.tcl'],capture_output=True).returncode else 'fails',*[f'{b}:{R.get((n,b),"")or"-"}' for b in('v227','p10q','p11v')])
