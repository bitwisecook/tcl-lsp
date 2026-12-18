set ::c uplevel
proc Make {} {$::c 1 {set absent 1}}
rename Make {}
catch {Make}
puts $absent
