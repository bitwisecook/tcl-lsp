#include <tcl.h>
#include <stdio.h>
#include <string.h>
#if TCL_MAJOR_VERSION < 9
typedef int Tcl_Size;
#endif
static int Rep(ClientData cd, Tcl_Interp *interp, int objc, Tcl_Obj *const objv[]) {
    Tcl_Size length; const char *b = Tcl_GetStringFromObj(objv[1], &length);
    char out[512]; int n = 0;
    for (Tcl_Size i = 0; i < length; i++) n += sprintf(out + n, "%02x", (unsigned char)b[i]);
    sprintf(out + n, " %ld %ld", (long)length, (long)strlen(b));
    Tcl_SetObjResult(interp, Tcl_NewStringObj(out, -1)); return TCL_OK;
}
static int Cnew(ClientData cd, Tcl_Interp *interp, int objc, Tcl_Obj *const objv[]) {
    const char *h = Tcl_GetString(objv[1]); unsigned char buf[256]; int n = 0;
    for (; h[0] && h[1]; h += 2) { unsigned v; sscanf(h, "%2x", &v); buf[n++] = v; }
    Tcl_SetObjResult(interp, Tcl_NewStringObj((char *)buf, n)); return TCL_OK;
}
int main(int argc, char **argv) {
    Tcl_FindExecutable(argv[0]);
    Tcl_Interp *interp = Tcl_CreateInterp();
    Tcl_CreateObjCommand(interp, "rep", Rep, NULL, NULL);
    Tcl_CreateObjCommand(interp, "cnew", Cnew, NULL, NULL);
    const char *scripts[] = {
        "rep a\\u0000b", "rep [list a\\u0000b c]", "rep [binary format c 0]", "rep [format %c 0]",
        "rep [string repeat \\u0000 2]", "rep [encoding convertfrom utf-8 [binary format c 0]]",
        "set v x; append v \\u0000; rep $v", "rep [cnew 610062]",
        "set c [cnew 61c08062]; list [string length $c] [string equal $c a\\u0000b] [binary encode hex [encoding convertto utf-8 $c]]",
        "string length [cnew 610062]", NULL };
    for (int i = 0; scripts[i]; i++) {
        int code = Tcl_Eval(interp, scripts[i]);
        printf("%d %s\n", code, Tcl_GetStringResult(interp));
    }
    return 0;
}
