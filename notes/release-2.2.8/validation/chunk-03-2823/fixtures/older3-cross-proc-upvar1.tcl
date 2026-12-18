proc h {} {
    upvar 1 v w
    set w [gets stdin]
}
proc p {} {
    set v {puts clean}
    h
    eval $v
}
p
