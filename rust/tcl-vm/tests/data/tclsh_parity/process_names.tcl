# #3562: the names the system's own commands give
if {[info tclversion] ne "8.4"} {
    puts [string equal $tcl_platform(user) [exec id -un]]
}
