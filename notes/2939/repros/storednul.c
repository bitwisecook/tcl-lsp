#define USE_TCL_STUBS
#include <tcl.h>
#include <stddef.h>

#if TCL_MAJOR_VERSION < 9
typedef int Tcl_Size;
#endif

static int hex_string_rep(ClientData data, Tcl_Interp *interp, Tcl_Size objc,
                          Tcl_Obj *const objv[]) {
    static const char digits[] = "0123456789abcdef";
    Tcl_Size length;
    (void) data;
    if (objc != 2) {
        Tcl_WrongNumArgs(interp, 1, objv, "text");
        return TCL_ERROR;
    }
    const unsigned char *bytes = (const unsigned char *) Tcl_GetStringFromObj(objv[1], &length);
    Tcl_Obj *hex = Tcl_NewObj();
    for (Tcl_Size index = 0; index < length; index++) {
        char pair[] = {digits[bytes[index] >> 4], digits[bytes[index] & 15]};
        Tcl_AppendToObj(hex, pair, sizeof(pair));
    }
    Tcl_SetObjResult(interp, hex);
    return TCL_OK;
}

DLLEXPORT int Storednul_Init(Tcl_Interp *interp) {
    if (Tcl_InitStubs(interp, TCL_VERSION, 0) == NULL) {
        return TCL_ERROR;
    }
#if TCL_MAJOR_VERSION < 9
    Tcl_CreateObjCommand(interp, "hex_string_rep", hex_string_rep, NULL, NULL);
#else
    Tcl_CreateObjCommand2(interp, "hex_string_rep", hex_string_rep, NULL, NULL);
#endif
    return TCL_OK;
}
