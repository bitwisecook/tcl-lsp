# #3562: `pid` of a command pipeline, and the names the system's own commands give
set f [open "|echo hi" r]
puts [string is integer -strict [pid $f]]
puts [expr {[pid $f] == [pid]}]
puts [gets $f]
close $f
puts [string equal [info hostname] [exec uname -n]]
if {[info tclversion] ne "8.4"} {
    puts [string equal $tcl_platform(user) [exec id -un]]
}
