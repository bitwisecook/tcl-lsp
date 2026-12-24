# Values read as strings, booleans and numbers keep to what C reads.
proc t {script} {
    set ::errorInfo {}
    set code [catch {uplevel #0 $script} result]
    puts [list $script $code $result $::errorInfo]
}
t {string is double 1\xA0}
t {string is boolean -strict {}}
t {set s {}; string is boolean -strict $s}
t {set s {}; string is alnum $s; string is true -strict $s}
t {set map {a X b Y a Z}; dict size $map; string map $map aaa}
t {set map {a X b Y a Z}; string map [dict create a X b Y a Z] aaa}
t {::tcl::mathfunc::abs { 	0x0}}
t {::tcl::mathfunc::abs 1e-324}
t {::tcl::mathfunc::abs { 5 }}
t {::tcl::mathfunc::abs -0x5}
t {expr {abs(" 0x5 ")}}
t {expr {round(0.49999999999999994)}}
t {expr {round(-0.49999999999999994)}}
set big 1[string repeat 0 616]
if {$tcl_version >= 8.5} {
    t {expr {sqrt($big) == 1e308}}
    t {expr {sqrt("${big}00")}}
    t {expr {sqrt("-$big")}}
}
proc p {s} {
    list [string is boolean -strict $s] [string is true -strict $s] [string is boolean $s]
}
foreach s {{} yes 0 maybe} {
    t [list p $s]
}
t {binary scan "abc def \x00  " C* a; set a}
t {binary scan "ab\x00cd" C4a* a b; list $a $b}
t {binary scan "ab" C3 a}
t {binary format C 5}
