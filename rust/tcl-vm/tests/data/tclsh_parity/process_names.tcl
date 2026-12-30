# #3562: the names the system's own commands give
puts [string equal [info hostname] [exec uname -n]]
if {[info tclversion] ne "8.4"} {
    puts [string equal $tcl_platform(user) [exec id -un]]
}
