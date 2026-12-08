package unknown {}
package provide optKeep 1.0
foreach word {f fo for forget pre x {}} {
    set ::errorCode NONE
    set c [catch {package $word optKeep} r]
    puts [list $word $c $r [expr {$c ? $::errorCode : {}}] [package provide optKeep]]
    package provide optKeep 1.0
}
