import subprocess,time,sys
M='/tmp/claude-0/s/409314351984/scratchpad/m/'
P={}; S=int(__import__('os').environ.get('S','100'))
P['mixed300']="".join(f"proc cmp{i} {{a b}} {{incr ::n{i}; string compare $a $b}}\nproc w{i} {{n}} {{upvar 1 $n v; incr v}}\nproc p{i} {{l}} {{w{(i*7)%S} ::g{i}; after 10 {{w{i} ::h{i}}}; lsort -command cmp{i} $l; p{(i+1)%S} $l}}\n" for i in range(S))
P['cb600']="".join(f"proc cb{i} {{}} {{global g{i}; incr g{i}}}\nproc s{i} {{}} {{after 100 cb{i}; after idle [list cb{i}]; fileevent stdin readable cb{(i+3)%(2*S)}}}\n" for i in range(2*S))
P['lam200']="".join(f"proc l{i} {{}} {{apply {{{{x}} {{apply {{{{y}} {{incr ::g{i}; lsort -command cmp {{b a}}}}}} $x}}}} 1}}\n" for i in range(S))
def nest(k):
    s="incr ::g"
    for _ in range(k): s="apply {{} {"+s+"}}"
    return s
for k in (8,16,32,64,200): P[f'nest{k}']="proc c {} {"+nest(k)+"}\nset g 1\nc\nputs $g\n"
def nestd(k):
    s="incr ::g"
    for _ in range(k): s="apply {{} {"+s+";"+s+"}}" if k<=9 else s
    return s
P['dbl9']="proc c {} {"+nestd(9)+"}\nset g 1\nc\nputs $g\n"
def nestl(k):
    s="cmp"
    for _ in range(k): s="{apply {{a b} {lsort -command "+(s)+" {a b}}}}"
    return s
for k in (8,16,30): P[f'nestl{k}']="proc c {} {lsort -command "+nestl(k)+" {a b}}\nset g 1\nc\nputs $g\n"
P['selfcoro']="proc c {} {coroutine k c; lsort -command c {a b}}\nset g 1\nputs $g\n"
P['selfafter']="proc c {n} {after 0 {c ::g}; coroutine k c ::g; incr $n}\nset g 1\nafter 0 {c ::g}\nputs $g\n"
P['corocoro']="proc c {} {"+"coroutine k "*300+"c}\nset g 1\nputs $g\n"
P['coroapply']="proc c {} {"+"coroutine k apply {{args} {eval $args}} "*60+"c}\nset g 1\nputs $g\n"
P['longprefix']="proc c {} {lsort -command {cmp "+"arg "*20000+"} {a b}}\nset g 1\nputs $g\n"
exec(open("px.py").read())
for n,s in P.items():
    if len(sys.argv)>1 and not any(n.startswith(a) for a in sys.argv[1:]): continue
    f='p_'+n+'.tcl'; open(f,'w').write(s); r=[]
    for b in('tcl-base','tcl-new3'):
        for m in(['opt','--profile','full','--dialect','tcl8.6'],['diag','--json']):
            a=time.time()
            try: q=subprocess.run([M+b,*m,f],capture_output=True,text=True,timeout=25); r.append('%.2f rc%d%s'%(time.time()-a,q.returncode,' PANIC' if 'panic' in q.stderr or q.returncode<0 else ''))
            except subprocess.TimeoutExpired: r.append('TIMEOUT')
    print(n,len(s),'old opt/diag',r[:2],'new',r[2:],flush=True)
