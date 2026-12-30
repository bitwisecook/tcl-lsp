# The namespaces each release starts with, and scripts that write into them.
foreach n {tcl tcl::array tcl::binary tcl::dict tcl::info tcl::string tcl::clock tcl::namespace tcl::encoding tcl::file tcl::mathfunc tcl::mathop oo oo::configuresupport} {
    puts "$n [namespace exists ::$n]"
}
puts [catch {proc ::tcl::file::mine {} {}} m]:$m
puts [catch {proc ::oo::mine {} {}} m]:$m
puts [catch {namespace eval ::tcl::file {proc mine {} {return here}}} m]:$m
puts [::tcl::file::mine]
puts [info procs ::tcl::file::*]
puts [expr {sin(0) + abs(-2)}]
puts [namespace eval ::made {namespace current}]
puts [expr {[lsearch -exact [namespace children ::] ::oo] >= 0}]
interp create k
puts [k eval {namespace exists ::tcl::mathfunc}]
puts [k eval {namespace exists ::oo}]
puts [lsort [namespace children ::tcl]]
foreach n {chan prefix process zipfs info mathop unsupported} {puts "$n [namespace exists ::tcl::$n]"}
