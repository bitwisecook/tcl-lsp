if {[info exists ::entered]} {return}
set ::entered 1
rename ::set ::saved_set
proc ::set {name value} {
    puts $value
    uplevel 1 [list ::saved_set $name $value]
}
p
