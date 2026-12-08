cd [file dirname [info script]]/ws
source lib.tcl
foreach line [split [string trim [read [open main.tcl]]] \n] {
    puts "[catch $line msg] $msg"
}
