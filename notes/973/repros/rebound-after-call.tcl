proc target {} {return ok}
interp alias {} a {} target
rename a {}
interp alias {} a {} target
puts [a]
interp alias {} a {} target
proc t {} {return t}
rename t m
rename m {}
proc u {} {return u}
rename u m
puts [m]
proc v {} {return v}
rename m {}
rename v m
puts [m]
