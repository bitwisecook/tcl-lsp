namespace eval n {
catch {namespace path ::nosuch}
puts [join [list S1 [catch {format %b 5} v] $v [catch {namespace origin format} o] $o] |]
}
