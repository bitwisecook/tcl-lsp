oo::class create Meta {
    superclass oo::class
    variable reg
    constructor {args} {next {*}$args; set reg {}}
    method mk {args} {set o [my new {*}$args]; lappend reg $o; return $o}
    method count {} {llength $reg}
}
Meta create Thing {method hi {} {return hi}}
set t [Thing mk]; puts [$t hi][Thing count]
