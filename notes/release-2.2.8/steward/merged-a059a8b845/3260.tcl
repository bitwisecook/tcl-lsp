foreach c {array string info namespace dict clock binary file} {puts "$c [namespace ensemble exists $c]"}
puts [lrange [namespace ensemble configure string] 0 1]
puts [dict get [namespace ensemble configure string -map] length]
puts [catch {string foo x} m]:$m
puts [namespace which string]
puts [catch {namespace ensemble configure array -subcommands} m]:$m
puts [lsort [info commands ::tcl::string::l*]]
