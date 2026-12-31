proc p {} {
set x [gets stdin]
set i {}
interp eval $i {set y abc}
catch {interp eval $i {eval $y}}
}
p
