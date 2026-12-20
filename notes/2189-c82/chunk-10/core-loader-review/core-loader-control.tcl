foreach name {Tcl tcl TclOO tcl::oo} {
    set version [package provide $name]
    set loader {}
    if {$version ne {}} {set loader [package ifneeded $name $version]}
    puts [list core $name [expr {$version ne {}}] [package versions $name] $loader]
}
