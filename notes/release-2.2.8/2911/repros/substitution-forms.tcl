puts "value [interp eval missingQuoted {set x VALUE}]"
if {[interp eval missingExpr {set x 1}]} {puts TRUE}
