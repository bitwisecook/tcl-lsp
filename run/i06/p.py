# p.py V bins...: chunk 06's follow-up. rename onto stock names (#3204): W123 only where tclsh has no command; ensembles (#3412): original against optimised
import subprocess,sys,os,re,itertools,collections
from concurrent.futures import ThreadPoolExecutor
V=sys.argv[1];P={}
D='tclLog ::tclLog unknown auto_load auto_execok auto_qualify set ::set if ::tcl::mathop::+ ::tcl::mathfunc::abs ::tcl::mathop::nope ::oo::define ::oo::class ::oo::nope ::tcl::prefix ::tcl::string::length ::tcl::dict::get history parray fresh ::n::fresh ::n::set ::oo::object tcl_wordBreakAfter ::tcl::clock::format ::tcl::process ::safe::interpCreate ::msgcat::mc ::tcl::tm::path cat'.split()
for d in D:
    for f,t in {'a':'catch {rename srcQ %s}\nsrcQ\n','b':'rename srcQ %s\nsrcQ\n','c':'rename %s {}\nrename srcQ %s\nsrcQ\n','d':'catch {rename srcQ %s}\nputs [srcQ]\n%s\n'}.items():P[f'rn.{d.replace(":","_").replace("*","x").replace("+","plus")}.{f}']='namespace eval n {}\nproc srcQ args {return ok}\n'+t.replace('%s',d)
EN={'c':'namespace ensemble create','cmd':'namespace ensemble create -command ::n::go','set':'namespace ensemble create -command ::n::set','glob':'namespace ensemble create -command ::puts','map':'namespace ensemble create -map {set ::other}','sub':'namespace ensemble create -subcommands {p}','x':'namespace export *; namespace ensemble create','incr':'namespace ensemble create -command incr -map {a ::other}','v':'set c ::n::set; namespace ensemble create -command $c','conf':'namespace ensemble create; namespace ensemble configure ::n -unknown ::other'}
BO={'a':'set a false; set b false; set c 1; foreach q $x {puts $a$b$c}','b':'set a 1; incr a; puts $a','c':'set a 5; if {$a==5} {puts five}','d':'set a 3; puts [expr {$a*2}]$x'}
for (e,ee),(b,bb),w in itertools.product(EN.items(),BO.items(),('in','after')):
    P[f'en.{e}.{b}.{w}']='proc ::other args {return other}\n'+(f'namespace eval ::n {{{ee}}}\n' if w=='in' else '')+f'namespace eval ::n {{}}\nproc ::n::p {{x}} {{{bb}}}\n'+(f'namespace eval ::n {{{ee}}}\n' if w=='after' else '')+'puts [catch {::n::p {1 2}} m]:$m\n'
os.makedirs('t',exist_ok=True);K=sorted(P)
for k in K:open(f't/{k}.tcl','w').write(P[k])
def run(f):
    try:r=subprocess.run(['tclsh'+V,f],capture_output=True,text=True,timeout=8,stdin=subprocess.DEVNULL);return r.returncode,r.stdout,r.stderr.split('\n')[0]
    except subprocess.TimeoutExpired:return 'hang'
T={k:run(f't/{k}.tcl') for k in K}
for b in sys.argv[2:]:
    fa=[];mi=[];ba=[];o1=0
    for k in K:
        if k[:2]=='rn':
            o=subprocess.run(['../../bin/tcl-'+b,'diag','--dialect','tcl'+V,'--enable','W123',f't/{k}.tcl'],capture_output=True,text=True).stdout
            w=bool(re.search(r"W123 .*srcQ",o));e='invalid command name "srcQ"' in str(T[k])
            if w and not e and 'exists' not in str(T[k]):fa.append(k[3:])
            if e and not w:mi.append(k[3:])
        else:
            r=subprocess.run(['../../bin/tcl-'+b,'opt','--dialect','tcl'+V,'--profile','full',f't/{k}.tcl'],capture_output=True,text=True);open('o.tcl','w').write(r.stdout);o1+=r.stdout.count('\n# O')
            if run('o.tcl')!=T[k]:ba.append(k)
    print(V,b,len(K),'false W123',fa,'missed',mi,'opt wrong',ba,'rewrites',o1)
