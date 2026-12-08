proc p {} {if {$undefined} {return foo}; return foo}
puts [p]
