import subprocess,itertools,os,collections
os.makedirs('/tmp/r/q',exist_ok=True);os.chdir('/tmp/r/q')
L=['"010"','("010")','{010}','({010})','"0x1F"','("0x1F")','"1.0"','("1.0")','"1e3"','("1e3")','("08")','(010)','010','("7")']
S={'nest':'$x ? (0x1F) ? %s : 1 : 2','nestk':'$x ? 1 ? %s : 1 : 2','arm':'$x ? %s : 2','else':'$x ? 2 : %s','nestfwd':'$x ? (0x1F) ? %s : $b > !$b : 2','armfwd':'$x ? %s : $b','elsefwd':'!$x ? $b : %s','const':'1 ? %s : $x','andfwd':'$x && $b > 1 ? %s : $b','top':'%s'}
P={}
for (s,t),l,f in itertools.product(S.items(),L,('set b 08; ','set b 7; ')):
    P[f'{s}|{l}|{f}']='proc p {x} {%sset c [expr {%s}]; append c z; return $c}\nputs [catch {p 1} m]:$m\n'%(f,t%l)
K=sorted(P);F={}
for i,k in enumerate(K):F[k]=f'{i:03}.tcl';open(F[k],'w').write(f'# @@{i:03}@@\n'+P[k])
run=lambda f:subprocess.run(['tclsh8.6',f],capture_output=True,text=True).stdout
O={k:run(F[k]) for k in K}
for b in('v227','p3','p4q','p5c','p5f'):
    o=subprocess.run(['/home/user/bin/tcl-'+b,'opt','--dialect','tcl8.6']+[F[k] for k in K],capture_output=True,text=True).stdout
    D={}
    for part in o.split('# @@')[1:]:
        n=part[:3];open(n+'.o','w').write('# '+part[5:]);D[n]=part
    w=[k for k in K if run(F[k][:3]+'.o')!=O[k]]
    print(b,len(K),len(D),'wrong',len(w));
    for k in w[:14]:print('   ',k,O[k].strip(),run(F[k][:3]+'.o').strip(),[l for l in D[F[k][:3]].split('\n') if l.startswith('proc')])
