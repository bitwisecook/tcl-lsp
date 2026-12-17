namespace eval n {}
rename ::format ::n::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
namespace eval n {puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
puts [join [list T3 [catch {::n::format} v] $v [catch {namespace origin ::n::format} o] $o] |]
