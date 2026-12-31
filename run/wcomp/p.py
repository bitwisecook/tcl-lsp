"""Completion, hover and signature help on broken lines: python3 p.py SERVER 8.6   SEED N J
A program is cut inside a word, loses or gains a brace, bracket or quote, and is asked at the damage and at line ends. HANG: no answer in 5 s. Run it under ulimit -v 4000000: a hang eats memory."""
import sys,os,random,pathlib,tempfile,shutil,collections,re
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,'/home/user/tcl-lsp/.claude/skills/tcl-probe');import tcl_probe as T
S,V=sys.argv[1:3];SEED=int(os.environ.get('SEED','1'));N=int(os.environ.get('N','40'))
B=['proc work {a {b 2}} {\n    set x [string length $a]\n    return "$x-$b"\n}','namespace eval ns {\n    variable v 1\n    proc p {} {variable v; return $v}\n    namespace export p\n}','oo::class create C {\n    variable cnt\n    constructor {} {set cnt 0}\n    method run {a} {my work $a; return [incr cnt]}\n}','if {$x > 1} {\n    puts [ns::p]\n} elseif {[work 1] eq "a"} {\n    puts no\n} else {puts yes}','foreach {a b} {1 2 3 4} {puts "$a [expr {$b * 2}]"}','switch -exact -- $x {\n    a {puts 1}\n    b - c {puts 2}\n    default {work 3}\n}','set l [lmap i {1 2} {string repeat $i 2}]','dict for {k v} [dict create a 1] {puts ${k}($v)}','puts $arr(a,$x)','set o [C new]\n$o run 1','try {work 1} on error {m o} {puts $m} finally {puts x}','array set arr {a 1 b 2}\nputs $arr([lindex {a b} 0])','package require Tcl 8.6','regexp -line {^(\\w+)\\s} $s -> w','oo::define C {method z args {next {*}$args}; mixin M}','string map [list a b] $x','uplevel 1 [list set y 2]','after 100 [list work 1]']
def case(R):
    t='\n'.join(R.sample(B,R.randint(1,5)))+'\n';i=R.randrange(len(t))
    for _ in range(R.randint(1,3)):
        k=R.random();i=R.randrange(len(t)+1)
        if k<.3:t=t[:i]
        elif k<.6:
            j=[m.start() for m in re.finditer(r'[{}\[\]"()$\\]',t)]
            if j:i=R.choice(j);t=t[:i]+t[i+1:]
        elif k<.85:t=t[:i]+R.choice(['{','}','[',']','"','(',')','$','\\','::','{*}','${','$arr(','[C ','my ','oo::define C ','-','#',';','\\\n','"[','{"'])+t[i:]
        else:t=t[:i]+t[min(len(t),i+R.randint(1,20)):]
        if not t:t='s';i=0
    ps=[min(i,len(t))]+[m.start() for m in R.sample(list(re.finditer(r'$',t,re.M)),min(4,len(re.findall(r'$',t,re.M))))]+[R.randrange(len(t)+1)]
    return t,ps
def run(i):
    C=collections.Counter();R=random.Random(SEED*1000+i);d=pathlib.Path(tempfile.mkdtemp(prefix='wcomp')).resolve();s=None
    try:
        for k in range(25):
            t,ps=case(R);f=d/f'c{k}.tcl';f.write_text('')
            if s is None:s=T.LspSession(d,pathlib.Path(S),60);s.__enter__()
            u=f.as_uri();s.client.send_notification('textDocument/didOpen',{'textDocument':{'uri':u,'languageId':'tcl'+V,'version':1,'text':t}})
            for p in ps:
                l=t.count('\n',0,p);c=p-(t.rfind('\n',0,p)+1);bad=0
                for m in('completion','hover','signatureHelp'):
                    try:s.client.send_request('textDocument/'+m,{'textDocument':{'uri':u},'position':{'line':l,'character':c}},timeout=5);C['ok '+m]+=1
                    except RuntimeError:C['error '+m]+=1
                    except TimeoutError:
                        C['HANG '+m]+=1;print('HANG',SEED,i,k,m,f'{l+1}:{c+1}',repr(t)[:600],flush=True);bad=1;break
                if bad:
                    s.client.process.kill();s=None;break
                if s.client.process.poll() is not None:C['CRASH']+=1;print('CRASH',SEED,i,k,repr(t)[:400],flush=True);s=None;break
            else:s.client.send_notification('textDocument/didClose',{'textDocument':{'uri':u}})
        if s:s.__exit__(None,None,None)
    finally:shutil.rmtree(d,ignore_errors=True)
    return C
t=collections.Counter()
with ThreadPoolExecutor(int(os.environ.get('J','2'))) as e:
    for c in e.map(run,range(N)):t.update(c)
print('TOTAL',N*25,'texts',dict(sorted(t.items())))
