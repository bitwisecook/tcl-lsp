# tcl-dialect: tcl8.6
package require clay
clay::define Foo {
    method m {} {return 1}
    method call_clay {} {return [my clay]}
    method call_destroy {} {return [my destroy]}
    method call_eval {} {return [my eval]}
    method call_meta {} {return [my meta]}
    method call_variable {} {return [my variable]}
    method call_varname {} {return [my varname]}
    method call_unknown {} {return [my unknown]}
    method call_InitializePublic {} {return [my InitializePublic]}
}
