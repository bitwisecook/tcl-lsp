# #3486: TclVM on Tcl 8.4: namespaces and commands of later releases exist (`::tcl::mathfunc`, `::tcl::string::length`)
foreach name {mathfunc mathop dict string} {
    puts "$name [namespace exists ::tcl::$name]"
}
puts [catch {proc tcl::mathfunc::hid {} {}} m]:$m
puts [catch {::tcl::string::length abc} m]:$m
puts [catch {::tcl::mathop::+ 1 2} m]:$m
