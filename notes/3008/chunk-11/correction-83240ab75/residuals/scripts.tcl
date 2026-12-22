proc show {tag f} {puts [list $tag [dict get $f type] [dict get $f line] [dict exists $f file] [expr {[dict exists $f method] ? [dict get $f method] : {-}}]]}
if {[llength [info commands ::oo::class]] == 0} {puts legacy; exit}
oo::class create C
interp alias {} np {} oo::define
interp alias {} def {} oo::define C
interp alias {} ev {} eval
interp alias {} up {} uplevel 0
interp alias {} pr {} proc
eval {
    show dev [info frame 0]
}
ev {
    show ev [info frame 0]
}
uplevel 0 {
    show dup [info frame 0]
}
up {
    show up [info frame 0]
}
pr p {} {
    show pr [info frame 0]
}
p
