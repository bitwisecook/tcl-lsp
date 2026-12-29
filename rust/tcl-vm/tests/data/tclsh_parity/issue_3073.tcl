# #3073: interp cancel -unwind of an idle child is used up by the first eval; C keeps it in force
interp create c
interp cancel -unwind c
puts [catch {c eval {list a}} r]; puts $r
puts [catch {c eval {list b}} r]; puts $r
puts [catch {c eval {list d}} r]; puts $r
