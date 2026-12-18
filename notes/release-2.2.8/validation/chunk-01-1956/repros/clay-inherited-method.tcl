package require clay
clay::define ClayReceiver {
    method lookup {} {my clay get status}
}
oo::class create PlainReceiver {
    method lookup {} {my missing}
}
