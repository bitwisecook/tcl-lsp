set d [file dirname [info script]]
catch {source [file join $d none_such.tcl]}
oo::class create Make {method m {} {return obj}}
proc run {} {
    set q [Make new]
    puts $absent
}
run
