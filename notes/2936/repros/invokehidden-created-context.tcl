set child [interp create]
$child eval {set v root}
$child hide set
set ::errorCode NONE
set read [catch {$child invokehidden -namespace missing set v} result]
puts [list read $read $result $::errorCode [$child eval {namespace exists ::missing}]]
set ::errorCode NONE
set write [catch {$child invokehidden -namespace made set v scoped} result]
puts [list write $write $result $::errorCode [$child eval {namespace exists ::made}] [$child invokehidden set v]]

namespace eval ::dst {set v selected}
namespace eval ::caller {
    namespace eval dst {set v nested}
    proc probe {} {
        set v local
        set ::errorCode NONE
        set selected [catch {interp invokehidden {} -namespace dst append v} result]
        puts [list own $selected $result $::errorCode $v [namespace current]]
    }
}
interp hide {} append
::caller::probe
