from h import *
import itertools,pickle
V=['8.6']
b85='''foreach $v {1 2} {}
foreach a 1 $names {3 4} {}
foreach $v {5} {puts $n}
catch {error x} $v
catch {error x} r $v
puts [catch {error x} r $v]
if {[catch {error x} $v]} {puts $v}
lassign {8 9} $v
lassign {8 9} a $v
puts [lassign {8 9} a $v]
regexp {.} abc $v
regexp {(.)(.)} abc - q $v
puts [regexp {.} abc $v]
regsub a abc X $v
puts [regsub a abc X $v]
scan 12 %d $v
scan {1 2} {%d %d} q $v
binary scan abc a $v
puts [binary scan abc a1a1 q $v]
switch -regexp -matchvar $v abc {(.)b {puts m}}
switch -regexp -matchvar $v -indexvar q abc {(.)b {puts $n}}
switch -regexp -matchvar q -indexvar $v abc {(.)b {puts $n}}
puts [switch -regexp -matchvar $v abc {(.)b {set n}}]
dict set $v a 1
dict incr $v a
catch {dict incr $v a}
dict update $v a b {set b 3}
catch {dict update d a $v {set n 7}}
set d {a 1}; dict update d a $v {puts $n; set n 7}; puts $d
set d {n 1}; dict with d {}
set d {n 1}; set dd d; dict with $dd {}
set d {n 1}; set dd d; puts [dict with $dd {set n}]
unset $v; set n 3
unset n; puts [info exists n]; foreach $v 3 {}
array unset $v
array set $v {a 1}
unset n; array set $v {a 1}; puts [array size n]; unset n; set n 2
upvar 0 $v m; foreach m {1 2} {}
upvar 0 n $w; set m 9
upvar 0 $v $w; set m 9
upvar 0 $v m; puts [catch {set m 9}]
foreach x 1 {upvar 0 $v m; set m 77}
if {$v eq "n"} {upvar 0 $v m; append m z}
set lev 0; upvar $lev n m; set m 77
set lev 0; uplevel $lev [list set $v 77]
set lev 0; uplevel $lev {set n 77}
uplevel 0 [list set $v 77]
uplevel 0 {foreach $v 77 {}}
uplevel 0 foreach $v 77 {{}}
eval foreach $v 77 {{}}
eval {foreach $v 77 {}}
eval [list foreach $v 77 {}]
subst {[foreach $v 77 {}]}
puts [subst {[foreach $v 77 {}]}]
puts "[foreach $v 77 {}]x"
set s [foreach $v 77 {}]
set s a[foreach $v 77 {}]b
set arr([foreach $v 77 {}]) 1
puts [string length [foreach $v 77 {}]]
puts [expr {[catch {foreach $v 77 {}}] + 1}]
if {[string length [foreach $v 77 {}]] == 0} {puts z}
while {[string length [foreach $v 77 {}]]} {puts z}
for {foreach $v 77 {}} {0} {} {}
for {set i 0} {$i<2} {incr i; foreach $v $i {}} {puts $n}
for {set i 0} {$i<2} {foreach $v $i {}; incr i} {}
switch $v {n {foreach $v 77 {}} default {puts d}}
switch -glob $v {n* {foreach $v 77 {}} default {puts d}}
switch [foreach $v 77 {}] {"" {puts $n}}
time {foreach $v 77 {}} 1
catch {foreach $v 77 {}}
catch {foreach $v 77 {error boo}} m
catch {catch {foreach $v 77 {}}}
namespace eval :: [list set $v 77]
namespace eval :: {}
foreach $v {1 2 3} {if {$n == 2} break}
foreach $v {1 2 3} {if {$n == 2} continue; puts $n}
foreach q {1 2} {puts $n; foreach $v {7 8} {}}
foreach q {1 2} {puts $n; unset $v; set n $q}
while 1 {puts $n; foreach $v 3 {}; break}
set k 0; while {$k < 2} {puts $n; incr k; foreach $v $k {}}
set k 0; while {$k < 2} {puts $n; incr k; catch {incr $v}}
vwait_not_a_command $v
catch {vwait_not_a_command $v}
global $v
catch {global $v}
catch {variable $v}
catch {variable $v 5}
trace add variable $v write {apply {{args} {puts W}}}; set n 3
trace variable $v w {puts W;#}; set n 3
trace add variable $v read {puts R;#}; puts $n
set f {v foreach}; foreach ${v} 77 {}
set v2 v; foreach [set $v2] 77 {}
foreach [set v2 n] 77 {}
foreach n$e 77 {}
foreach "$v" 77 {}
foreach "\\x6e" 77 {}
foreach \\x6e 77 {}
foreach "[string index xn 1]" 77 {}
foreach [list $v q] {1 2} {}
foreach [list n q] {1 2} {}
set c foreach; $c $v 77 {}
set c foreach; $c n 77 {}
set c foreach; puts [$c $v 77 {}]
set c [list foreach $v 77 {}]; {*}$c
set c [list foreach $v 77]; {*}$c {}
foreach {*}[list $v 77] {}
foreach {*}[list $v] 77 {}
foreach {*}$v 77 {}
foreach {*}"$v 77" {puts $n}
puts [foreach {*}[list $v 77] {}]
unset {*}$names2; set n 3
unset {*}$v; set n 3
set {*}$v 77
incr {*}$v
catch {foreach {*}[list $v 77] {}}
append $v x
lappend $v x
puts [append $v x][set n]
info exists $v
puts [info exists $v]
gets [open /dev/null] $v
puts [gets [open /dev/null] $v]
catch {gets [open /dev/null] $v} zz
interp eval {} [list set $v 77]
interp eval {} {set n 77}
interp alias {} fe {} foreach; fe $v 77 {}
interp alias {} fe {} foreach n; fe 77 {}
rename foreach fe; fe $v 77 {}; rename fe foreach
rename foreach fe; puts [fe $v 77 {}]; rename fe foreach
proc foreach2 {a b c} {uplevel 1 [list foreach $a $b $c]}; foreach2 $v 77 {}
proc wr {nm} {upvar 1 $nm z; set z 77}; wr $v
proc wr {nm} {upvar 1 $nm z; foreach z 77 {}}; wr $v
proc wr {nm} {upvar 1 $nm z; foreach z 77 {}}; wr n
proc wr {nm} {upvar 1 $nm z; foreach z 77 {}}; puts [catch {wr n}]
proc wr {nm} {uplevel 1 [list foreach $nm 77 {}]}; puts [catch {wr $v}]
proc wr {nm} {upvar 1 $nm z; unset z}; puts [catch {wr $v}]; set n 4
proc wr {nm} {upvar 1 $nm z; unset z}; wr n; set n 4
proc rd {nm} {upvar 1 $nm z; return $z}; puts [rd $v]; set n 4
lsort -command {apply {{a b} {string compare $a $b}}} {b a}; foreach $v 77 {}
namespace upvar :: $v m; catch {incr m}
namespace upvar :: n m; catch {incr m}
upvar #0 $v m; catch {incr m}
upvar #0 $v m; puts [catch {foreach m 77 {}}]
upvar 0 ::$v m; catch {incr m}
set ::$v 77
foreach ::$v 77 {}
puts [foreach ::$v 77 {}]
foreach ::n 77 {}
puts [foreach ::n 77 {}]
catch {foreach ::$v 77 {}}'''.split('\n')
b86='''lmap $v {1 2} {}
puts [lmap $v {1 2} {set n}]
puts [lmap $names {1 2} {set n}]
dict for $names {1 2} {}
dict map $names {1 2} {set n}
dict filter {1 2} script $names {expr {$n}}
puts [dict filter {1 2 3 4} scr $names {expr {$n==1}}]
dict filter {1 2} s {n q} {puts $n; expr 1}
dict filter {1 2} value $v
try {error a} on error $v {}
try {error a} on error $names {}
try {error a} on error [list q $v] {}
try {error a} trap {} $v {}
try {error a} trap NONE $v {puts $n}
try {error a} on ok $v {} on error e {puts $e}
try {set z a} on ok $v {puts $n}
try {set z a} on ok $names {puts $n}
try {return a} on return $v {puts $n}
try {break} on break $v {puts [string length $n]}
try {error a} on error $v - on ok {} {}
try {error a} on error $v {error b} finally {puts $n}
catch {try {error a} on error $v {error b} finally {puts $n}}
catch {try {error a} on error $v {error b}}
puts [try {error a} on error $v {set n}]
puts [try {error a} on error $names {set n}]
try {foreach $v 7 {}} finally {puts $n}
try {} finally {foreach $v 7 {}}
try {error a} on error e {foreach $v 7 {}}
try {unset $v} on error e {puts $e} finally {puts [info exists n]}; set n 1
try {upvar 0 $v m} finally {set m 1}
try {throw {A B} msg} trap {A} "$v q" {puts $n}
try {throw {A B} msg} trap "A" $v {puts $n} on error x {puts y}
foreach x {1 2} {try {puts $n; error a$x} on error $v {}}
foreach x {1 2} {try {puts $n; error a$x} on error $v {continue}}
lmap x {1 2} {try {puts $n; error a$x} on error $v {}}
tailcall_not $v
oo::class create C {method m {v} {set n 1; foreach $v 5 {}; puts $n}}; [C new] m n
oo::class create C {variable n; method m {v} {set n 1; foreach $v 5 {}; puts $n}}; [C new] m n
oo::class create C {variable n; method m {v} {set n 1; upvar 0 $v k; set k 9; puts $n}}; [C new] m n
oo::class create C {variable n; method m {v} {set n 1; my variable $v; puts $n}}; [C new] m n
oo::class create C {method m {v} {my variable $v; set n 1; my k; puts $n}; method k {} {my variable n; set n 5}}; [C new] m n
oo::class create C {constructor {v} {set n 1; try {error 5} on error $v {}; puts $n}}; C new n
coroutine co apply {{v} {set n 1; foreach $v {5 6} {yield $n}; puts $n}} n; co; co
apply {{v} {set n 1; foreach $v 5 {}; puts $n}} n
puts [apply {{v} {set n 1; try {error 5} on error $v {}; set n}} n]
namespace eval zz {variable n 1; foreach $::vv 5 {}; puts $n}
namespace eval zz {variable n 1; upvar 0 $::vv m; set m 5; puts $n}
namespace eval zz {variable n 1; namespace upvar [namespace current] $::vv m; set m 5; puts $n}
namespace eval zz {variable n 1; namespace upvar ::zz $::vv m; set m 5; puts $n}
namespace eval zz {set n 1; unset $::vv; puts [info exists n]}'''.split('\n')
after=['puts "$n $n"','puts [info exists n]; set n 8; puts $n','','if {[info exists n] && $n == 41} {puts same} else {puts diff}']
def progs(bs):
    out=[]
    for b in bs:
        for a in after:
            pre='set names {n q}; set names2 {n}; set w m; set e {}'
            out.append(f'set vv n\nproc p {{v}} {{\n{pre}\nset n 41\n{b}\n{a}\n}}\nputs [catch {{p n}} e]\nputs $e\n')
            out.append(f'set vv n\nset v n\n{pre}\nset n 41\n{b}\n{a}\n')
            # n linked to a global
            out.append(f'set vv n\nset n 0\nproc p {{v}} {{\nglobal n\n{pre}\nset n 41\n{b}\n{a}\n}}\nputs [catch {{p n}} e]\nputs $e\nputs [info exists n]\n')
            out.append(f'set vv n\nnamespace eval ns {{\nvariable n 0\nproc p {{v}} {{\nvariable n\n{pre}\nset n 41\n{b}\n{a}\n}}\n}}\nputs [catch {{ns::p n}} e]\nputs $e\n')
    return out
if __name__=='__main__':
    P=progs(b85+b86)
    R=main([(p,('8.6',)) for p in P]); pickle.dump(R,open('g1.pk','wb'))
    seen={}
    for kind,src,v,o,res,d in R[1]:
        seen.setdefault((kind,src.split('set n 41\n')[1].split('\n')[0]),[]).append((src,o,res))
    for k in sorted(seen): print(k[0],len(seen[k]),k[1])
