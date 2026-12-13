if 1 {interp create child}
catch {
    # A leading comment does not stop the protected script.
    interp delete child
}
puts [interp eval child {set x 1}]
