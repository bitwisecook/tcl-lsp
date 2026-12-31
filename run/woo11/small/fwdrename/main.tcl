proc f x {}
proc h args {return $args}
oo::class create C {forward m f}
rename f {}
rename h f
puts [[C new] m 1 2]
