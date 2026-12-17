set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
apply {{n} {proc $n {args} {return obj}}} Make
proc run {} {
    set q [Make new]
    puts $absent
}
run
