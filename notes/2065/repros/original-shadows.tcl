namespace eval n { proc format {args} {}
format %b 5 }

namespace eval n { proc binary {args} {}
binary format q 1.0 }

proc format {args} {}
format %b 5
