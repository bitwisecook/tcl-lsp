namespace ensemble configure [dict get [namespace ensemble configure info -map] class] -unknown {apply {args {return list}}}
oo::class create A {}
puts [info class extra A]
