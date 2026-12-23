proc regexDemo {s} {
    while {[regexp {(a)} $s m g1]} {
        puts $g1
        break
    }
}
namespace eval e {proc f {} {}; namespace export f; namespace ensemble create}
regexDemo aaa
