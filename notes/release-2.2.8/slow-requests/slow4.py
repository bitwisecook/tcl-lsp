# slow4.py SERVER K all|cancel: K slow requests at once on four large files, and meanwhile, one after another, a hover in a small file and, each fifth time, an edit of it with its outline
# 'edit max' is the longest time from such an edit to an outline that is its own; SERVER is the path of tcl-lsp-server
import sys,os,time,threading,tempfile,random,json
sys.path.insert(0,os.path.dirname(os.path.abspath(__file__)));import lsp
b=sys.argv[1];K=int(sys.argv[2]);mode=sys.argv[3];D=tempfile.mkdtemp(prefix='steward-s4-',dir='/tmp');r=random.Random(5)
def big(k,n):
    o=[f'namespace eval ::m{k} {{variable st; array set st {{}}}}\n']
    for i in range(n):o.append(f'proc ::m{k}::p{i} {{a b args}} {{\n    variable st\n    set x [expr {{$a*{i}+$b}}]\n    foreach q $args {{\n        if {{$q > $x}} {{ set st($q) [shared $x $q]; incr x }} else {{ append st(log) "$q-$x" }}\n    }}\n'+(f'    set y [p{i-1} $x $b]\n' if i else '    set y 0\n')+'    return [list $x $y [array size st]]\n}\n')
    return ''.join(o)
T={f'b{k}.tcl':big(k,300) for k in range(4)};T['s.tcl']='proc shared {a b} {\n    set local $a\n    return [expr {$local+$b}]\n}\nputs [shared 1 2]\n'
for f,t in T.items():open(f'{D}/{f}','w').write(t)
z=lsp.S(b,D);p=z.p.pid
def st(k):return int([l for l in open(f'/proc/{p}/status') if l.startswith(k)][0].split()[1])
def cpu():
    f=open(f'/proc/{p}/stat').read().rsplit(')',1)[1].split();return (int(f[11])+int(f[12]))/100
def idle():
    c=cpu();k=0;t0=time.time()
    while k<4 and time.time()-t0<400:time.sleep(.25);d=cpu();k=k+1 if d-c<.02 else 0;c=d
    return time.time()-t0-1
for f in T:z.open(f,T[f])
for f in T:z.settle(f,120)
idle();m0=st('VmRSS');open(f'/proc/{p}/clear_refs','w').write('5') if 0 else None
for f in list(T)[:4]:T[f]+='# edit\n';z.change(f,T[f])
M=['documentSymbol','foldingRange','semanticTokens/full','references','rename','hover','codeLens','documentHighlight'];ids=[];t0=time.time()
for i in range(K):
    f=f'b{i%4}.tcl';m=M[i%8];a=T[f].index(f'p{150+i%40} ')+1;P={'textDocument':{'uri':z.u(f)}}
    if m in('references','rename','hover','documentHighlight'):P['position']=lsp.pos(T[f],a)
    if m=='references':P['context']={'includeDeclaration':True}
    if m=='rename':P['newName']='zork'
    z.n+=1;z.w({'jsonrpc':'2.0','id':z.n,'method':'textDocument/'+m,'params':P});ids.append(z.n)
H=[];th=[0];done=[0]
if mode=='cancel':
    time.sleep(.3)
    for i in ids:z.nt('$/cancelRequest',{'id':i})
E=[]
def left():return sum(i not in z.q for i in ids)
while left() and time.time()-t0<600:
    t1=time.time();h=z.rq('textDocument/hover',{'textDocument':{'uri':z.u('s.tcl')},'position':{'line':4,'character':8}},300);H.append(time.time()-t1)
    if len(H)%5==1:
        # the edit must show in the next answer
        T['s.tcl']=T['s.tcl'].replace('puts [','puts  [',1);n=f'n{len(H)}';T['s.tcl']+=f'proc {n} {{}} {{}}\n';t1=time.time();z.change('s.tcl',T['s.tcl']);y=z.rq('textDocument/documentSymbol',{'textDocument':{'uri':z.u('s.tcl')}},300);E.append((time.time()-t1,n in json.dumps(y)))
    th.append(st('Threads'));time.sleep(.1)
t=time.time()-t0;i=idle();bad=sum(1 for k in ids if 'error' in z.q.get(k,{'error':1}) )
print(f'{os.path.basename(b):5} {mode:6} K={K} all {t:6.1f}s  then busy {i:5.1f}s  short max {max(H or [0]):.2f}s n={len(H)}  edit max {max([e[0] for e in E] or [0]):.2f}s right {sum(e[1] for e in E)}/{len(E)}  RSS {m0//1000}->peak {st("VmHWM")//1000} MB  threads {max(th)}  errors {bad}  cpu {cpu():.0f}s',flush=True);z.p.kill();__import__('shutil').rmtree(D)
