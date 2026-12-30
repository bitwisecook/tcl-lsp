# The version of `TclOO`, and of its variables.
if {[info commands ::oo::class] eq ""} {
    puts "no TclOO"
    exit
}
puts [list [lsort [info vars ::oo::*]] $::oo::version $::oo::patchlevel [package present TclOO] [package versions TclOO] [catch {package present tcl::oo} m] $m]
