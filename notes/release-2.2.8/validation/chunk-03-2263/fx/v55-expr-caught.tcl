proc p {} { set x 1; set y [expr {[unset x] eq ""}]; puts [catch {expr {$x + 1}} m]; puts $m }
p
