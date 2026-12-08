# A double that a character read or a list read converts reads back from
# the string it printed to (#2484). Tcl 8.4 prints %.12g, so 1.0/3 reads
# back as 0.333333333333; from 8.5 a double prints the shortest digits that
# read back (double_string_reread_precision covers tcl_precision).
# Each double is computed from a variable: from 8.5 a constant expression
# is folded to a literal whose string the compiler prints.
set one 1.0
set v [expr {$one/3}]
puts [expr {$v*3 == 1}]
string length $v
puts [expr {$v*3 == 1}]
puts [expr {$v == 1.0/3}]
puts [format %.17g $v]
puts $v
proc reread {script} {
    set v [expr {$::one/3}]
    eval $script
    return [expr {$v*3 == 1}]/[format %.17g $v]
}
proc pass {a} {return $a}
proc measure {a} {string length $a}
proc report {} {
    foreach {name script} {
        none {}
        concat {set x "<$v>"}
        list {set l [list $v]; llength $l}
        listString {set l [list $v]; string length $l}
        pass {pass $v}
        measure {measure $v}
        alias {set y $v; string length $y}
        length {string length $v}
        index {string index $v 0}
        range {string range $v 0 end}
        first {string first 3 $v}
        last {string last 3 $v}
        replace {string replace $v 0 0 0}
        map {string map {x y} $v}
        mapEmpty {string map {} $v}
        equal {string equal $v x}
        compare {string compare $v x}
        toupper {string toupper $v}
        trim {string trim $v}
        regsub {regsub 3 $v 3 z}
        format {format %s $v}
        lindex {lindex $v 0}
        llength {llength $v}
        join {join $v}
        lappend {lappend v}
        split {split $v .}
    } {
        puts "$name [reread $script]"
    }
}
report
set w [expr {$one*2}]
string length $w
puts "integral [expr {$w == 2}] $w"
set w [expr {$one*1e20/3}]
string length $w
puts "large [expr {$w*3 == 1e20}] [format %.17g $w]"
