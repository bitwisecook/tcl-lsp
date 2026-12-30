"""wact: every quick fix and refactoring the server offers, applied and run in Tcl: SEED=1 N=40 [NEW=zz] python3 gen.py SERVER 8.6 [NAME]
Random programs; the actions asked at every word, for every line, and for every [command]; each different result must print the same as before.
CHANGED = other output. A title in OK_CHANGE is meant to change what a program does."""
import sys,re,os,random,pathlib,subprocess,tempfile,collections,shutil
from concurrent.futures import ThreadPoolExecutor
sys.path.insert(0,os.environ.get('PROBE','/home/user/tcl-lsp/.claude/skills/tcl-probe'))
import tcl_probe as T
R=random.Random(int(os.environ.get('SEED','1')));N=int(os.environ.get('N','40'))
E=['$a','$b','[llength $l]','[string length $s]','3','[add $a 2]','$n','$g']
ex=lambda:' '.join([R.choice(E),R.choice('+ - *'.split()),R.choice(E)])
cond=lambda:R.choice(['$a == 1','$a > $b','$s eq "x"','$s == "x y"','[llength $l] > 1','$a != 2 && $b < 9','![info exists zz]','$n','[string match x* $s]','"$s" == ""','$a == "1"','[string compare $s x] == 0','[lsearch $l x] >= 0'])
def st(d=2):
    k=R.random();v=R.choice(['c','d','t','n']);w=R.choice(['c','d','u'])
    if d and k<.3:
        b=lambda:'\n'.join('  '+x for x in '\n'.join(st(d-1) for _ in range(R.randint(1,3))).split('\n'))
        return R.choice([lambda:f'if {{{cond()}}} {{\n{b()}\n}}',lambda:f'if {{{cond()}}} {{\n{b()}\n}} else {{\n{b()}\n}}',lambda:f'foreach e $l {{\n{b()}\n}}',lambda:f'for {{set i 0}} {{$i < 2}} {{incr i}} {{\n{b()}\n}}',lambda:f'if {{$s eq "x"}} {{\n{b()}\n}} elseif {{$s eq "y"}} {{\n{b()}\n}} elseif {{$s eq "x y"}} {{\n{b()}\n}} else {{\n{b()}\n}}',
          lambda:f'switch $s {{\n  x {{ set {v} 1 }}\n  y {{ set {v} 2 }}\n  "x y" {{ set {v} 3 }}\n  default {{ set {v} 4 }}\n}}',lambda:f'switch -exact -- $a {{\n  1 {{\n{b()}\n  }}\n  2 -\n  default {{\n{b()}\n  }}\n}}',lambda:f'catch {{\n{b()}\n}} err',lambda:f'while {{[incr w] < 3}} {{\n{b()}\n}}',lambda:f'eval {{\n{b()}\n}}',lambda:f'uplevel 0 {{\n{b()}\n}}'])()
    return R.choice([lambda:f'set {v} [expr {ex()}]',lambda:f'set {v} [expr {{{ex()}}}]',lambda:f'set {v} [expr "{ex()}"]',lambda:f'puts [expr {ex()}]',lambda:f'set {w} [add $a $b]\nputs ${w}',lambda:f'set {v} [string length $s]',lambda:f'lappend l $s',lambda:f'set n [expr $n + 1]',lambda:f'set n [expr {{$n + 1}}]',lambda:f'incr n [add 1 $a]',
      lambda:f'puts "$s-[llength $l]"',lambda:f'puts [show $s $a]',lambda:f'show $s $b',lambda:f'set {w} $s\nset {w} ${w}q\nputs ${w}',lambda:f'set s [string trim " $s "]',lambda:f'if $a {{puts yes}}',lambda:f'if {{{cond()}}} {{puts yes}} else {{puts no}}',lambda:f'puts [lindex $l 0]',lambda:f'set g [bump]',lambda:f'puts [bump][bump]',lambda:f'eval show $a $b',lambda:f'eval [list show $s 1]',
      lambda:f'catch {{unset c}}',lambda:f'upvar 0 a al; incr al',lambda:f'puts [list {ex()}]',lambda:f'append s z',lambda:f'set l [concat $l $s]',lambda:f'set {v} [lindex [split $s " "] 0]',lambda:f'puts [join $l ,]',lambda:f'regexp {{x(.*)}} $s -> t',lambda:f'puts [format %s|%s $s $n]',lambda:f'puts [string equal $s "x"]',lambda:f'set arr($a) $s\nputs $arr($a)',lambda:f'puts [set n]',lambda:'set q {t 5 zz 6}\ndict with q {}\nputs $t',lambda:f'foreach {{c d}} {{1 2 3 4}} {{lappend l $c}}',lambda:f'lassign {{4 5}} c {v}',lambda:f'set u {R.choice(E)}\nset d $u\nputs $u$d',lambda:f'set u [list $a $s]\nputs [lindex $u 1]',lambda:f'puts "v: [add [add $a 1] $b] ok"',lambda:f'return [add $n 1]',lambda:f'puts [string range $s 0 [expr [string length $s]-1]]'])()
