proc Make {} {global absent; set absent 1}
catch {Make}
puts $absent
