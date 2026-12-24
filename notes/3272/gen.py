"""Programs whose variable name, or expression text, is computed at run time."""
import itertools,os,sys
W={ # each: uses $v (holds "n") to write, unset or read n
 'foreach1':'foreach $v {1 2} {}', 'foreach2':'foreach {q $v} {1 2} {}'.replace('{q $v}','"q $v"'),
 'foreachvar':'set names {q n}; foreach $names {1 2} {}',
 'foreach3':'foreach q {1} $v {5} {}', 'lmap':'lmap $v {1 2} {}', 'foreachcs':'foreach [set v] {1 2} {}',
 'foreachbody':'foreach $v {1 2} {incr z}',
 'unset':'unset $v; set n 3', 'unsetb':'unset -nocomplain $v; set n 3',
 'incr':'incr $v', 'append':'append $v x', 'lappend':'lappend $v x','lassign':'lassign {5 6} $v q',
 'scan':'scan 7 %d $v','regexp':'regexp {\\d} 8 $v','regsub':'regsub a bab c $v','gets':'binary scan A a $v',
 'catch':'catch {error boo} $v','catch2':'catch {error boo} q $v',
 'try':'try {error a} on error $v {}','try2':'set names {n opts}; try {error a} on error $names {}',
 'tryl':'try {error a} on error [list $v opts] {}','trap':'try {error a} trap {} $names {}'.replace('trap {} $names','trap {} "$v o"'),
 'dictset':'dict set $v k 1','dictfor':'dict for "$v q" {a b} {}','dictfor2':'set names {n q}; dict for $names {a b} {}','dictup':'set d {a 1}; dict update d a $v {incr n}',
 'dictupd':'set d {a 1}; dict update d a $v {}','dictwith':'dict with $v {}','dictmap':'dict map "$v q" {a b} {}',
 'dictfilter':'dict filter {a b} script "$v q" {expr 1}','switchm':'switch -regexp -matchvar $v -- ab {a {}}',
 'switchi':'switch -regexp -indexvar $v -- ab {a {}}','arrset':'upvar 0 $v m; set m 9','global':'set ::g 5; upvar 0 ::g $v'.replace('$v','zz'),
 'forbody':'for {set i 0} {$i<2} {incr i} {set $v $i}',
}
E={ 'exprq':'puts [expr "\\$$v + 1"]','exprs':'puts [expr \\$$v + 1]','exprstmt':'set r [expr "\\$$v"]; puts $r',
 'ifq':'if "\\$$v > 5" {puts big} else {puts small}','ifcs':'puts [if "\\$$v > 5" {set q big}]',
 'whileq':'set k 0; while "\\$$v > 40 && \\$k < 2" {incr k}; puts $k','exprcs':'puts [expr "\\[set $v\\] + 1"]',
 'exprw':'puts [expr "\\[incr $v\\] + 1"]','forq':'for {set i 0} "\\$i < \\$$v - 39" {incr i} {}; puts $i',
 'exprv':'set e "\\$$v+1"; puts [expr $e]','exprn':'puts [expr {"[set $v]"}]','info':'puts [info exists $v]',
 'unsetcs':'puts <[unset $v]>','setcs':'puts [set $v]','cse':'puts [catch {unset $v}]','append':'puts [append $v x]',
 'foreachcs':'puts [foreach $v {1 2} {}]','lmapcs':'puts [lmap $v {1 2} {set n}]','trycs':'puts [try {error a} on error $v {}]',
 'ifstmt':'puts [if 1 {foreach $v {1 2} {}}]','ifunset':'puts [if 1 {unset $v}]','evalf':'puts [eval {foreach $v {1 2} {}}]',
 'substf':'puts [subst {[foreach $v {1 2} {}]}]','catchf':'puts [catch {foreach $v {1 2} {}}]','catchx':'puts [catch {expr "\\$$v+1"} r]; puts $r',
 'dictcs':'puts [dict for "$v q" {a b} {}]','retx':'puts [string length [expr "\\$$v"]]',
}
POST={'read':'puts "$n $n"','if':'if {$n == 41} {puts same} else {puts diff}','none':'','reset':'puts [info exists n]; set n 8; puts $n','unset':'puts [catch {unset n}]'}
PRE={'plain':'set v n','param':'','late':'if {[info exists ::zz]} {set v q} else {set v n}'}
out=sys.argv[1]; os.makedirs(out,exist_ok=True); i=0
for (k,b),(pk,p),(rk,r) in itertools.product([*[('w_'+a,b) for a,b in W.items()],*[('e_'+a,b) for a,b in E.items()]],PRE.items(),POST.items()):
    for scope in ('proc','top'):
        if scope=='top' and pk=='param': continue
        body='\n'.join(x for x in ('set n 41',p,b,r) if x)
        s=(f'proc p {{v}} {{\n{body}\n}}\np n\n' if pk=='param' else f'proc p {{}} {{\n{body}\n}}\np\n') if scope=='proc' else body+'\n'
        open(f'{out}/{k}_{pk}_{rk}_{scope}.tcl','w').write(s); i+=1
print(i)
