"""Differential matrix for #3295: every host x every index command, tclsh against `tcl opt`."""
import subprocess,sys,itertools
from concurrent.futures import ThreadPoolExecutor
bins=[b.split('=') for b in sys.argv[2:]]; V=sys.argv[1]
A='$a([%s])'
hosts={'arg':'puts W','sub':'puts [string length W]','quote':'puts "q W"','braceq':'puts "{W}"','bracevar':'puts "{x} W"','set':'set z W','setuse':'set z W; puts $z','expr':'set z [expr {W + 1}]','expr1':'set z [expr {W}]; puts $z','exprq':'set z [expr {"W" eq "x"}]','if':'if {W == 1} {puts y}','if1':'if {W} {puts y}','elseif':'if {$c} {puts n} elseif {W} {puts y}','and':'if {$c && W} {puts y}','or':'if {!$c || W} {puts y}','tern':'puts [expr {$c ? W : 0}]','while':'while {W > 5} {}','for':'for {set k 0} {$k < 1 && W} {incr k} {}','foreach':'foreach e W {puts $e}','switch':'switch -- W {1 {puts one} default {puts d}}','catch':'catch {puts W}','eval':'eval {puts W}','incr':'incr k W','incrs':'incr j W; puts $j','ret':'return [string length W]$i$n','seta':'set q(W) 1; puts [array names q]','append':'append s W; puts $s','lappend':'lappend s W; puts $s','list':'puts [list W W]','nest':'puts $b(W)','after':'puts $i$a([%s])','ternset':'set z [expr {$c ? W : 0}]','andset':'set z [expr {$c && W}]','andarg':'puts [expr {$c && W}]','orarg':'puts [expr {$c || W}]','ternret':'return [expr {$c ? W : 0}]$i','incrtern':'incr k [expr {$c ? W : 0}]','mathf':'puts [expr {abs(W)}]','unset':'set q(1) 1; unset -nocomplain q(W)'}
words={'ix':'$a([%s])','sq':'{[%s]}'}
cmds={'incr':'incr i','set':'set i 1','lset':'set i 1; set i','byname':'set $n 1','incrname':'incr $n','proc':'bump i','global':'gw','unsetset':'unset i; set i 1','info':'info exists i','get':'set i','app':'append i 1','catch':'catch {set i 2}','scan':'scan 1 %%d i','pset':'set i [string length $k]'}
tails=['puts $i','puts $i$g','set i 7; puts $i']
def prog(h,w,c,t):
    b=hosts[h]
    if w=='sq':
        if h not in('quote','set','setuse','if','arg','list','switch','append'): return
        W='"{[%s]}"'%cmds[c]; 
        b=b.replace('"q W"','"{W}"')
        if h=='quote': W=W[1:-1]
        if h=='if': b='if {W eq "x"} {puts y}'
    else: W='$a([%s])'%cmds[c]
    b=b.replace('W',W).replace('[%s]','[%s]'%cmds[c]).replace('%%','%')
    return f'''array set a {{0 1 1 1 2 2 3 1 01 1 7 1}}
array set b {{0 1 1 1 2 2 3 1}}
set g 0
proc bump v {{upvar 1 $v x; incr x}}
proc gw {{}} {{global g; incr g}}
proc p {{c n}} {{global a b g; set i 0; set k 1; set j 1; set s {{}}; set g 0
{b}
{t}
return $k}}
puts [catch {{p 1 i}} m]:$m
puts [catch {{p 0 i}} m]:$m
puts $g
'''
def run(s):
    try: r=subprocess.run([f'tclsh{V}'],input=s,capture_output=True,text=True,timeout=10); return r.stdout+r.stderr
    except subprocess.TimeoutExpired: return 'TO'
def one(k):
    s=prog(*k)
    if not s: return
    o=run(s); r=[]
    for n,b in bins:
        q=subprocess.run([b,'opt','--profile','full','--dialect','tcl'+V,'--source',s],capture_output=True,text=True).stdout
        r.append(run(q)==o)
    return k,r
import collections
import random
ks=[k for k in itertools.product(hosts,words,cmds,tails) if prog(*k)]; random.Random(int(V[0])*10+int(V[2])).shuffle(ks); ks=ks[:260]
with ThreadPoolExecutor(2) as ex: res=[x for x in ex.map(one,ks) if x]
print(len(res),'programs')
for i,(n,_) in enumerate(bins):
    bad=[k for k,r in res if not r[i]]; print(n,'miscompiled',len(bad))
    print('  hosts',dict(collections.Counter(k[1]+'/'+k[0] for k in bad))); print('  cmds',dict(collections.Counter(k[2] for k in bad)))
last=[k for k,r in res if not r[-1]]
for k in last[:25]: print(k)
