interp create a
a eval {interp create -safe b; interp create c}
puts [list [interp exists {a b}] [interp exists {a z}] [interp exists {a b z}]]
puts [list [interp issafe {a b}] [interp issafe {a c}] [catch {interp issafe {a z}} m] $m]
puts [list [interp slaves {a b}] [catch {interp slaves {a z}} m] $m]
puts [list [interp recursionlimit {a c} 77] [interp recursionlimit {a c}] [a eval {interp recursionlimit c}]]
puts [list [interp hide {a c} list] [interp hidden {a c}] [interp invokehidden {a c} list x y]]
puts [list [interp expose {a c} list] [interp eval {a c} {list p q}] [interp hidden {a c}]]
puts [list [catch {interp hide {a z} list} m] $m [catch {interp invokehidden {a z} list} m] $m]
puts [list [interp marktrusted {a b}] [interp issafe {a b}] [catch {interp marktrusted {a z}} m] $m]