HEAD='''proc add {p q} {expr {$p + $q}}
proc show {p q} {puts "<$p|$q>"; return $q}
proc bump {} {incr ::cnt; return $::cnt}
proc lvl {} {info level}
proc fresh {x} {
  set t [expr $x * 2]
  return $t
}
set cnt 0
'''
def prog():
    b='\n'.join(st() for _ in range(R.randint(3,6)));b='\n'.join('  '+x for x in b.split('\n'))
    return HEAD+'proc f {a b s l} {\n  set n 0; set g 1; set w 0; set c 7; set d 8; set t 9\n'+b+'\n  puts "end $n $g $c $d $t"\n}\n'+'foreach {a b s l} {1 2 x {x y} 3 3 {x y} {} 0 5 {} {q}} {puts [catch {f $a $b $s $l} r]:$r}\nputs [fresh 4]\n'
P={f'a.{i:04}':prog() for i in range(N)}
def run(t,V):
    with tempfile.TemporaryDirectory() as d:
        pathlib.Path(d,'m.tcl').write_text(t)
        try:r=subprocess.run(['tclsh'+V,d+'/m.tcl'],capture_output=True,text=True,timeout=10,cwd=d)
        except subprocess.TimeoutExpired:return 'TIMEOUT'
        return re.sub(r'line \d+','line N',r.stdout+('\n!'+r.stderr.split('\n')[0] if r.returncode else ''))
def sels(t):
    """cursor at every word, every whole line, every bracketed command"""
    pos=lambda o:{'line':t.count('\n',0,o),'character':o-t.rfind('\n',0,o)-1};s=set();h=t.index('proc fresh')
    for m in re.finditer(r'[\w$"\[{:]+',t):
        if m.start()>=h:s.add((m.start(),m.start()))
    o=0
    for l in t.split('\n'):
        a=o+len(l)-len(l.lstrip());b=o+len(l);o+=len(l)+1
        if b>a>=h:s.add((a,b))
    st=[]
    for i,c in enumerate(t):
        if c=='[':st.append(i)
        elif c==']' and st:
            j=st.pop()
            if j>=h:s.add((j,i+1))
    return [{'start':pos(a),'end':pos(b)} for a,b in sorted(s)]
OK_CHANGE={'Invert comparison'}
def ov(a,b):
    p=lambda x:(x['line'],x['character']);return p(a['start'])<=p(b['end']) and p(b['start'])<=p(a['end'])
def one(a):
    n,V,srv=a;t=P[n];base=run(t,V);out=[];seen={}
    root=pathlib.Path(tempfile.mkdtemp());(root/'m.tcl').write_text(t)
    try:
        with T.LspSession(root,pathlib.Path(srv),60) as s:
            u=s.open(root/'m.tcl','tcl'+V);D=s.diagnostics_for(u).get('diagnostics',[])
            for q in sels(t):
                for x in s.request('textDocument/codeAction',{'textDocument':{'uri':u},'range':q,'context':{'diagnostics':[d for d in D if ov(d['range'],q)]}}) or []:
                    if 'disabled' in x:continue
                    if 'edit' not in x and 'data' in x:x=s.request('codeAction/resolve',x)
                    if 'edit' not in x:continue
                    try:z=T.apply_document_edit(t,u,s.encoding,x['edit'])
                    except Exception as e:out.append(('EDIT',n,x['title'],q,repr(e)[:120],''));continue
                    if (x['title'],z) in seen:continue
                    seen[x['title'],z]=1;r=run(z,V);out.append(('ok' if r==base else 'meant' if x['title'] in OK_CHANGE else 'CHANGED',n,x['title'],q,x.get('kind'),z if r!=base else ''))
    except Exception as e:out.append(('EXC',n,'',None,repr(e)[:200],''))
    finally:shutil.rmtree(root,ignore_errors=True)
    return base,out
if __name__=='__main__':
    srv,V=sys.argv[1:3];K=[k for k in P if len(sys.argv)<4 or re.search(sys.argv[3],k)];c=collections.Counter();ex={}
    norm=lambda t:re.sub(r"'[^']*'|`[^`]*`|\"[^\"]*\"|\d+",'Q',t)[:70]
    with ThreadPoolExecutor(int(os.environ.get('J','3'))) as e:
        for base,o in e.map(one,[(k,V,srv) for k in K]):
            for w,n,t,q,k,z in o:
                c[w,norm(t)]+=1
                if w not in('ok','meant'):ex.setdefault((w,norm(t)),[]).append((n,t,q,k,z,base))
    print(V,len(K),'programs',dict(collections.Counter({w:sum(v for (x,_),v in c.items() if x==w) for w in{x for x,_ in c}})))
    for (w,t),v in sorted(c.items(),key=lambda x:(x[0][0],-x[1])):print('  %-8s%5d  %s'%(w,v,t))
    import difflib
    for (w,t),L in ex.items():
        for n,ti,q,k,z,base in sorted(L,key=lambda x:len(P[x[0]]))[:int(os.environ.get('SHOW','2'))]:
            print('##',w,len(L),n,ti,k,q and (q['start'],q['end']))
            if z:
                d=lambda a,b:'\n'.join('    '+l for l in difflib.unified_diff(a.split('\n'),b.split('\n'),n=0,lineterm='') if l[:3] not in('---','+++'))
                print(d(P[n],z));print('   OUTPUT');print(d(base,run(z,V))[:500])
