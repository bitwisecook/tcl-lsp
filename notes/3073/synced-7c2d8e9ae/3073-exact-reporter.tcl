interp create c
interp cancel -unwind c
puts [catch {c eval {list a}} r]; puts $r
puts [catch {c eval {list b}} r]; puts $r
puts [catch {c eval {list d}} r]; puts $r
