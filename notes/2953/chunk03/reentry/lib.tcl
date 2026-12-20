if {![info exists ::reentered]} {
    set ::reentered 1
    rename ::set ::original_set
    proc ::set {name value} {
        puts $value
        uplevel 1 [list ::original_set $name $value]
    }
    p
}
