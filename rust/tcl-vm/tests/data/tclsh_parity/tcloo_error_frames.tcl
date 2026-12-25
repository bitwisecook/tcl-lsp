# #3074: a destructor nobody waits for reports to bgerror, and errorInfo names
# the class or object that declares a failing method.
if {[package vcompare [info tclversion] 8.6] >= 0} {
proc bgerror m {puts "bg $m / $::errorInfo"}
oo::class create W {destructor {error df}}
W create v
puts [catch {v destroy} m]:$m
W create v; puts [catch {rename v {}} m]:$m
W create v; puts [catch {W destroy} m]:$m
oo::class create W {destructor {return -code 7 x}}
W create v;puts [catch {rename v {}} m]:$m
W create v; puts [catch {v destroy} m]:$m
oo::class create N {destructor {error nd}}
namespace eval q {N create v}
puts [catch {namespace delete q} m]:$m
N create k; proc p {} {N new; return}
oo::class create O {constructor {} {error cc}; destructor {error dd}}
puts [catch {O new} m]:$m
update
oo::class create W2 {constructor {} {error cf}; destructor {error df}; method m {} {error mm}}
catch {W2 new}; puts $errorInfo
oo::class create X {destructor {error df}; method m {} {error mm}; self method s {} {error ss}}
X create x
catch {x m}; puts $errorInfo
catch {X s}; puts $errorInfo
oo::objdefine x method q {} {error qq}
catch {x q}; puts $errorInfo
catch {x destroy}; puts $errorInfo
oo::class create Y {superclass X; destructor {next}; method m {} {next}; constructor {} {next}}
catch {Y create y} message; puts $message
catch {y m}; puts $errorInfo
catch {y destroy}; puts $errorInfo
proc bgerror m {}
update
}
puts done
