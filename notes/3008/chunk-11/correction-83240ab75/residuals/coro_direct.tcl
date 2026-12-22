proc show {tag f} {puts [list $tag [dict get $f type] [dict get $f line] [dict exists $f file] [expr {[dict exists $f method] ? [dict get $f method] : {-}}]]}
if {[llength [info commands ::oo::class]] == 0} {puts legacy; exit}
oo::class create C
interp alias {} np {} oo::define
interp alias {} def {} oo::define C
interp alias {} y {} yield
proc gen {} {
    yield {a literal}
    np C method late {} \
       {return [info frame 0]}
    yield {second}
    return done
}
puts [coroutine c1 gen]
puts [coroutine c2 gen]
puts [c1]
puts [c2]
C create o
show late [o late]
rename c1 {}
eval {
  show after [info frame 0]
}
puts [c2]
np C method again {} \
    {return [info frame 0]}
show again [o again]
