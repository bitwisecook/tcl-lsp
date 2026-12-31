# h18.py BUILD...: signature help, hover, completion and definition on TclOO (#3618)
import sys,os,tempfile
sys.path.insert(0,'/tmp/steward-sets/run/wlsp')
from lsp import *
A='''oo::class create Animal {
    # Says a word.
    method speak {word {times 1}} {puts $word}
    method name {} {return n}
    export speak
}
oo::class create Dog {
    superclass Animal
    variable tricks
    constructor {name {age 3}} {set tricks {}}
    method speak {word {times 1}} {next $word $times}
    method fetch {what} {my speak $what}
    forward f my fetch
}
proc get {} {return [Dog new rex]}
set d [Dog new rex]
$d fetch ball
$d speak hi
set b [Dog create bob max]
bob fetch stick
[get] fetch x
'''
B='set o [Dog new z]\n$o fetch a\n$o \nDog new \n'
Q=[('sig a.tcl','signatureHelp','$d fetch |','what'),('sig new','signatureHelp','set d [Dog new |','age'),('sig next','signatureHelp','{next |','times'),('hover meth','hover','$d fe|tch','what'),('hover meth doc','hover','$d spe|ak','word'),('hover new','hover','set d [Dog n|ew','age'),('hover superclass','hover','    superc|lass','superclass'),('hover forward','hover','    forw|ard','forward'),('comp $d','completion','$d |fetch','fetch'),('comp [get]','completion','[get] |','fetch'),('comp my','completion','{my |','speak'),('def new','definition','set d [Dog n|ew','9'),('def export','definition','    export sp|eak','2'),('def forward','definition','forward f my fe|tch','11'),('def meth','definition','$d fet|ch','11'),('def super','definition','superclass Ani|mal','0'),('def bob','definition','bob fet|ch','11')]
def txt(m,r):
    if not r:return ''
    if 'timeout' in r or 'error' in r:return repr(r)
    if m=='definition':return ','.join(str((x.get('targetRange') or x.get('range') or {}).get('start',{}).get('line')) for x in (r if isinstance(r,list) else [r]))
    if m=='completion':return ' '.join(i['label'] for i in (r['items'] if isinstance(r,dict) else r)[:400])
    return str(r)
for b in sys.argv[1:]:
    d=os.path.realpath(tempfile.mkdtemp());open(d+'/a.tcl','w').write(A);s=S(b,d);s.open('a.tcl',A);C='source a.tcl\n'+B;s.open('b.tcl',C);s.settle('a.tcl');s.settle('b.tcl');o=[]
    def ask(f,T,n,m,k,w):
        i=k.index('|');k=k.replace('|','');at=T.index(k)+i;r=txt(m,s.rq('textDocument/'+m,{'textDocument':{'uri':s.u(f)},'position':pos(T,at)}))
        ok=w in (r.split(',') if m=='definition' else r.split() if m=='completion' else r);extra=len(r.split()) if m=='completion' else '';o.append(f"{'ok' if ok else 'MISS '+r[:90]} {n} {extra}")
    for n,m,k,w in Q:ask('a.tcl',A,n,m,k,w)
    ask('b.tcl',C,'other file sig','signatureHelp','$o fetch |','what');ask('b.tcl',C,'other file comp','completion','$o |\n','fetch');ask('b.tcl',C,'other file def','definition','$o fet|ch','11');ask('b.tcl',C,'other file new','signatureHelp','Dog new |\n','age')
    s.close();print(b,sum(x.startswith('ok') for x in o),'of',len(o));[print('  ',x) for x in o if not x.startswith('ok') or 'comp' in x]
