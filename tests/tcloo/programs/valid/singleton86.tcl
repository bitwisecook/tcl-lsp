oo::class create Single {
    superclass oo::class
    variable inst
    method create args {if {![info exists inst]} {set inst [next {*}$args]}; return $inst}
    method new args {if {![info exists inst]} {set inst [next {*}$args]}; return $inst}
}
Single create S {method x {} {return 1}}
puts [[S new] x]
