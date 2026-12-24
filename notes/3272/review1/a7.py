from h2 import *
bodies=['upvar #0 $v m; set m 77','upvar #0 $v m; foreach m 77 {}','global $v; set $v 77','foreach ::$v 77 {}','foreach $v 77 {}','upvar 1 $v m; set m 77','upvar 1 $v m; foreach m {77} {}','uplevel 1 [list foreach $v 77 {}]','uplevel #0 [list foreach $v 77 {}]','uplevel 1 "foreach $v 77 {}"','namespace upvar :: $v m; set m 77','upvar #0 $v m; unset m','catch {upvar #0 $v m; set m 77}','puts [catch {upvar #0 $v m; set m 77}]','puts [catch {foreach ::$v 77 {}}]','set l 0; upvar #$l $v m; set m 77','upvar #0 $v m; puts [catch {set m}]','upvar #0 $v m; puts [incr m]','try {error 77} on error ::$v {}','try {error 77} on error "::$v o" {}','lmap ::$v 77 {}','unset ::$v','unset -nocomplain ::$v','upvar 0 ::$v m; set m 77','upvar 0 ::$v m; puts [incr m]','variable $v; set $v 77','variable $v 77','interp eval {} [list set ::$v 77]','namespace eval :: [list foreach $v 77 {}]','namespace eval :: "foreach $v 77 {}"','namespace eval :: {foreach $::v 77 {}}','namespace eval :: {upvar 0 $::v m; set m 77}','uplevel #0 {upvar 0 $::v m; set m 77}','uplevel #0 {foreach $::v 77 {}}','uplevel #0 {foreach [set v] 77 {}}','uplevel 1 {foreach $v 77 {}}','uplevel 1 {try {error 77} on error $v {}}','uplevel 1 {unset $v}','uplevel 1 {upvar 0 $v m; set m 77}','puts [uplevel 1 {foreach $v 77 {}}]','eval {upvar 0 ::$v m; set m 77}']
calls=['f n','puts [f n]','catch {f n} r','if {[catch {f n}]} {puts e}','foreach q 1 {f n}','set r [f n]','f $v']
P=[]
for b in bodies:
    for c in calls:
        P.append(f'proc f v {{{b}}}\nset v n\nset n 41\n{c}\nputs [info exists n]\ncatch {{puts "$n $n"}}\n')
        P.append(f'proc f v {{{b}}}\nset v n\nset n 41\n{c}\nset n 3; puts $n\n')
        P.append(f'proc f v {{{b}}}\nset v n\nproc g {{}} {{\nset v n\nset n 41\n{c}\nputs [info exists n]\nputs "$n $n"\n}}\nputs [catch g e]:$e\nputs [catch {{set n}} e]:$e\n')
        if c in('f n','puts [f n]'): P.append(f'proc f v {{{b}}}\nset v n\nproc g {{}} {{\nglobal n v\nset n 41\n{c}\nputs [info exists n]\nputs "$n $n"\n}}\nputs [catch g e]:$e\nputs [catch {{set n}} e]:$e\n')
b=sweep([(p,'8.6') for p in P]); pickle_=__import__('pickle'); pickle_.dump(b,open('a7.pk','wb'))
for r in b: print(r[0],repr(r[1]),r[3],r[4],r[5])
