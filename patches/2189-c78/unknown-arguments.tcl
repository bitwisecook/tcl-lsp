proc pkgUnknown args {
    set ::seen $args
    package provide [lindex $args 0] 2.0
}
package unknown [list pkgUnknown]
foreach {tag script} {
    none {package require {a b}}
    version {package require explicit 2.0}
    exact {package require -exact precise 2.0}
    multiple {package require multi 2.0 3.0}
    range {package require ranged 2.0-}
} {
    set ::seen skipped
    set rc [catch $script msg]
    puts [list $tag $rc $msg $::seen]
}
