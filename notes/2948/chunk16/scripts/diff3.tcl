proc t {args} { puts "$args => [catch {uplevel 1 $args} r] $r" }
foreach v {1.0 1.1 1.2 1.10 1.2.3 2.0 2.1b1 2.1 3.0a2 0.9 1.2.0 10.0} { t package ifneeded p $v "package provide p $v" }
t package versions p
set reqs {{} 1.0 1.1 1.2 2 2.0 3 0.9 4 bogus}
if {[info tclversion] >= 8.5} { set reqs [concat $reqs {1.0-1.2 1.0- 1.2-1.2 {1.0-1.1 2.0-3} 1.0-1.1-2 -1 {9 10} 2.1b1-2.1 3.0a1- 1.2.3-1.2.3}] }
if {[info tclversion] >= 8.5} { foreach pf {stable latest} { catch {package prefer $pf}; foreach r $reqs { catch {package forget p2}; catch {
   foreach v {1.0 1.1 1.2 1.10 1.2.3 2.0 2.1b1 2.1 3.0a2 0.9 10.0} {package ifneeded p2 $v "package provide p2 $v"}
   }; eval [list t package require p2] $r } } } else { foreach r $reqs { catch {package forget p2}
   foreach v {1.0 1.1 1.2 1.10 1.2.3 2.0 2.1b1 2.1 3.0a2 0.9 10.0} {catch {package ifneeded p2 $v "package provide p2 $v"}}
   eval [list t package require p2] $r } }
foreach v {1.0 1.1 1.2 1.10 1.2.3 2.0 2.1b1} { foreach r $reqs { eval [list t package vsatisfies $v] $r } }
t package require -exact p 1.2.0
t package versions nosuch
# namespaces
namespace eval a::b::c {proc x {} {namespace current}}
puts [a::b::c::x]; puts [namespace children ::a]; puts [namespace children ::a::b]
namespace delete a::b; puts [namespace exists a::b::c][namespace exists a]
namespace eval a::b::c {}; puts [lsort [namespace children ::a::b]]
proc a::b::c::d {} { namespace delete ::a::b; catch {namespace eval ::a::b::e {}} m; list $m [namespace exists ::a::b] [namespace exists ::a::b::e] }
t a::b::c::d
puts [namespace exists ::a::b][namespace exists ::a::b::c]
proc del args { puts "del [catch {namespace eval ::t2::sub::deep {}} m] $m"; puts "del2 [catch {namespace eval ::t3::x {}} m] $m" }
namespace eval t2 { proc q {} {} }
trace add command ::t2::q delete del
namespace delete t2
puts [namespace exists ::t2]-[namespace exists ::t2::sub::deep]-[namespace exists ::t3::x]
