# A built-in ensemble goes with the namespace of its members.
if {[info tclversion] < 8.5} {puts none; exit}
proc unknown args {error "invalid command name \"[lindex $args 0]\""}
proc del args {puts "deleted $args"}
proc b {} {string length abc}
foreach n {dict string info array} {
 if {![namespace exists ::tcl::$n]} continue
 rename ::$n ::x$n
 trace add command ::x$n delete del
 namespace delete ::tcl::$n
 puts "$n [llength [namespace which -command ::x$n]] [catch {x$n foo} m] $m"
}
puts [catch b m]\ $m
proc string args {return mine}
puts [b]
