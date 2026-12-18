set ::x {puts clean}
proc p {} {
    uplevel #0 {set x [gets stdin]}
}
p
eval $::x
