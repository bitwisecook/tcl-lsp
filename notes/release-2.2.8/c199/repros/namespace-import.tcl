namespace eval lib {
    namespace export incr
    proc incr {args} {puts side; return 0}
}
namespace import -force ::lib::incr
proc go {} {set y 0; incr y; return}
go
puts done
