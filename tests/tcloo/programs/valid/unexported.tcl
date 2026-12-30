oo::class create C {method Hidden {} {return h}; export Hidden; method open {} {return o}; unexport open; method t {} {my open}}
set o [C new]; puts [$o Hidden][$o t]
