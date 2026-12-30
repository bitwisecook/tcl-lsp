# A variable of a deleted object: only a name that the body itself uses is still there.
# Tcl 9.1 crashes here and 8.6 reads freed memory.
if {[package vcompare [package present Tcl] 9] < 0 || [package vcompare [package present Tcl] 9.1] >= 0} {puts "not 9.0"; exit}
foreach how {{rename [self] {}} {[self] destroy} {namespace delete [namespace current]}} {
oo::class create Cls [string map [list HOW $how] {variable thing;constructor {} {set thing something}
	destructor { HOW ;  puts [catch {eval {set thing}} msg]\ $msg; puts [eval {info exists thing}];puts [catch {eval {set thing 4}} msg]\ $msg;puts [catch {eval {set thing}} msg]\ $msg; puts [eval {info vars}]}}]
[Cls new] destroy
Cls destroy }
proc t s {set c [catch {uplevel #0 $s} m]; puts "$c:$m [expr {$c==1 ? $::errorCode : {}}]"}
foreach how {{rename [self] {}} {[self] destroy} {namespace delete [namespace current]} {}} {
 puts "== $how"
 oo::class create C {variable thing arr; constructor {} {set thing 1; set arr(a) 1}}
 oo::define C method nuke {} "$how; puts \"c \[catch {set thing} m\] \$m\"; puts \"e \[catch {eval {set thing}} m\] \$m\"; puts \"w \[catch {eval {set thing 3}} m\] \$m\"; puts \"e2 \[catch {eval {set thing}} m\] \$m\"; puts \"x \[eval {info exists thing}\] \[info exists thing]\"; puts \"a \[catch {eval {set arr(a)}} m] \$m\"; puts \"u \[catch {eval {upvar 0 thing q; set q}} m] \$m\" "
 t {[C new] nuke}
 oo::define C destructor "$how; puts \"c \[catch {set thing} m\] \$m\"; puts \"e \[catch {eval {set thing}} m\] \$m\"; puts \"e2 \[catch {eval {set thing 3}} m\] \$m\""
 t {[C new] destroy}
 oo::define C destructor {}
 C destroy
}
