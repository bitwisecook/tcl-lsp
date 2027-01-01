# The core namespaces each release starts with, and the commands in them.
proc names {ns} {
    set out {}
    foreach child [lsort [namespace children $ns]] {
        # 9.x keeps its library's package loader in ::tcl::Pkg.
        if {![string equal $child ::tcl::Pkg]} {lappend out [namespace tail $child]}
    }
    return $out
}
puts [names ::tcl]
puts [namespace exists ::oo][namespace exists ::zlib][namespace exists ::tcl]
foreach n {mathfunc mathop dict string clock array prefix zipfs unicode} {
    puts "$n [namespace exists ::tcl::$n] [catch {proc ::tcl::${n}::zz {} {}} m] $m"
}
puts [catch {::tcl::string::length abc} m]:$m
puts [catch {::tcl::dict::create a b} m]:$m
puts [catch {::tcl::mathfunc::abs -1} m]:$m
# A namespace a script creates holds what the script puts there.
puts [catch {namespace eval ::tcl::mathfunc {proc hid {} {return 7}}} m]:$m
puts [namespace exists ::tcl::mathfunc]
puts [catch {::tcl::mathfunc::hid} m]:$m
puts [catch {expr {abs(-3)}} m]:$m
puts [catch {namespace eval ::tcl::string {proc length x {return mine}}} m]:$m
puts [catch {::tcl::string::length abc} m]:$m
puts [catch {::tcl::string::index abc 1} m]:$m
namespace delete ::tcl::mathfunc
puts [namespace exists ::tcl::mathfunc]
interp create child
puts [child eval {namespace exists ::tcl::string}]
puts [child eval {catch {::tcl::string::length abc} m; set m}]
