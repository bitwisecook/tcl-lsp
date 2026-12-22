proc show {tag f} {puts [list $tag [dict get $f type] [dict get $f line] [dict exists $f file] [expr {[dict exists $f method] ? [dict get $f method] : {-}}]]}
if {[llength [info commands ::oo::class]] == 0} {puts legacy; exit}
oo::class create C
interp alias {} np {} oo::define
interp alias {} def {} oo::define C
proc unknown args {show unknown [info frame 0]; uplevel 1 [lindex $args end]}
interp alias {} no {} nosuch
nosuch {
    show dno [info frame 0]
}
no {
    show no [info frame 0]
}
