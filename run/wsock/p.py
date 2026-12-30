# p.py new old...: data and values that come from a socket, on their way to eval, exec, open, puts and expr; which T1xx each build gives
import sys,subprocess,os,re,itertools,collections
B=sys.argv[1:];os.makedirs('t',exist_ok=True)
O={'cli':'set s [socket example.com 80]','async':'set s [socket -async example.com 80]','tls':'set s [tls::socket example.com 443]'}
G={'gets':'gets $s x','getsr':'set x [gets $s]','read':'set x [read $s]','readn':'set x [read $s 10]','chr':'set x [chan read $s]','chg':'chan gets $s x','whg':'while {[gets $s x] >= 0} {%s}','whe':'while {![eof $s]} {gets $s x; %s}','peer':'set x [fconfigure $s -peername]','sock':'set x [fconfigure $s -sockname]','cpeer':'set x [chan configure $s -peername]','csock':'set x [chan configure $s -sockname]','all':'set x [fconfigure $s]','peer0':'set x [lindex [fconfigure $s -peername] 0]','peer1':'lassign [fconfigure $s -peername] a x p','err':'set x [fconfigure $s -error]','self':'set x $s'}
K={'eval':'eval $x','evalc':'eval cmd $x','exec':'exec $x','exec2':'exec ls $x','open':'open $x','openp':'open "|$x"','openf':'open /log/$x w','puts':'puts $x','expr':'expr $x','exprb':'expr {$x + 1}','subst':'subst $x','up':'uplevel #0 $x','src':'source $x','file':'file delete $x','regexp':'regexp $x abc','sock':'socket $x 80'}
P={}
for (o,a),(g,b),(k,c) in itertools.product(O.items(),G.items(),K.items()):
    t=b.replace('%s',c) if '%s' in b else b+'\n'+c
    P[f'{o}.{g}.{k}.top']=a+'\n'+t+'\n'
    if o=='cli':P[f'{o}.{g}.{k}.proc']='proc p {} {\n'+a+'\n'+t+'\n}\np\n';P[f'{o}.{g}.{k}.arg']='proc h {s} {\n'+t+'\n}\n'+a+'\nh $s\n';P[f'{o}.{g}.{k}.ev']='proc h {s} {\n'+t+'\n}\n'+a+'\nfileevent $s readable [list h $s]\n'
for g,b in G.items():
    for k,c in K.items():
        t=b.replace('%s',c) if '%s' in b else b+'\n'+c;P[f'srv.{g}.{k}']='proc acc {s addr port} {\n'+t+'\n}\nsocket -server acc 8080\nvwait forever\n'
        P[f'srvl.{g}.{k}']='proc acc {tag s addr port} {\n'+t+'\n}\nsocket -server [list acc a] 8080\nvwait forever\n'
for v in('s','addr','port'):
    for k,c in K.items():
        c=c.replace('$x','$'+v);P[f'srv.arg-{v}.{k}']='proc acc {s addr port} {\n'+c+'\n}\nsocket -server acc 8080\nvwait forever\n';P[f'srvl.arg-{v}.{k}']='proc acc {tag s addr port} {\n'+c+'\n}\nsocket -server [list acc a] 8080\nvwait forever\n'
        P[f'srvm.arg-{v}.{k}']='proc acc {s addr port} {\n'+c+'\n}\nsocket -server acc -myaddr localhost 8080\nvwait forever\n';P[f'srva.arg-{v}.{k}']='socket -server {apply {{s addr port} {\n'+c+'\n}}} 8080\nvwait forever\n'
F={}
for i,k in enumerate(P):F[f't/{i:05}.tcl']=k;open(f't/{i:05}.tcl','w').write(P[k])
D={}
for b in B:
    D[b]=collections.defaultdict(set);L=list(F)
    for j in range(0,len(L),300):
        r=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl8.6']+L[j:j+300],capture_output=True,text=True);assert 'diagnostics=' in r.stderr
        for m in re.finditer(r"(t/\d+\.tcl):\d+:\d+: \w+ +(T\d+) +(.*)",r.stdout):D[b][F[m[1]]].add((m[2],re.sub(r'(variable \S+).*',r'\1',m[3])))
print(len(P),'programs, with a T warning',{b:sum(bool(D[b][k]) for k in P) for b in B})
n=B[0];q=lambda l,i:dict(collections.Counter(k.split('.')[i] for k in l).most_common(20))
for o in B[1:]:
    for t,(x,y) in {'LOST':(o,n),'NEW':(n,o)}.items():
        l=[k for k in P if D[x][k]-D[y][k]];print('vs',o,t,len(l),q(l,0),q(l,1),q(l,2),l[:4])
silent=[k for k in P if not D[n][k] and k.split('.')[1] not in('self','sock','csock') and k.split('.')[1][:5]!='arg-s'];print(n,'silent',len(silent),q(silent,0),q(silent,1),q(silent,2))
