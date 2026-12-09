puts "[info patchlevel] children: [lsort [namespace children ::tcl]]"
foreach ns {dict string info array binary chan clock encoding file namespace package prefix unicode zlib} {
    set e [namespace exists ::tcl::$ns]
    set ens [expr {[info commands ::$ns] ne "" && [namespace ensemble exists ::$ns]}]
    lappend r "$ns=$e/$ens"
}
puts "  exists/ensemble: $r"
puts "  proc ::tcl::string::zz: [catch {proc ::tcl::string::zz {} {return ok}} m] $m"
