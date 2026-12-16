# cancel across alias call: child -> parent alias -> back into child eval
interp create c
proc back {} { c eval {set ::inner reached}; interp cancel c across; return parent-returned }
interp alias c back {} back
puts [list r [catch {c eval {set v [back]; lappend ::trail $v; set v}} res] $res]
puts [list inner [c eval {set ::inner}] trail [c eval {info exists ::trail}]]
# parent proc cancels a grandchild, reached through two alias hops (g -> c -> parent)
interp create {c g}
proc deep {} { interp cancel {c g} deep-cancel; return ok }
interp alias c deep {} deep
c eval {interp alias g deep {} deep}
puts [list deep [catch {interp eval {c g} {deep; list notreached}} res] $res]
puts [list deep-after [catch {interp eval {c g} {list fine}} res] $res]
# cancel parent-of-current from the grandchild alias target: cancel c while in c g
proc cancelMid {} { interp cancel c mid; return ok }
interp alias c cancelMid {} cancelMid
c eval {interp alias g cancelMid {} cancelMid}
puts [list mid [catch {c eval {interp eval g {cancelMid; list g-continues}}} res] $res]
puts [list mid-after [catch {c eval {list c-ok}} res] $res]
