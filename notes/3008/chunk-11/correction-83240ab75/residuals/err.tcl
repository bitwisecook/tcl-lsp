proc show {tag f} {puts [list $tag [dict get $f type] [dict get $f line] [dict exists $f file] [expr {[dict exists $f method] ? [dict get $f method] : {-}}]]}
if {[llength [info commands ::oo::class]] == 0} {puts legacy; exit}
oo::class create C
interp alias {} np {} oo::define
interp alias {} def {} oo::define C
puts [catch {def method bad {} } m]
puts $m
puts [catch {def method bad {} {} {} {}} m]
def method again {} \
    {return [info frame 0]}
C create o
show again [o again]
np C method flagged \
    {a} \
    {return [info frame 0]}
show flagged [o flagged 1]
interp alias {} odef {} oo::objdefine
odef o method single {} \
    {return [info frame 0]}
show single [o single]
