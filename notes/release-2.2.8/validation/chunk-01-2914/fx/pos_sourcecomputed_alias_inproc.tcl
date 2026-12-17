set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
proc Impl {args} {return obj}
interp alias {} Make {} Impl
proc run {} {
    set q [Make new]
    puts $absent
}
run
