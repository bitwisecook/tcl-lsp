proc p {} {set x 1; set y [expr {[unset x] eq ""}]; puts $x}
p
