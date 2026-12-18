# tcl-dialect: tcl8.6
package require tool
tool::define Foo {
    method m {} {return 1}
    method call_cget {} {return [my cget]}
    method call_config {} {return [my config]}
    method call_configure {} {return [my configure]}
    method call_debug_mixinmap {} {return [my debug_mixinmap]}
    method call_destroy {} {return [my destroy]}
    method call_event {} {return [my event]}
    method call_forward {} {return [my forward]}
    method call_graft {} {return [my graft]}
    method call_initialize {} {return [my initialize]}
    method call_meta {} {return [my meta]}
    method call_mixin {} {return [my mixin]}
    method call_mixinmap {} {return [my mixinmap]}
    method call_morph {} {return [my morph]}
    method call_organ {} {return [my organ]}
    method call_ancestors {} {return [my ancestors]}
    method call_eval {} {return [my eval]}
    method call_variable {} {return [my variable]}
    method call_varname {} {return [my varname]}
    method call_Config_get {} {return [my Config_get]}
    method call_Config_set {} {return [my Config_set]}
    method call_Config_merge {} {return [my Config_merge]}
    method call_Config_triggers {} {return [my Config_triggers]}
    method call_DestroyEvent {} {return [my DestroyEvent]}
    method call_Eval_Script {} {return [my Eval_Script]}
    method call_InitializePublic {} {return [my InitializePublic]}
    method call_Morph_enter {} {return [my Morph_enter]}
    method call_Morph_leave {} {return [my Morph_leave]}
    method call_Option_Default {} {return [my Option_Default]}
    method call_Recompute_Mixins {} {return [my Recompute_Mixins]}
    method call_ClassPublicApply {} {return [my ClassPublicApply]}
}
