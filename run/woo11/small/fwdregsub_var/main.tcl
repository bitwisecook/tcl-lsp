oo::class create C {forward m regsub -all}
set o [C new]
puts [$o m a banana b v]
