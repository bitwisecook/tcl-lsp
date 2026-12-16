proc p {} { set r 0; catch { set r [expr {1/0}] } m }
puts [p]
proc q {} { set e 1; catch {error boom} e }
puts [q]
