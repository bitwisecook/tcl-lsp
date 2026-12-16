proc p {} { set x 1; switch -- [unset x] { "" { puts empty } default { puts dflt } }; puts $x }
p
