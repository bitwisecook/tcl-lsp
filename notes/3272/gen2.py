"""Second set: conditions, returns, links, inlined callers, static dict filter, controls."""
import itertools,os,sys
B={
 'cond':'if {[catch {foreach $v {1 2} {}}]} {puts e}','condset':'if {[llength [if 1 {set $v 3}]]} {puts t}',
 'whilec':'while {[catch {foreach $v {1 2} {}}]} {}','swi':'switch [if 1 {set $v 3}] {3 {puts three}}',
 'forc':'for {set i 0} {$i < [if 1 {set $v 2}]} {incr i} {}','expr':'set r [expr {[if 1 {lappend $v 3; expr 1}] + 1}]; puts $r',
 'quoted':'puts "a[if 1 {incr $v}]b"','nest2':'puts [if 1 {if 1 {foreach $v {1 2} {}}}]','nestsub':'puts [if 1 {puts [foreach $v {1 2} {}]}]',
 'eltforeach':'foreach a($v) {1 2} {}; puts $a(n)','bracedv':'foreach {$v} {1 2} {}; puts ${$v}','bracedl':'foreach {q {$v}} {1 2} {}; puts ${$v}',
 'dfs':'puts [dict filter {a b} script {n q} {expr 1}]','dfss':'dict filter {a b} script {n q} {expr 1}','dfd':'puts [dict filter {a b} script "$v q" {expr 1}]','dfk':'puts [dict filter {a b n c} key $v]',
 'upg':'upvar 0 $v m; puts [info exists m]; unset m; catch {puts $n} e; puts $e; set n 3','upn':'puts [upvar 0 $v m]; incr m','upl':'set lv 0; upvar $lv $v m; incr m','upc':'puts [catch {upvar 0 $v m; incr m}]',
 'unsa':'array unset $v; puts [info exists n]','unsnc':'puts [unset -nocomplain $v]; puts [info exists n]','unsl':'unset z $v; set n 1','ex':'foreach $v {} {}','ex2':'foreach $v {5} {break}',
 'loop':'foreach k {1 2} {puts $n; foreach $v "7 $k" {}}','loop2':'foreach k {1 2} {puts [if {$k==2} {set n}]; puts [if 1 {set $v $k}]}',
 'fline':'set f [open [info script]]; close $f; foreach $v [list [file tail a/b]] {}','arrfor':'array set A {x y}; foreach "$v w" [array get A] {}',
 'tryok':'try {set z 1} on ok $v {}','tryret':'try {error a b {X Y}} trap X "$v o" {puts [dict get $o -errorcode]}','tryfin':'try {error a} on error $v {} finally {puts $n}','tryfall':'try {error a} on ok $v - on error {} {}',
 'tryfb':'try {error a} on error $v {puts $n}','trybody':'set c {puts hi}; try $c on ok $v {}','fbdy':'set c {puts $n}; foreach $v {1 2} $c','fexp':'foreach {*}[list $v {1 2}] {puts $n}',
 'ctl1':'foreach q {1 2} {puts $q}','ctl2':'try {error a} on error m {puts $m}','ctl3':'unset n; set n 4','ctl4':'upvar 0 n m; incr m',
}
POST={'read':'puts "$n $n"','if':'if {$n == 41} {puts same} else {puts diff}','none':'','reset':'puts [info exists n]; set n 8; puts $n'}
out=sys.argv[1]; os.makedirs(out,exist_ok=True); i=0
for (k,b),(rk,r) in itertools.product(B.items(),POST.items()):
    body='\n'.join(x for x in ('set n 41','set z 0',b,r) if x)
    V={'proc':f'proc p {{v}} {{\n{body}\n}}\nputs [catch {{p n}} e]\nputs $e\n','top':f'set v n\n{body}\n',
       'const':f'proc p {{}} {{\nset v n\n{body}\n}}\nputs [catch p e]\nputs $e\n',
       'inline':f'proc h {{v n}} {{\n{b}\nreturn $n\n}}\nproc p {{}} {{\nset n 41\nset z 0\nputs [h n 5]\nh n 6\n{r}\n}}\nputs [catch p e]\nputs $e\n',
       'glob':f'set n 41\nset z 0\nproc p {{v}} {{\nglobal n z\n{body}\n}}\nputs [catch {{p n}} e]\nputs $e\nputs [info exists n]\n',
       'ret':f'proc p {{v}} {{\nset n 41\nset z 0\n{b}\nreturn $n\n}}\nputs [catch {{p n}} e]\nputs $e\n'}
    for vk,s in V.items():
        open(f'{out}/{k}_{rk}_{vk}.tcl','w').write(s); i+=1
print(i)
