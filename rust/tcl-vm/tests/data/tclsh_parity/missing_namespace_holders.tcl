# Which commands create the namespaces of a name they are given.
set errorCode NONE
proc t s {set c [catch {uplevel #0 $s} m]; puts [list $s $c $m $::errorCode]; set ::errorCode NONE}
proc body {} {puts ran; yield 1; return 2}
t {coroutine ::mis::c body}
t {namespace exists ::mis}
namespace eval ok {}
t {coroutine ::ok::c body}
t {::ok::c}
t {coroutine ok::d body}
t {coroutine {} body}
t {coroutine ::ok:: body}
t {rename nosuch ::newns::x}
t {namespace exists ::newns}
proc p1 {} {}
t {rename p1 ::newns2::x}
t {namespace exists ::newns2}
t {rename p1 ::newns3::}
t {namespace exists ::newns3}
t {interp alias {} ::newns4::a {} list}
t {namespace exists ::newns4}
t {interp alias {} ::newns5::a}
t {namespace exists ::newns5}
t {interp alias {} ::newns6::a {}}
t {namespace exists ::newns6}
t {interp create a}
t {interp create {a x2}}
t {interp create {a x2}}
t {interp issafe {a z}}
t {interp slaves {a z}}
t {interp slaves {a x2}}
t {interp hidden {a z}}
t {interp exists {a z}}
t {interp eval {a z} {set x}}
t {interp recursionlimit {a z}}
t {interp marktrusted {a z}}
t {interp hide {a z} foo}
t {interp expose {a z} foo}
t {interp delete {a z}}
t {interp aliases {a z}}
t {interp alias {a z} foo}
t {interp invokehidden {a z} foo}
t {interp share {a z} stdout a}
t {interp target {a z} foo}
t {interp create [list {a b}]}
t {lsort [interp slaves]}
t {interp create {{a}}}
t {interp create "a \{"}
t {interp create {{}}}
t {interp create {a {}}}
t {interp create {q z}}
t {lsort [interp slaves]}
t {lsort [interp slaves a]}
t {interp create -safe {a s}}
t {interp issafe {a s}}
t {interp eval a {s eval {set y 3}}}
