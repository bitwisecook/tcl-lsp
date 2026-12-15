oo::class create Sample {method read {} {return sample}}
set object [Sample new]
puts [$object read]
