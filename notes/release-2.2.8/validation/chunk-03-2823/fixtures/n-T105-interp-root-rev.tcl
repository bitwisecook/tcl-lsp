set x clean
set ::x [gets stdin]
interp eval {} $x
