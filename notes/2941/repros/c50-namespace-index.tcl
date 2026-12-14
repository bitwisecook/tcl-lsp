proc local {v} {set a(::seen) $v; return $a(::seen)}
proc outer {v} {set ::a(seen) $v; return $::a(seen)}
proc plain {v} {set a(seen) $v; return $a(seen)}
puts [list [local 1] [outer 2] [plain 3] $::a(seen) [info exists ::a(::seen)]]
