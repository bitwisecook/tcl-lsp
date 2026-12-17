proc format args {return G} ;# D ::format
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
namespace eval n {puts [join [list S2 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
rename ::format {}
puts [join [list S3 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
namespace eval n {puts [join [list S4 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]}
