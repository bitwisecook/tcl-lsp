namespace eval ns {
    proc a {} {set y 1; b y; return $y}
}
proc ns::b {name} {upvar 1 $name v; set v 7}
puts [ns::a]
