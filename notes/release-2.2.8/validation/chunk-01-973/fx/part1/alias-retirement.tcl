proc target {value} {return $value}
interp alias {} forwarded {} target
puts [forwarded live]
interp alias {} forwarded {}
puts [catch {forwarded retired} result]
puts $result
interp alias {} forwarded {} target
puts [forwarded revived]
