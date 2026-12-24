proc p {} {
    set c {if {1} {puts yes} else {puts no}; set u 1; set u 2; puts $u; puts [string length abc]}
    eval $c
}
p
