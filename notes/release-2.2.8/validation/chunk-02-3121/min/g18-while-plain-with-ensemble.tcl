proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
namespace ensemble create -command math -map [dict create add add]
