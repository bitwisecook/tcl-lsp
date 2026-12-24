import random,sys,time,concurrent.futures as cf
from run import sh,opt,NEW,BASE
V=['a','b','c','d','p']
def ex(R,d=0):
    k=R.random()
    if d>1 or k<.35:return '$'+R.choice(V) if R.random()<.65 else str(R.randint(0,4))
    return '(%s %s %s)'%(ex(R,d+1),R.choice(['+','-','*','==','<','>','&&','||','!=']),ex(R,d+1))
def cond(R):
    k=R.random()
    if k<.35:return R.choice(['0','1','2'])
    if k<.65:return '$%s %s %d'%(R.choice(V),R.choice(['==','<','>','!=']),R.randint(0,5))
    if k<.75:return '0 + $'+R.choice(V)
    if k<.8:return '[info exists %s]'%R.choice(V)
    return ex(R)
def body(R,d,loop,ind):
    n=R.choice([0,1,1,2,2,3])
    st=[stmt(R,d+1,loop,ind+4) for _ in range(n)]
    k=R.random();p=' '*(ind+4)
    if k<.06: st.append('# note %d'%R.randint(0,9))
    if k>.97: st.insert(0,'# lead')
    if R.random()<.35 and all('# ' not in s for s in st[:-1]):
        # one-line
        return '{'+'; '.join(st)+'\n'*(0 if (not st or not st[-1].lstrip().startswith('#')) else R.randint(0,1))+'}'
    return '{\n'+''.join(p+s+'\n' for s in st)+' '*ind+'}'
def bare(R,d,loop,ind):
    if R.random()<.6:return R.choice(['return','{}']+(['break','continue'] if loop else []))
    return body(R,d,loop,ind)
def val(R):
    k=R.random()
    if k<.35:return str(R.randint(0,5))
    if k<.55:return '$'+R.choice(V)
    if k<.8:return '[expr {%s}]'%ex(R)
    if k<.95:return '[llength $%s]'%R.choice(V)
    return '[set %s]'%R.choice(V)
def stmt(R,d,loop,ind):
    k=R.random();v=R.choice(V)
    if d>3 or k<.36:return 'set %s %s'%(v,val(R))
    if k<.42:return 'incr %s'%v
    if k<.46:return 'append %s %d'%(v,R.randint(0,3))
    if k<.52:return 'puts "%s=$%s"'%(v,v)
    if k<.53:return 'puts "x\n    $%s"'%v
    if k<.54:return 'puts {q\n      r}'
    if k<.57:return 'return $%s'%v if R.random()<.6 else 'return'
    if k<.74:
        s='if {%s} %s'%(cond(R),bare(R,d,loop,ind))
        if R.random()<.25:s+=' elseif {%s} %s'%(cond(R),bare(R,d,loop,ind))
        if R.random()<.45:s+=' else '+bare(R,d,loop,ind)
        return s
    if k<.80:
        subj=R.choice(['$'+v,str(R.randint(0,3))])
        a=''.join('\n'+' '*(ind+4)+'%s %s'%(x,R.choice([bare(R,d,loop,ind+4)]*5+['-'])) for x in R.sample(['0','1','2','3','4'],R.randint(1,3)))
        dflt='\n'+' '*(ind+4)+'default '+body(R,d,loop,ind+4)
        if a.rstrip().endswith('-') or R.random()<.6:a+=dflt
        return 'switch %s%s {%s\n%s}'%(R.choice(['','-exact -- ','-glob -- ']),subj,a,' '*ind)
    if k<.84:return 'for {%s} {%s} {incr z} %s'%(R.choice(['set z 0','','set z 0; set %s 3'%v]),R.choice(['0','$z < 2','$a > 100']),body(R,d,True,ind))
    if k<.87:return 'while {%s} %s'%(R.choice(['0','$a > 100','[incr w] < 3']),body(R,d,True,ind))
    if k<.92:return 'foreach %s {1 2} %s'%(R.choice(['i',v]),body(R,d,True,ind))
    if k<.97:return 'catch %s%s'%(body(R,d,False,ind),R.choice(['',' '+v]))
    return 'catch {unset %s}'%v if R.random()<.7 else 'unset %s; set %s 1'%(v,v)
def proc(R,i):
    if R.random()<.6:
        n=[stmt(R,1,False,4) for _ in range(R.randint(1,3))]
        rec=R.choice(['return [f%d [expr {$p-1}]]','f%d [expr {$p-1}]'])%i
        base='if {$p <= 0} {return %s}'%R.choice(['$p','[info exists a]','done','$b'])
        s=n+[rec]; s.insert(R.randint(0,len(n)),base)
        s=[x for x in s]
        pre='if {[incr ::fuel] > 60} {error fuel}'
        s.insert(0,pre) if R.random()<.0 else None
    else: s=[stmt(R,0,False,4) for _ in range(R.randint(2,6))]
    if R.random()<.5:s.insert(0,'set b 2; set c 0; set d 3; set z 0; set w 0')
    return 'proc f%d {p} {\n'%i+''.join('    '+x+'\n' for x in s)+'}\n'
def call(i,a):return 'puts %d,%d:[catch {f%d %d} m]<$m>\n'%(i,a,i,a)
def mk(seed,N=14):
    R=random.Random(seed);P=[proc(R,i) for i in range(N)]
    return P,[call(i,a) for i in range(N) for a in (0,1,3)]
def job(seed):
    r=['8.6','8.5','9.1'][seed%3]
    P,C=mk(seed);s='interp recursionlimit {} 200\n'+''.join(P)+''.join(C)
    A=sh(r,s)
    if A[0]=='timeout':return seed,r,'to',[]
    o=opt(NEW,r,s)
    if o.startswith('TOOLFAIL'):return seed,r,o,[]
    B=sh(r,o)
    if A==B or 'timeout' in (A[0],B[0]):return seed,r,'ok',[]
    bad=[]
    for i in range(len(P)):
        q='interp recursionlimit {} 200\n'+P[i]+''.join(C[3*i:3*i+3])
        A=sh(r,q);oo=opt(NEW,r,q);B=sh(r,oo)
        if A!=B and B[0]!='timeout' and 'nested eval' not in str(A):bad.append((q,oo,A,B,opt(BASE,r,q)==0 or sh(r,opt(BASE,r,q))==A))
    return seed,r,'bad',bad
if __name__=='__main__':
    a=int(sys.argv[1]);T=time.time()+float(sys.argv[2]);n=0
    with cf.ThreadPoolExecutor(2) as ex_:
        S=iter(range(a,a+100000));P=set()
        import itertools
        while time.time()<T or P:
            while len(P)<2 and time.time()<T:P.add(ex_.submit(job,next(S)))
            D,P=cf.wait(P,return_when=cf.FIRST_COMPLETED)
            for f in D:
                n+=1;s,r,st,b=f.result()
                if st!='ok':print('#####',s,r,st)
                for q,oo,A,B,bk in b:print('--orig base_ok=%s\n%s--opt\n%s\nwant %s\ngot  %s'%(bk,q,oo,A,B))
    print('files',n)
