oo::class create C {method n {} {namespace current}}
oo::objdefine C export createWithNamespace
C createWithNamespace foo ::foons; puts [foo n]
