proc f x {}
oo::class create C {forward m f}
rename f {}
interp alias {} f {} list
puts [[C new] m 1 2]
