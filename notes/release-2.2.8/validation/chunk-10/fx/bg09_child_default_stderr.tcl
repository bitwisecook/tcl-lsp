# child with no bgerror proc: default handler writes to stderr; parent continues
interp create c
c eval {after 0 {error child-unhandled}}
after 0 {error parent-unhandled}
update
puts [list survived [interp exists c]]
