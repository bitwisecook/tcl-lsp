interp create child
set code [catch {child eval {return value}} result]
puts [list $code $result]
